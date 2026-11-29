//! 「フリーズ」 (round 14 M7, docs/architecture.md 27-11): the baked sound of a track stands for
//! its instrument and its slots. The baked sound here is what the same engine gave for the
//! track alone (fader at unity, pan in the middle, no sends), as the core's job renders it;
//! a feeder in the test plays the read-ahead thread.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use meloet_engine::{
    AutoLane, BlockTiming, ClipRegion, ClipTable, Effect, EffectContext, Engine, EngineCommand,
    EngineConfig, EngineParts, Instrument, InstrumentEvent, MixStrip, RETURNS, Sequence,
    SequenceEvent, StreamChunk, StreamLayout, StreamWant, StreamWriter, stream_ring,
};
use meloet_model::{AutoTarget, InsertId, Meter, Tempo, TempoMap, TempoPoint, Timeline};
use rtrb::Consumer;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
const TRACK: usize = 2;
const Q: u64 = meloet_model::TICKS_PER_QUARTER;
/// 10 ms.
const FADE: usize = 480;
/// The delay the instrument has and says.
const DELAY: usize = 96;

/// A tone for each key held, which stops a little after the key is let go; its output comes
/// `DELAY` frames late, as a plugin's does. Counts the frames it rendered.
struct Tones {
    /// Phase and level of each key; a level under 0 is a key on its way out.
    keys: [(f32, f32, bool); 128],
    line: Vec<[f32; 2]>,
    at: usize,
    rendered: Arc<AtomicU64>,
    /// The keys it was sent.
    events: Arc<AtomicU32>,
}

impl Tones {
    fn new(rendered: Arc<AtomicU64>, events: Arc<AtomicU32>) -> Tones {
        Tones {
            keys: [(0.0, 0.0, false); 128],
            line: vec![[0.0; 2]; DELAY],
            at: 0,
            rendered,
            events,
        }
    }
}

impl Instrument for Tones {
    fn prepare(&mut self, _: f32, _: usize) {}

    fn event(&mut self, ev: InstrumentEvent) {
        if matches!(ev, InstrumentEvent::NoteOn { .. }) {
            self.events.fetch_add(1, Relaxed);
        }
        match ev {
            InstrumentEvent::NoteOn { note, velocity } if velocity > 0 => {
                self.keys[usize::from(note)] = (0.0, f32::from(velocity) / 127.0, true);
            }
            InstrumentEvent::NoteOn { note, .. } | InstrumentEvent::NoteOff { note } => {
                self.keys[usize::from(note)].2 = false;
            }
            InstrumentEvent::AllNotesOff => {
                for key in &mut self.keys {
                    key.2 = false;
                }
            }
            _ => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.rendered.fetch_add(left.len() as u64, Relaxed);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let mut sum = [0.0f32; 2];
            for (note, (phase, level, held)) in self.keys.iter_mut().enumerate() {
                if *level <= 0.0 {
                    continue;
                }
                let hz = 110.0 + 11.0 * note as f32;
                *phase = (*phase + hz / RATE as f32).fract();
                let tone = (*phase * std::f32::consts::TAU).sin() * *level * 0.2;
                sum[0] += tone;
                sum[1] += tone * 0.5;
                if !*held {
                    // Gone in 100 frames, down to nothing exactly.
                    *level = (*level - 0.01).max(0.0);
                }
            }
            let late = std::mem::replace(&mut self.line[self.at], sum);
            self.at = (self.at + 1) % DELAY;
            *l = late[0];
            *r = late[1];
        }
    }

    fn reset(&mut self) {
        self.keys = [(0.0, 0.0, false); 128];
        self.line.iter_mut().for_each(|f| *f = [0.0; 2]);
    }

    fn latency(&self) -> u32 {
        DELAY as u32
    }
}

/// Multiplies by its one value, which a lane moves.
struct Level(f32);

impl Effect for Level {
    fn prepare(&mut self, _: f32, _: usize) {}
    fn set_param(&mut self, _: u32, value: f32) {
        self.0 = value;
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &EffectContext) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l *= 0.5 + self.0;
            *r *= 0.5 + self.0;
        }
    }
    fn reset(&mut self) {}
    fn latency(&self) -> u32 {
        0
    }
}

/// Plays the read-ahead thread: the frames of `baked` (one for each frame of the song from
/// its head) go into the ring where the engine wants them.
struct Feeder {
    writer: StreamWriter,
    wants: Consumer<StreamWant>,
    map: Arc<TempoMap>,
    baked: Arc<Vec<[f32; 2]>>,
    now: Option<(u32, StreamLayout, u64)>,
    on: bool,
}

impl Feeder {
    fn run(&mut self) {
        let mut fresh = false;
        while let Ok(want) = self.wants.pop() {
            assert_eq!(want.track, TRACK as u32);
            match &mut self.now {
                Some((generation, _, next)) if *generation == want.generation => {
                    *next = (*next).max(want.frame);
                }
                _ => {
                    let layout = StreamLayout::new(&want, &self.map, f64::from(RATE));
                    self.now = Some((want.generation, layout, want.frame));
                    fresh = true;
                }
            }
        }
        let Some((generation, layout, next)) = &mut self.now else {
            return;
        };
        while self.on && (fresh || self.writer.waiting_frames() < RATE as usize) {
            let (song, run) = layout.at(*next);
            let frames = run.min(1_024).min(self.writer.room_frames() as u64) as u32;
            if frames == 0 {
                break;
            }
            let data: Vec<f32> = (song..song + u64::from(frames))
                .flat_map(|s| self.baked.get(s as usize).copied().unwrap_or([0.0; 2]))
                .collect();
            let chunk = StreamChunk {
                generation: *generation,
                first_frame: *next,
                frames,
            };
            assert!(self.writer.push(chunk, &data));
            *next += u64::from(frames);
        }
    }
}

struct Rig {
    parts: EngineParts,
    feeder: Option<Feeder>,
    rendered: Arc<AtomicU64>,
    events: Arc<AtomicU32>,
    /// Blocks rendered.
    done: usize,
}

const STILL_BLOCKS: usize = 8;

/// 120 a minute, slowing down to 90 over the second bar, then 150 at once.
fn winding() -> Arc<TempoMap> {
    let tempo = |centi| Tempo::from_centi(centi).unwrap();
    let timeline = Timeline {
        tempo: tempo(12_000),
        meter: Meter::FOUR_FOUR,
        head_ramp: false,
        tempo_points: vec![
            TempoPoint {
                tick: 4 * Q,
                tempo: tempo(12_000),
                ramp: true,
            },
            TempoPoint {
                tick: 8 * Q,
                tempo: tempo(9_000),
                ramp: false,
            },
            TempoPoint {
                tick: 10 * Q,
                tempo: tempo(15_000),
                ramp: false,
            },
        ],
        meter_changes: Vec::new(),
    };
    Arc::new(TempoMap::new(&timeline))
}

/// Short notes on every quarter note for 16 of them, some at once.
fn notes() -> Vec<SequenceEvent> {
    let mut events = Vec::new();
    for n in 0..16u64 {
        let note = 40 + (n * 7 % 24) as u8;
        let on = InstrumentEvent::NoteOn {
            note,
            velocity: 60 + (n * 9 % 60) as u8,
        };
        events.push(SequenceEvent {
            tick: n * Q,
            event: on,
        });
        events.push(SequenceEvent {
            tick: n * Q + Q / 2,
            event: InstrumentEvent::NoteOff { note },
        });
    }
    events.sort_by_key(|e| e.tick);
    events
}

fn slot_lane() -> AutoLane {
    AutoLane {
        target: AutoTarget::Insert {
            insert: InsertId(1),
            param: 0,
        },
        step: false,
        points: vec![(0, 0.1), (6 * Q, 0.9), (12 * Q, 0.3)],
        curves: Vec::new(),
        slot: 0,
        effect: None,
    }
}

fn fader_lane() -> AutoLane {
    AutoLane {
        target: AutoTarget::Volume,
        step: false,
        points: vec![(0, 0.9), (8 * Q, 0.4), (16 * Q, 0.8)],
        curves: Vec::new(),
        slot: 0,
        effect: None,
    }
}

impl Rig {
    /// The track with its instrument, its slot and the lane of the slot. `strip`: also the
    /// fader, the pan, a send before the fader and one after it, and the fader's lane.
    fn new(map: &Arc<TempoMap>, strip: bool) -> Rig {
        Rig::with(map, strip, false)
    }

    /// `fader`: also a lane of the fader.
    fn with(map: &Arc<TempoMap>, strip: bool, fader: bool) -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        assert!(parts.handle.set_tempo_map(map.clone()).is_ok());
        let (rendered, events) = (Arc::default(), Arc::default());
        let tones = Tones::new(Arc::clone(&rendered), Arc::clone(&events));
        assert!(parts.handle.swap_instrument(TRACK, Box::new(tones)).is_ok());
        let slot = MixStrip::Track(TRACK);
        assert!(
            (parts.handle)
                .set_effect(slot, 0, Some(Box::new(Level(0.5))))
                .is_ok()
        );
        assert!(
            (parts.handle)
                .swap_sequence(TRACK, Sequence::new(notes()))
                .is_ok()
        );
        let mut lanes = vec![slot_lane()];
        let mut rig = Rig {
            parts,
            feeder: None,
            rendered,
            events,
            done: 0,
        };
        if fader {
            lanes.push(fader_lane());
        }
        if strip {
            rig.send(EngineCommand::SetStrip {
                strip: slot,
                gain: 0.7,
                pan: 0.35,
            });
            let mut sends = [0.0; RETURNS];
            sends[0] = 0.5;
            sends[1] = 0.25;
            rig.send(EngineCommand::SetSends {
                track: TRACK,
                sends,
                pre: 0b10,
            });
        }
        assert!(rig.parts.handle.set_automation(TRACK, lanes).is_ok());
        rig
    }

    /// The baked sound as the track's clips, from the head of the song to its end.
    fn bake(&mut self, map: &Arc<TempoMap>, baked: &Arc<Vec<[f32; 2]>>) {
        self.freeze(false);
        let (writer, reader) = stream_ring(RATE);
        assert!(self.parts.handle.set_stream(TRACK, Some(reader)).is_ok());
        let wants = self.parts.handle.take_stream_wants().unwrap();
        self.feeder = Some(Feeder {
            writer,
            wants,
            map: map.clone(),
            baked: baked.clone(),
            now: None,
            on: true,
        });
        let region = ClipRegion {
            start: 0,
            end: baked.len() as u64,
            fade_in: 0,
            fade_out: 0,
            gain: 1.0,
        };
        let table = ClipTable::new(vec![region]).unwrap();
        assert!(
            self.parts
                .handle
                .set_clips(TRACK, Some(table), true)
                .is_ok()
        );
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok());
    }

    fn freeze(&mut self, on: bool) {
        self.send(EngineCommand::SetFrozen { track: TRACK, on });
    }

    fn blocks(&mut self, count: usize) -> Vec<[f32; 2]> {
        let mut out = vec![0.0f32; BLOCK * 2];
        let mut all = Vec::with_capacity(count * BLOCK);
        for _ in 0..count {
            if let Some(feeder) = &mut self.feeder {
                feeder.run();
            }
            self.parts.engine.process(&mut out, BlockTiming::default());
            all.extend(out.as_chunks::<2>().0.iter().copied());
            self.parts.handle.drop_retired();
            self.done += 1;
        }
        all
    }

    /// From the head of the song, `count` blocks. Every rig stands still for as many blocks
    /// first, so that what moves at the start (a value on its way to its lane) is as far.
    fn play(&mut self, count: usize) -> Vec<[f32; 2]> {
        let still = STILL_BLOCKS - self.done;
        self.blocks(still);
        self.send(EngineCommand::Play { from: 0 });
        self.blocks(count)
    }
}

/// 16 quarter notes of the winding map and a second more.
const SONG_BLOCKS: usize = 1_900;

/// The track alone, as the core's job renders it for the baked sound.
fn baked(map: &Arc<TempoMap>) -> Arc<Vec<[f32; 2]>> {
    Arc::new(Rig::new(map, false).play(SONG_BLOCKS))
}

fn close(a: &[[f32; 2]], b: &[[f32; 2]], from: usize, to: usize, what: &str) {
    for n in from..to {
        for side in 0..2 {
            assert!(
                (a[n][side] - b[n][side]).abs() <= 2e-6,
                "{what}: frame {n}, side {side}: {} and {}",
                a[n][side],
                b[n][side]
            );
        }
    }
}

fn no_memory_was_taken() {
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn a_frozen_track_sounds_as_it_did_live_with_fader_pan_and_sends_still_live() {
    let map = winding();
    let baked = baked(&map);
    assert!(baked.iter().any(|f| f[0].abs() > 0.05), "the track sounds");
    let live = Rig::new(&map, true).play(SONG_BLOCKS);

    let mut frozen = Rig::new(&map, true);
    frozen.bake(&map, &baked);
    frozen.freeze(true);
    let out = frozen.play(SONG_BLOCKS);
    close(&out, &live, 0, live.len(), "frozen from the head");
    // Its instrument rested: the frames it rendered are those before the freeze took.
    assert!(frozen.rendered.load(Relaxed) <= 3 * BLOCK as u64);
    // No key of its sequence was sent to it.
    assert_eq!(frozen.events.load(Relaxed), 0);
    assert_eq!(frozen.parts.handle.meters().stream_missing(), 0);
    no_memory_was_taken();
}

#[test]
fn freezing_while_the_song_plays_is_one_sound_going_over_into_the_same_sound() {
    let map = winding();
    let baked = baked(&map);
    let live = Rig::new(&map, true).play(SONG_BLOCKS);

    let mut rig = Rig::new(&map, true);
    rig.bake(&map, &baked);
    let mut out = rig.play(400);
    assert_eq!(
        rig.rendered.load(Relaxed),
        (STILL_BLOCKS + 400) as u64 * BLOCK as u64
    );
    rig.freeze(true);
    out.extend(rig.blocks(400));
    let rested = rig.rendered.load(Relaxed);
    out.extend(rig.blocks(300));
    assert_eq!(rig.rendered.load(Relaxed), rested, "the instrument rests");
    // Live and baked are the same sound, so nothing is heard of the freeze.
    close(&out, &live, 0, out.len(), "over the freeze");

    // Thawed, the instrument picks up at the position: what it was not sent while it rested
    // does not sound, so the key held then is missing until the next key.
    let events = rig.events.load(Relaxed);
    let at = out.len();
    rig.freeze(false);
    out.extend(rig.blocks(SONG_BLOCKS - 1_100));
    assert!(rig.events.load(Relaxed) > events);
    assert!(rig.rendered.load(Relaxed) > rested);
    let frame_of = |tick: u64| map.frame_of(tick as f64, 0.0, f64::from(RATE)) as usize;
    let next_key = (0..16).map(|n| frame_of(n * Q)).find(|f| *f > at + FADE);
    let next_key = next_key.expect("a key after the thaw");
    close(&out, &live, next_key + DELAY, live.len(), "after the thaw");
    no_memory_was_taken();
}

#[test]
fn a_track_frozen_with_no_audio_in_the_ring_keeps_sounding_live() {
    let map = winding();
    let baked = baked(&map);
    let live = Rig::new(&map, true).play(600);

    let mut rig = Rig::new(&map, true);
    rig.bake(&map, &baked);
    rig.feeder.as_mut().unwrap().on = false;
    let mut out = rig.play(200);
    rig.freeze(true);
    out.extend(rig.blocks(200));
    close(&out, &live, 0, out.len(), "waiting for the audio");
    // The disk comes back: then it goes over.
    rig.feeder.as_mut().unwrap().on = true;
    out.extend(rig.blocks(200));
    close(&out, &live, 0, out.len(), "once the audio is there");
    let rested = rig.rendered.load(Relaxed);
    rig.blocks(10);
    assert_eq!(rig.rendered.load(Relaxed), rested);
    no_memory_was_taken();
}

#[test]
fn the_baked_sound_never_goes_through_the_slots_also_when_it_is_not_heard() {
    let map = winding();
    let baked = baked(&map);
    let live = Rig::new(&map, true).play(600);

    let mut rig = Rig::new(&map, true);
    rig.bake(&map, &baked);
    rig.freeze(true);
    rig.blocks(2);
    rig.freeze(false);
    // Not frozen any more, with the clips still there: only the instrument is heard.
    let out = rig.play(600);
    close(&out, &live, 0, out.len(), "thawed before the song played");
    no_memory_was_taken();
}

#[test]
fn the_lanes_of_the_fader_play_over_the_baked_sound() {
    let map = winding();
    let baked = baked(&map);
    let live = Rig::with(&map, true, true).play(SONG_BLOCKS);
    let plain = Rig::new(&map, true).play(SONG_BLOCKS);

    let mut frozen = Rig::with(&map, true, true);
    frozen.bake(&map, &baked);
    frozen.freeze(true);
    let out = frozen.play(SONG_BLOCKS);
    // The lane is read at the ends of the stretches, which the notes of a live track cut
    // shorter: the fader is the same to a thousandth.
    let mut moved = false;
    for n in 0..live.len() {
        for side in 0..2 {
            let (a, b) = (out[n][side], live[n][side]);
            assert!(
                (a - b).abs() <= 1e-3 * b.abs() + 2e-6,
                "frame {n}: {a} and {b}"
            );
            moved |= (b - plain[n][side]).abs() > 0.01;
        }
    }
    assert!(moved, "the lane moves the fader");
}
