//! 「何の音で下げるか」 (round 13 P2): a slot of a track hears another track's sound after its
//! fader, over the same frames, whatever the seats of the two (docs/architecture.md 19-11).
//! The instruments and effects here are arithmetic, so that every sample can be said in
//! advance.

mod common;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    INSERT_SLOTS, Instrument, InstrumentEvent, MixStrip, RAMP_S, TrackSet,
};

const RATE: usize = 48_000;
const RAMP: usize = (RAMP_S * RATE as f32) as usize;

/// Counts the frames it has given: frame n is `n × step` on the left and twice that on the
/// right, so that a frame heard late or early shows.
struct Count {
    n: u32,
    step: f32,
}

impl Instrument for Count {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.n = (self.n + 1) % 10_000;
            *l = self.n as f32 * self.step;
            *r = 2.0 * *l;
        }
    }
    fn reset(&mut self) {}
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

/// Gives what it hears: the key when it has one, or its own sound times `own`.
struct Hear {
    own: f32,
}

impl Effect for Hear {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s *= self.own;
        }
    }
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        _ctx: &EffectContext,
    ) {
        assert_eq!((key_l.len(), key_r.len()), (left.len(), right.len()));
        left.copy_from_slice(key_l);
        right.copy_from_slice(key_r);
    }
    fn reset(&mut self) {}
}

struct Rig {
    parts: EngineParts,
}

impl Rig {
    fn new() -> Rig {
        let mut rig = Rig {
            parts: Engine::new(EngineConfig::default()),
        };
        rig.run(256);
        rig
    }

    fn instrument(&mut self, track: usize, instrument: Box<dyn Instrument>) {
        assert!(self.parts.handle.swap_instrument(track, instrument).is_ok());
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok(), "command ring full");
    }

    fn level(&mut self, track: usize, gain: f32, pan: f32) {
        let strip = MixStrip::Track(track);
        self.send(EngineCommand::SetStrip { strip, gain, pan });
    }

    fn hear(&mut self, track: usize, slot: usize, own: f32) {
        let effect: Box<dyn Effect> = Box::new(Hear { own });
        let strip = MixStrip::Track(track);
        assert!(
            self.parts
                .handle
                .set_effect(strip, slot, Some(effect))
                .is_ok()
        );
    }

    fn key(&mut self, track: usize, slot: usize, source: Option<usize>) {
        self.send(EngineCommand::SetKey {
            track,
            slot,
            source,
        });
    }

    fn key_only(&mut self, tracks: &[usize]) {
        let tracks = tracks.iter().copied().collect::<TrackSet>();
        self.send(EngineCommand::SetKeyOnlyTracks { tracks });
    }

    /// Renders `frames` frames in blocks of `block` and returns left and right.
    fn run_in(&mut self, frames: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let mut out = vec![0.0f32; block * 2];
        while left.len() < frames {
            let n = block.min(frames - left.len());
            let out = &mut out[..n * 2];
            self.parts.engine.process(out, BlockTiming::default());
            for frame in out.as_chunks::<2>().0 {
                left.push(frame[0]);
                right.push(frame[1]);
            }
        }
        (left, right)
    }

    fn run(&mut self, frames: usize) -> (Vec<f32>, Vec<f32>) {
        self.run_in(frames, 256)
    }

    fn settle(&mut self) {
        self.run(RAMP + 512);
    }

    fn check_rules(&self) {
        assert_eq!(common::audio_block_counts(), (0, 0));
    }
}

/// What `Count` with `step` gives at its frames `n`, after a fader of `gain` and the middle.
fn counted(step: f32, gain: f32, n: u32) -> (f32, f32) {
    let l = n as f32 * step * gain;
    (l, 2.0 * l)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + b.abs())
}

/// Seat `source` counts (fader `gain`); seat `hearer` gives what its slot hears of it, and
/// nothing of its own. The master is the two added up: twice the source, frame by frame,
/// in every block size, when the slot hears the very frames the source gives.
fn heard_in_the_same_frames(source: usize, hearer: usize) {
    let mut rig = Rig::new();
    let (step, gain) = (1e-5, 0.5);
    rig.instrument(source, Box::new(Count { n: 0, step }));
    rig.instrument(hearer, Box::new(Dc(0.25)));
    rig.level(source, gain, 0.0);
    rig.hear(hearer, 1, 0.0);
    rig.key(hearer, 1, Some(source));
    rig.settle();
    for block in [256, 64, 1, 333, 1024, 2048] {
        let (left, right) = rig.run_in(4096, block);
        // The frame the source counts from is where it got to: find it from the first frame.
        let first = (left[0] / 2.0 / (step * gain)).round() as u32;
        for (i, (l, r)) in left.iter().zip(&right).enumerate() {
            let n = (first + i as u32) % 10_000;
            let (want_l, want_r) = counted(step, gain, n);
            assert!(
                near(*l, 2.0 * want_l) && near(*r, 2.0 * want_r),
                "seats {source} → {hearer}, blocks of {block}, frame {i}: {l} {r}, want {} {}",
                2.0 * want_l,
                2.0 * want_r
            );
        }
    }
    rig.check_rules();
}

#[test]
fn a_slot_hears_a_track_after_its_fader_in_the_same_frames_whichever_seat_comes_first() {
    heard_in_the_same_frames(5, 2);
    heard_in_the_same_frames(2, 5);
    // The audition seat is a track as the others.
    heard_in_the_same_frames(64, 0);
}

#[test]
fn a_track_heard_by_a_track_that_is_heard_comes_before_both() {
    let mut rig = Rig::new();
    let (step, gain) = (1e-5, 0.5);
    // 1 hears 3, which hears 7, which counts; 3 and 1 give only what they hear.
    rig.instrument(7, Box::new(Count { n: 0, step }));
    rig.instrument(3, Box::new(Dc(0.25)));
    rig.instrument(1, Box::new(Dc(0.25)));
    rig.level(7, gain, 0.0);
    rig.hear(3, 0, 0.0);
    rig.hear(1, 2, 0.0);
    rig.key(3, 0, Some(7));
    rig.key(1, 2, Some(3));
    rig.settle();
    let (left, _) = rig.run_in(2048, 333);
    let first = (left[0] / 3.0 / (step * gain)).round() as u32;
    for (i, l) in left.iter().enumerate() {
        let n = (first + i as u32) % 10_000;
        assert!(near(*l, 3.0 * counted(step, gain, n).0), "frame {i}: {l}");
    }
    rig.check_rules();
}

#[test]
fn a_slot_that_hears_nothing_or_its_own_track_hears_its_own_sound() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.25)));
    rig.hear(0, 0, 0.5);
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.125));
    // A source that is the track itself is no source.
    rig.key(0, 0, Some(0));
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.125));
    // A track with nothing on it gives silence to what hears it.
    rig.key(0, 0, Some(9));
    rig.settle();
    assert_eq!(rig.run(1).0[0], 0.0);
    rig.key(0, 0, None);
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.125));
    rig.check_rules();
}

#[test]
fn the_mark_belongs_to_the_slot_moves_with_it_and_goes_with_the_track() {
    let mut rig = Rig::new();
    rig.instrument(4, Box::new(Dc(0.1)));
    rig.instrument(0, Box::new(Dc(0.25)));
    rig.hear(0, 0, 0.0);
    rig.key(0, 0, Some(4));
    rig.settle();
    // Track 0 gives track 4's 0.1, and 4 its own 0.1.
    assert!(near(rig.run(1).0[0], 0.2));
    // The slot goes to the last place: what it hears goes with it.
    rig.send(EngineCommand::MoveEffect {
        strip: MixStrip::Track(0),
        from: 0,
        to: 3,
    });
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.2));
    // Another effect in the slot hears the same.
    rig.hear(0, 3, 0.0);
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.2));
    // An emptied track hears its own sound again in every slot.
    rig.send(EngineCommand::ClearTrack { track: 0 });
    rig.instrument(0, Box::new(Dc(0.25)));
    rig.hear(0, 3, 0.5);
    rig.settle();
    assert!(near(rig.run(1).0[0], 0.225));
    rig.check_rules();
}

#[test]
fn a_track_only_the_keys_hear_is_out_of_the_master_the_returns_and_its_meter_over_the_ramp() {
    let mut rig = Rig::new();
    let meters = rig.parts.handle.meters().clone();
    rig.instrument(6, Box::new(Dc(0.1)));
    rig.instrument(2, Box::new(Dc(0.25)));
    rig.send(EngineCommand::SetSends {
        track: 6,
        sends: meloet_engine::sends_ab(1.0, 0.0),
        pre: 0,
    });
    rig.hear(2, 0, 0.0);
    rig.key(2, 0, Some(6));
    rig.settle();
    meters.take_track_peak(6);
    meters.take_return_peak(0);
    // Track 2 gives 0.1 (what it hears of 6), 6 gives its own 0.1, and return A 0.1 of it.
    let heard = rig.run(1).0[0];
    assert!(heard > 0.2, "{heard}");
    rig.key_only(&[6]);
    let (left, _) = rig.run(RAMP + 256);
    // No jump on the way, and at the end only what track 2 hears.
    let steepest = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(steepest < 2.0 * heard / RAMP as f32, "{steepest}");
    assert!(near(*left.last().unwrap(), 0.1), "{}", left.last().unwrap());
    meters.take_track_peak(6);
    meters.take_return_peak(0);
    rig.run(256);
    assert_eq!(meters.take_track_peak(6), [0.0, 0.0]);
    assert_eq!(meters.take_return_peak(0), [0.0, 0.0]);
    // Back again.
    rig.key_only(&[]);
    rig.settle();
    assert!(near(rig.run(1).0[0], heard));
    rig.check_rules();
}

#[test]
fn tracks_that_hear_each_other_round_in_a_loop_still_sound() {
    let mut rig = Rig::new();
    rig.instrument(1, Box::new(Dc(0.1)));
    rig.instrument(2, Box::new(Dc(0.2)));
    rig.hear(1, 0, 0.0);
    rig.hear(2, 0, 0.0);
    rig.key(1, 0, Some(2));
    rig.key(2, 0, Some(1));
    rig.settle();
    let (left, right) = rig.run(1024);
    assert!(left.iter().chain(&right).all(|s| s.is_finite()));
    rig.check_rules();
}

#[test]
fn keys_moving_about_never_touch_the_allocator() {
    let mut rig = Rig::new();
    for track in 0..16 {
        rig.instrument(
            track,
            Box::new(Count {
                n: track as u32 * 7,
                step: 1e-6,
            }),
        );
    }
    let mut seed = 777u32;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut out = vec![0.0f32; 2048 * 2];
    for block in 0..3000usize {
        let track = next(17);
        match next(8) {
            0 | 1 => rig.hear(track, next(INSERT_SLOTS), next(2) as f32),
            2 | 3 => {
                let source = [None, Some(next(17)), Some(next(70))][next(3)];
                rig.key(track, next(INSERT_SLOTS + 1), source);
            }
            4 => {
                let set: Vec<usize> = (0..next(5)).map(|_| next(17)).collect();
                rig.key_only(&set);
            }
            5 => rig.send(EngineCommand::MoveEffect {
                strip: MixStrip::Track(track),
                from: next(INSERT_SLOTS),
                to: next(INSERT_SLOTS),
            }),
            6 if block % 40 == 0 => {
                rig.send(EngineCommand::ClearTrack { track });
                rig.instrument(track, Box::new(Dc(0.01)));
            }
            6 => rig.level(track, next(11) as f32 / 10.0, next(21) as f32 / 10.0 - 1.0),
            _ => rig.send(EngineCommand::SetBypass {
                strip: MixStrip::Track(track),
                slot: next(INSERT_SLOTS),
                bypassed: next(2) == 0,
            }),
        }
        let frames = [64, 256, 1024, 2048, 333, 1][block % 6];
        let out = &mut out[..frames * 2];
        rig.parts.engine.process(out, BlockTiming::default());
        assert!(out.iter().all(|s| s.is_finite()));
        rig.parts.handle.drop_retired();
    }
    rig.check_rules();
}
