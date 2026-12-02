//! A track is cut into stretches at its own points (its notes, its mute lane) and at the points
//! that cut the song for every track (the metronome's beats, the loop's end, the pieces of a
//! block), and at no other track's (docs/architecture.md 27-41). The instruments and effects
//! here are arithmetic and write down every call, so that every frame can be said in advance.

mod common;

use std::collections::BTreeSet;

use meloet_engine::{
    AutoLane, BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    Instrument, InstrumentEvent, MixStrip, Sequence, SequenceEvent,
};
use meloet_model::AutoTarget;
use rtrb::{Consumer, Producer, RingBuffer};

const RATE: u32 = 48_000;
/// At 120 a tick is 12.5 frames: an even tick is a whole frame.
const BEAT: u64 = 24_000;
const BAR: u64 = 4 * BEAT;
const BAR_TICKS: u64 = 4 * meloet_model::TICKS_PER_QUARTER;

fn frame_of(tick: u64) -> u64 {
    assert!(tick.is_multiple_of(2));
    tick * 25 / 2
}

/// The device block and the most the engine renders at once.
const PLANS: [(usize, usize); 3] = [(256, 1024), (7, 1024), (333, 96)];

/// What frame `n` of a [`Voice`]'s life sounds like while a key is held.
fn value(n: u64) -> f32 {
    ((n % 1000) + 1) as f32 / 1024.0
}

/// Sounds while a key is held, each frame of its life its own value on both sides, and
/// writes down every render (the frame it begins on, its length) and every event (the frame
/// it comes before).
struct Voice {
    n: u64,
    held: u32,
    calls: Producer<(u64, usize)>,
    events: Producer<(u64, InstrumentEvent)>,
}

impl Instrument for Voice {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        match ev {
            InstrumentEvent::NoteOn { velocity: 1.., .. } => self.held += 1,
            InstrumentEvent::NoteOn { .. } | InstrumentEvent::NoteOff { .. } => {
                self.held = self.held.saturating_sub(1)
            }
            InstrumentEvent::AllNotesOff => self.held = 0,
            _ => {}
        }
        self.events.push((self.n, ev)).expect("events full");
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.calls.push((self.n, left.len())).expect("calls full");
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l = if self.held > 0 { value(self.n) } else { 0.0 };
            *r = *l;
            self.n += 1;
        }
    }
    fn reset(&mut self) {
        self.held = 0;
    }
}

/// The same value on every frame.
struct Dc(f32);

impl Instrument for Dc {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(self.0);
        right.fill(self.0);
    }
    fn reset(&mut self) {}
}

/// Leaves the sound as it is and writes down every call (the frame it begins on, its
/// length) and, with a key, every frame of the key's left side.
struct Witness {
    n: u64,
    calls: Producer<(u64, usize)>,
    key: Producer<f32>,
}

impl Effect for Witness {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], _right: &mut [f32], _ctx: &EffectContext) {
        self.calls.push((self.n, left.len())).expect("calls full");
        self.n += left.len() as u64;
    }
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        ctx: &EffectContext,
    ) {
        assert_eq!((key_l.len(), key_r.len()), (left.len(), right.len()));
        assert_eq!(key_l, key_r);
        for x in key_l {
            self.key.push(*x).expect("key full");
        }
        self.process(left, right, ctx);
    }
    fn reset(&mut self) {}
}

/// What a [`Voice`] or a [`Witness`] wrote down, gathered block after block.
#[derive(Default)]
struct Seen {
    calls: Vec<(u64, usize)>,
    events: Vec<(u64, InstrumentEvent)>,
    key: Vec<f32>,
}

struct Ends {
    calls: Consumer<(u64, usize)>,
    events: Option<Consumer<(u64, InstrumentEvent)>>,
    key: Option<Consumer<f32>>,
    seen: Seen,
}

struct Rig {
    parts: EngineParts,
    block: usize,
    max_frames: usize,
    ends: Vec<Ends>,
    left: Vec<f32>,
}

impl Rig {
    fn new((block, max_frames): (usize, usize)) -> Rig {
        let parts = Engine::new(EngineConfig {
            sample_rate: RATE,
            max_frames,
            max_tracks: 8,
            ..EngineConfig::default()
        });
        Rig {
            parts,
            block,
            max_frames,
            ends: Vec::new(),
            left: Vec::new(),
        }
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "command ring full");
    }

    /// A [`Voice`] on `track`; the number of what it writes down.
    fn voice(&mut self, track: usize) -> usize {
        let (calls, calls_rx) = RingBuffer::new(1 << 16);
        let (events, events_rx) = RingBuffer::new(1 << 12);
        let voice = Voice {
            n: 0,
            held: 0,
            calls,
            events,
        };
        assert!(
            self.parts
                .handle
                .swap_instrument(track, Box::new(voice))
                .is_ok()
        );
        self.ends.push(Ends {
            calls: calls_rx,
            events: Some(events_rx),
            key: None,
            seen: Seen::default(),
        });
        self.ends.len() - 1
    }

    fn dc(&mut self, track: usize, value: f32) {
        let dc = Box::new(Dc(value));
        assert!(self.parts.handle.swap_instrument(track, dc).is_ok());
    }

    /// A [`Witness`] in `slot` of `track`, hearing `key`; the number of what it writes down.
    fn witness(&mut self, track: usize, slot: usize, key: Option<usize>) -> usize {
        let (calls, calls_rx) = RingBuffer::new(1 << 16);
        let (key_tx, key_rx) = RingBuffer::new(1 << 15);
        let witness: Box<dyn Effect> = Box::new(Witness {
            n: 0,
            calls,
            key: key_tx,
        });
        let strip = MixStrip::Track(track);
        assert!(
            self.parts
                .handle
                .set_effect(strip, slot, Some(witness))
                .is_ok()
        );
        if key.is_some() {
            self.send(EngineCommand::SetKey {
                track,
                slot,
                source: key,
            });
        }
        self.ends.push(Ends {
            calls: calls_rx,
            events: None,
            key: Some(key_rx),
            seen: Seen::default(),
        });
        self.ends.len() - 1
    }

    /// Keys of `long` ticks at the ticks of `at`.
    fn notes(&mut self, track: usize, at: &[u64], long: u64) {
        let events = (at.iter())
            .flat_map(|&tick| {
                let on = InstrumentEvent::NoteOn {
                    note: 60,
                    velocity: 100,
                };
                let off = InstrumentEvent::NoteOff { note: 60 };
                [
                    SequenceEvent { tick, event: on },
                    SequenceEvent {
                        tick: tick + long,
                        event: off,
                    },
                ]
            })
            .collect();
        let sequence = Sequence::new(events);
        assert!(self.parts.handle.swap_sequence(track, sequence).is_ok());
    }

    /// The loop of one bar, the metronome on, playing from the head.
    fn play_the_bar(&mut self) {
        self.send(EngineCommand::SetLoop {
            start: 0,
            end: BAR_TICKS,
            on: true,
        });
        self.send(EngineCommand::SetMetronome { on: true });
        self.send(EngineCommand::Play { from: 0 });
    }

    /// At least `frames` frames, in whole device blocks.
    fn run(&mut self, frames: usize) {
        let mut out = vec![0.0f32; self.block * 2];
        while self.left.len() < frames {
            self.parts.engine.process(&mut out, BlockTiming::default());
            self.left
                .extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
            self.parts.handle.drop_retired();
            for end in self.ends.iter_mut() {
                (end.seen.calls).extend(std::iter::from_fn(|| end.calls.pop().ok()));
                if let Some(events) = end.events.as_mut() {
                    (end.seen.events).extend(std::iter::from_fn(|| events.pop().ok()));
                }
                if let Some(key) = end.key.as_mut() {
                    end.seen.key.extend(std::iter::from_fn(|| key.pop().ok()));
                }
            }
        }
    }

    fn seen(&self, of: usize) -> &Seen {
        &self.ends[of].seen
    }

    /// The frames the pieces of the blocks rendered so far begin on.
    fn pieces(&self) -> BTreeSet<u64> {
        let mut pieces = BTreeSet::new();
        for block in (0..self.left.len()).step_by(self.block) {
            for piece in (0..self.block).step_by(self.max_frames) {
                pieces.insert((block + piece) as u64);
            }
        }
        pieces
    }
}

/// The frames the calls begin on, which follow each other without a gap up to `frames`.
fn starts(calls: &[(u64, usize)], frames: usize) -> BTreeSet<u64> {
    let mut at = 0;
    for &(start, len) in calls {
        assert_eq!(start, at, "a call begins where the one before ended");
        assert!(len > 0);
        at += len as u64;
    }
    assert_eq!(at, frames as u64);
    calls.iter().map(|&(start, _)| start).collect()
}

/// The frames in `0..frames` where a bar that begins every [`BAR`] frames has one of `inside`.
fn every_bar(inside: &[u64], frames: usize) -> BTreeSet<u64> {
    (0..=frames as u64 / BAR)
        .flat_map(|bar| inside.iter().map(move |f| bar * BAR + f))
        .filter(|f| *f < frames as u64)
        .collect()
}

const NOTES_0: [u64; 3] = [104, 2000, 7000];
const NOTES_1: [u64; 3] = [50, 3000, 5002];
const LONG: u64 = 240;

/// The frames of a bar the keys of `notes` go down and up on.
fn key_frames(notes: &[u64]) -> Vec<u64> {
    (notes.iter())
        .flat_map(|&tick| [frame_of(tick), frame_of(tick + LONG)])
        .collect()
}

/// Rules 1, 4 and 6 of the step: an event sounds on its frame whatever the other tracks
/// play; a track is cut at its own events and at the points of the song, and nowhere else;
/// at a point of the song every track has rendered exactly up to it; with blocks of 7
/// frames and with pieces shorter than a block.
#[test]
fn a_track_is_cut_at_its_own_notes_and_at_the_points_of_the_song_only() {
    for plan in PLANS {
        let mut rig = Rig::new(plan);
        let tracks = [rig.voice(0), rig.voice(1), rig.voice(2)];
        rig.notes(0, &NOTES_0, LONG);
        rig.notes(1, &NOTES_1, LONG);
        rig.play_the_bar();
        rig.run(2 * BAR as usize + 5_000);
        let frames = rig.left.len();

        // The beats and the loop's end, which is a beat.
        let song = every_bar(&[0, BEAT, 2 * BEAT, 3 * BEAT], frames);
        let pieces = rig.pieces();
        let own = [
            every_bar(&key_frames(&NOTES_0), frames),
            every_bar(&key_frames(&NOTES_1), frames),
            BTreeSet::new(),
        ];
        for (track, of) in tracks.into_iter().enumerate() {
            let seen = rig.seen(of);
            let starts = starts(&seen.calls, frames);
            let keys: Vec<u64> = (seen.events.iter())
                .filter(|(_, ev)| {
                    matches!(
                        ev,
                        InstrumentEvent::NoteOn { .. } | InstrumentEvent::NoteOff { .. }
                    )
                })
                .map(|&(frame, _)| frame)
                .collect();
            let want: Vec<u64> = own[track].iter().copied().collect();
            assert_eq!(keys, want, "{plan:?}: the keys of track {track}");
            for start in &starts {
                assert!(
                    own[track].contains(start) || song.contains(start) || pieces.contains(start),
                    "{plan:?}: track {track} is cut at {start}"
                );
            }
            assert!(own[track].is_subset(&starts), "{plan:?}: track {track}");
            assert!(song.is_subset(&starts), "{plan:?}: track {track}");
        }
        // The test bites: the other track has keys where this one may not be cut.
        let foreign = (own[1].iter()).filter(|f| !song.contains(f) && !pieces.contains(f));
        assert!(foreign.count() >= 4, "{plan:?}");
        assert_eq!(common::audio_block_counts(), (0, 0));
    }
}

/// Rule 2: where the mute lane changes, the instrument and the slots of the track are cut on
/// the same frame, the sequence lets go there, and no other track is cut.
#[test]
fn a_mute_change_cuts_the_instrument_and_the_slots_on_its_frame() {
    let (mute, unmute) = (1_000, 2_100);
    for plan in PLANS {
        let mut rig = Rig::new(plan);
        let (voice, other) = (rig.voice(0), rig.voice(1));
        let slot = rig.witness(0, 0, None);
        // A key held over the mute.
        rig.notes(0, &[8], 4_000);
        let points = vec![(0, 0.0), (mute, 1.0), (unmute, 0.0)];
        let lane = AutoLane {
            target: AutoTarget::Mute,
            step: true,
            points,
            curves: Vec::new(),
            slot: 0,
            effect: None,
        };
        assert!(rig.parts.handle.set_automation(0, vec![lane]).is_ok());
        rig.send(EngineCommand::Play { from: 0 });
        rig.run(40_000);
        let frames = rig.left.len();

        let (down, muted, unmuted) = (frame_of(8), frame_of(mute), frame_of(unmute));
        for of in [voice, slot] {
            let starts = starts(&rig.seen(of).calls, frames);
            assert!(starts.contains(&muted), "{plan:?}");
            assert!(starts.contains(&unmuted), "{plan:?}");
        }
        // The instrument and the slot are cut on the same frames throughout.
        assert_eq!(rig.seen(voice).calls, rig.seen(slot).calls, "{plan:?}");
        let events = &rig.seen(voice).events;
        assert_eq!(events[0].0, down, "{plan:?}");
        assert!(events.iter().any(|(frame, _)| *frame == muted), "{plan:?}");
        assert!(
            events.iter().all(|(frame, _)| *frame <= muted),
            "{plan:?}: nothing is sent while muted, and the key that began before is not \
             pressed again: {events:?}"
        );
        // Heard from the frame of the key to the frame of the mute, to the frame.
        let (down, muted) = (down as usize, muted as usize);
        assert!(rig.left[..down].iter().all(|x| *x == 0.0), "{plan:?}");
        assert!(rig.left[down..muted].iter().all(|x| *x != 0.0), "{plan:?}");
        assert!(rig.left[muted..].iter().all(|x| *x == 0.0), "{plan:?}");
        // The track beside it is cut only where the pieces are.
        let pieces = rig.pieces();
        let beside = starts(&rig.seen(other).calls, frames);
        let beats = every_bar(&[0, BEAT, 2 * BEAT, 3 * BEAT], frames);
        assert!(
            beside
                .iter()
                .all(|f| pieces.contains(f) || beats.contains(f))
        );
        assert!(!beside.contains(&(muted as u64)), "{plan:?}");
        assert_eq!(common::audio_block_counts(), (0, 0));
    }
}

/// Rule 5, first half: a slot that hears another track hears every frame of it, on its
/// frame, however the two tracks are cut: silence where the other gave nothing.
#[test]
fn a_slot_hears_every_frame_of_a_track_that_is_cut_elsewhere() {
    // Also of a track that only the slots hear.
    for (plan, key_only) in PLANS
        .into_iter()
        .flat_map(|plan| [(plan, false), (plan, true)])
    {
        let mut rig = Rig::new(plan);
        rig.voice(0);
        rig.voice(1);
        if key_only {
            let tracks = [0].into_iter().collect();
            rig.send(EngineCommand::SetKeyOnlyTracks { tracks });
        }
        let hears = rig.witness(1, 0, Some(0));
        rig.notes(0, &NOTES_0, LONG);
        rig.notes(1, &NOTES_1, LONG);
        rig.play_the_bar();
        rig.run(2 * BAR as usize + 5_000);
        let frames = rig.left.len();

        let edges: Vec<u64> = every_bar(&key_frames(&NOTES_0), frames)
            .into_iter()
            .collect();
        let held = |n: u64| edges.partition_point(|edge| *edge <= n) % 2 == 1;
        let key = &rig.seen(hears).key;
        assert_eq!(key.len(), frames, "{plan:?}");
        for (n, heard) in key.iter().enumerate() {
            let n = n as u64;
            let want = if held(n) { value(n) } else { 0.0 };
            assert_eq!(*heard, want, "{plan:?}: frame {n}");
        }
        assert!(key.iter().any(|x| *x != 0.0));
        assert_eq!(common::audio_block_counts(), (0, 0));
    }
}

/// What the witnesses of the tracks that hear each other heard, and the left channel.
fn key_loop(plan: (usize, usize), in_order: bool) -> (Vec<Vec<f32>>, Vec<f32>) {
    let mut rig = Rig::new(plan);
    if in_order {
        rig.parts.engine.run_jobs_in_order();
    }
    // Track 1 hears track 0 and track 2; tracks 2 and 3 hear each other. In the order of the
    // tracks that is 0, 1, 2, 3; by levels track 2 is worked on before track 1.
    for (track, value) in [(0, 0.5), (1, 0.0625), (2, 0.25), (3, 0.125)] {
        rig.dc(track, value);
    }
    let witnesses = [
        rig.witness(1, 0, Some(0)),
        rig.witness(1, 1, Some(2)),
        rig.witness(2, 0, Some(3)),
        rig.witness(3, 0, Some(2)),
    ];
    rig.notes(0, &NOTES_0, LONG);
    rig.notes(1, &NOTES_1, LONG);
    rig.notes(2, &[400, 4_400], LONG);
    rig.play_the_bar();
    rig.run(BAR as usize + 5_000);
    assert_eq!(common::audio_block_counts(), (0, 0));
    let keys = witnesses.map(|of| rig.seen(of).key.clone());
    (keys.to_vec(), rig.left)
}

/// Rule 5, second half: of two tracks that hear each other the one that comes first hears
/// silence, also when the other is worked on before it; and running the jobs level after
/// level gives what running them in the order of the tracks gives.
#[test]
fn a_track_later_in_the_order_is_silence_to_a_slot_whenever_it_is_worked_on() {
    for plan in PLANS {
        let (keys, left) = key_loop(plan, false);
        let frames = left.len();
        for (heard, want) in keys.iter().zip([0.5, 0.0, 0.0, 0.25]) {
            assert_eq!(heard.len(), frames, "{plan:?}");
            assert!(heard.iter().all(|x| *x == want), "{plan:?}: {want}");
        }
        let (keys_in_order, left_in_order) = key_loop(plan, true);
        assert_eq!(keys, keys_in_order, "{plan:?}");
        let bits = |x: &[f32]| x.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&left), bits(&left_in_order), "{plan:?}");
    }
}
