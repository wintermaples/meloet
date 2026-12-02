//! Sends and buses (round 14 M1): up to eight returns, sends taken before or after the
//! fader, and buses that go into other buses, each rendered after the buses that go to it,
//! in the same block. The instruments and effects here are arithmetic, so that every sample
//! can be said in advance.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts, FADE_S,
    FOLDER_BUSES, Instrument, InstrumentEvent, MixStrip, RAMP_S, RETURNS, TrackSet, pan_gains,
};

const RATE: usize = 48_000;
const RAMP: usize = (RAMP_S * RATE as f32) as usize;
const FADE: usize = (FADE_S * RATE as f32) as usize;

/// The same value on every frame.
struct Dc(f32, f32);

impl Instrument for Dc {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(self.0);
        right.fill(self.1);
    }
    fn reset(&mut self) {}
}

/// Counts the frames it has given: frame n is `n × step`.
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
            *r = *l;
        }
    }
    fn reset(&mut self) {}
}

/// Multiplies by its value, or adds it; counts the frames it was given.
struct Fx {
    add: bool,
    value: f32,
    frames: Arc<AtomicUsize>,
}

impl Effect for Fx {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        self.frames.fetch_add(left.len(), Relaxed);
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s = if self.add {
                *s + self.value
            } else {
                *s * self.value
            };
        }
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

    fn level(&mut self, strip: MixStrip, gain: f32, pan: f32) {
        self.send(EngineCommand::SetStrip { strip, gain, pan });
    }

    /// `(bus, gain, pre)` for each send that gives something.
    fn sends(&mut self, track: usize, sends: &[(usize, f32, bool)]) {
        let mut gains = [0.0; RETURNS];
        let mut before = 0u8;
        for &(bus, gain, pre) in sends {
            gains[bus] = gain;
            before |= u8::from(pre) << bus;
        }
        self.send(EngineCommand::SetSends {
            track,
            sends: gains,
            pre: before,
        });
    }

    fn route(&mut self, track: usize, folder: Option<usize>) {
        self.send(EngineCommand::SetTrackFolder { track, folder });
    }

    fn out(&mut self, folder: usize, to: Option<usize>) {
        self.send(EngineCommand::SetFolderOut { folder, to });
    }

    fn fx(&mut self, strip: MixStrip, add: bool, value: f32) -> Arc<AtomicUsize> {
        let frames = Arc::new(AtomicUsize::new(0));
        let effect: Box<dyn Effect> = Box::new(Fx {
            add,
            value,
            frames: frames.clone(),
        });
        assert!(self.parts.handle.set_effect(strip, 0, Some(effect)).is_ok());
        frames
    }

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

    /// What comes out once every ramp and fade is over.
    fn settled(&mut self) -> (f32, f32) {
        self.run(RAMP.max(FADE) + 512);
        let (left, right) = self.run(1);
        (left[0], right[0])
    }

    fn check_rules(&self) {
        assert_eq!(common::audio_block_counts(), (0, 0));
    }
}

fn near(got: (f32, f32), want: (f32, f32)) {
    assert!(
        (got.0 - want.0).abs() < 1e-5 && (got.1 - want.1).abs() < 1e-5,
        "got {got:?}, wanted {want:?}"
    );
}

fn largest_step(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn every_one_of_the_eight_returns_takes_sends_and_goes_to_the_master() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.2)));
    near(rig.settled(), (0.1, 0.2));
    // An empty return at unity gives back what it is sent.
    rig.sends(0, &[(2, 0.5, false), (7, 0.25, false)]);
    near(rig.settled(), (0.1 * 1.75, 0.2 * 1.75));
    let meters = rig.parts.handle.meters().clone();
    for bus in 0..RETURNS {
        meters.take_return_peak(bus);
    }
    rig.run(256);
    let peaks: Vec<[f32; 2]> = (0..RETURNS).map(|b| meters.take_return_peak(b)).collect();
    for (bus, peak) in peaks.iter().enumerate() {
        let want = match bus {
            2 => [0.05, 0.1],
            7 => [0.025, 0.05],
            _ => [0.0, 0.0],
        };
        assert!(
            (peak[0] - want[0]).abs() < 1e-6 && (peak[1] - want[1]).abs() < 1e-6,
            "return {bus}: {peak:?}"
        );
    }
    // Each return has its own inserts, fader and pan.
    rig.fx(MixStrip::Return(7), false, 4.0);
    rig.level(MixStrip::Return(2), 0.5, 1.0);
    let [l, r] = pan_gains(1.0);
    near(
        rig.settled(),
        (
            0.1 + 0.05 * 0.5 * l + 0.025 * 4.0,
            0.2 + 0.1 * 0.5 * r + 0.05 * 4.0,
        ),
    );
    // All eight at once.
    let all: Vec<(usize, f32, bool)> = (0..RETURNS).map(|b| (b, 0.1, false)).collect();
    rig.sends(1, &all);
    rig.instrument(1, Box::new(Dc(0.2, 0.2)));
    rig.sends(0, &[]);
    rig.level(MixStrip::Return(2), 1.0, 0.0);
    // Track 0, track 1, seven returns at unity and return 7 through its ×4.
    let want = 0.1 + 0.2 + 0.02 * 7.0 + 0.02 * 4.0;
    near(rig.settled(), (want, want + 0.1));
    rig.check_rules();
}

#[test]
fn a_send_before_the_fader_follows_neither_fader_nor_pan() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.2)));
    rig.level(MixStrip::Track(0), 0.5, 1.0);
    let [l, r] = pan_gains(1.0);
    let post = (0.1 * 0.5 * l, 0.2 * 0.5 * r);
    near(rig.settled(), post);
    // After the fader: what the master gets, once more.
    rig.sends(0, &[(3, 1.0, false)]);
    near(rig.settled(), (post.0 * 2.0, post.1 * 2.0));
    // Before it: the track as its slots leave it.
    rig.sends(0, &[(3, 1.0, true)]);
    near(rig.settled(), (post.0 + 0.1, post.1 + 0.2));
    // The fader all the way down: only the send is left.
    rig.level(MixStrip::Track(0), 0.0, 0.0);
    near(rig.settled(), (0.1, 0.2));
    // The slots come before the place the send is taken at.
    rig.fx(MixStrip::Track(0), false, 3.0);
    near(rig.settled(), (0.3, 0.6));
    // One send before and one after, on the same track.
    rig.level(MixStrip::Track(0), 1.0, 0.0);
    rig.sends(0, &[(3, 0.25, true), (4, 0.25, false)]);
    near(rig.settled(), (0.3 * 1.5, 0.6 * 1.5));
    rig.check_rules();
}

#[test]
fn a_send_goes_from_after_the_fader_to_before_it_without_a_jump() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.level(MixStrip::Track(0), 0.0, 0.0);
    rig.sends(0, &[(1, 1.0, false)]);
    near(rig.settled(), (0.0, 0.0));
    rig.sends(0, &[(1, 1.0, true)]);
    let (left, _) = rig.run(RAMP + 256);
    let step = 0.1 / RAMP as f32;
    assert!(
        largest_step(&left) <= step * 1.01,
        "{}",
        largest_step(&left)
    );
    assert!((left[RAMP] - 0.1).abs() < 1e-6);
    assert!(left[RAMP / 2] > 0.04 && left[RAMP / 2] < 0.06);
    // And back, turning around half way.
    rig.sends(0, &[(1, 1.0, false)]);
    let (left, _) = rig.run(RAMP / 2);
    assert!(largest_step(&left) <= step * 1.01);
    rig.sends(0, &[(1, 1.0, true)]);
    let (left, _) = rig.run(RAMP + 256);
    assert!(largest_step(&left) <= step * 1.01);
    assert!((left[RAMP] - 0.1).abs() < 1e-6);
    rig.check_rules();
}

#[test]
fn a_track_only_the_keys_hear_sends_nothing_before_its_fader_either() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.sends(0, &[(0, 1.0, true), (5, 1.0, false)]);
    near(rig.settled(), (0.3, 0.3));
    rig.send(EngineCommand::SetKeyOnlyTracks {
        tracks: [0usize].into_iter().collect::<TrackSet>(),
    });
    let (left, _) = rig.run(RAMP + 256);
    assert!(largest_step(&left) <= 0.3 / RAMP as f32 * 1.01);
    near(rig.settled(), (0.0, 0.0));
    rig.send(EngineCommand::SetKeyOnlyTracks {
        tracks: TrackSet::default(),
    });
    near(rig.settled(), (0.3, 0.3));
    rig.check_rules();
}

/// Gives what is not a number.
struct Broken;

impl Instrument for Broken {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(f32::NAN);
        right.fill(f32::INFINITY);
    }
    fn reset(&mut self) {}
}

#[test]
fn what_is_not_a_number_reaches_no_return_and_no_bus() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.instrument(1, Box::new(Broken));
    // Its fader down does not make it a number: the send before the fader is left out too.
    rig.level(MixStrip::Track(1), 0.0, 0.0);
    rig.sends(1, &[(0, 1.0, true), (6, 1.0, false)]);
    rig.route(1, Some(2));
    rig.out(2, Some(4));
    rig.sends(0, &[(6, 1.0, false)]);
    near(rig.settled(), (0.2, 0.2));
    let meters = rig.parts.handle.meters().clone();
    rig.run(256);
    assert!(meters.take_return_peak(0).iter().all(|p| *p == 0.0));
    assert!(meters.take_master_peak().iter().all(|p| p.is_finite()));
    rig.check_rules();
}

#[test]
fn a_return_with_effects_runs_with_nothing_sent_and_one_without_rests() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    // +0.5 with nothing sent to it: an effect's tail is heard.
    let frames = rig.fx(MixStrip::Return(5), true, 0.5);
    near(rig.settled(), (0.6, 0.6));
    let before = frames.load(Relaxed);
    rig.run(512);
    assert_eq!(frames.load(Relaxed) - before, 512);
    // A return that rested takes its fader at once: no way from an old value is heard when
    // something is sent to it later.
    rig.level(MixStrip::Return(6), 0.0, 0.0);
    rig.run(64);
    rig.level(MixStrip::Return(6), 1.0, 0.0);
    rig.run(64);
    rig.sends(0, &[(6, 1.0, false)]);
    let (left, _) = rig.run(RAMP + 256);
    assert!((left[RAMP] - 0.7).abs() < 1e-6);
    assert!(largest_step(&left) <= 0.1 / RAMP as f32 * 1.01);
    rig.check_rules();
}

#[test]
fn a_bus_goes_through_another_bus_in_the_same_block() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.2)));
    rig.instrument(1, Box::new(Dc(0.01, 0.01)));
    // Track 0 → bus 9 (+0.05) → bus 1 (×2) → bus 4 (fader 0.5) → the master. The bus with
    // the higher number comes first here: the order is the routing's, not the numbers'.
    rig.route(0, Some(9));
    rig.out(9, Some(1));
    rig.out(1, Some(4));
    rig.fx(MixStrip::Folder(9), true, 0.05);
    rig.fx(MixStrip::Folder(1), false, 2.0);
    rig.level(MixStrip::Folder(4), 0.5, 0.0);
    near(rig.settled(), (0.15 + 0.01, 0.25 + 0.01));
    // A track straight into the middle of the chain.
    rig.route(1, Some(1));
    near(rig.settled(), (0.15 + 0.01, 0.25 + 0.01));
    // Every bus of the chain shows on its meter, after its own fader.
    let meters = rig.parts.handle.meters().clone();
    for b in 0..FOLDER_BUSES {
        meters.take_folder_peak(b);
    }
    rig.run(256);
    let peak = |b: usize| meters.take_folder_peak(b)[0];
    assert!((peak(9) - 0.15).abs() < 1e-6);
    assert!((peak(1) - 0.32).abs() < 1e-6);
    assert!((peak(4) - 0.16).abs() < 1e-6);
    assert_eq!(peak(0), 0.0);
    rig.check_rules();
}

#[test]
fn a_chain_of_buses_has_no_delay() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Count { n: 0, step: 1e-5 }));
    rig.instrument(5, Box::new(Count { n: 0, step: 1e-5 }));
    rig.route(5, Some(7));
    rig.out(7, Some(3));
    rig.out(3, Some(12));
    // Blocks cut into many stretches (a loop of 100 frames).
    rig.send(EngineCommand::SetLoop {
        start: 0,
        end: 100,
        on: true,
    });
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(2048);
    let (left, _) = rig.run_in(4096, 1024);
    // Both count the same frames: through three buses or none, the sum is twice one.
    for w in left.windows(2) {
        let step = w[1] - w[0];
        let wrapped = w[1] < w[0];
        assert!(wrapped || (step - 2e-5).abs() < 1e-6, "{w:?}");
    }
    rig.check_rules();
}

#[test]
fn the_way_of_a_bus_changes_with_a_fade() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.route(0, Some(3));
    near(rig.settled(), (0.1, 0.1));
    // Into a bus whose fader is down: the sound goes over in 10 ms, with no jump.
    rig.level(MixStrip::Folder(1), 0.0, 0.0);
    rig.run(64);
    rig.out(3, Some(1));
    let (left, _) = rig.run(FADE + 256);
    let step = 0.1 / FADE as f32;
    assert!((largest_step(&left) - step).abs() < step * 0.01);
    assert!(left[FADE].abs() < 1e-6);
    // Back, turned around half way.
    rig.out(3, None);
    let (left, _) = rig.run(FADE / 2);
    assert!(largest_step(&left) <= step * 1.01);
    rig.out(3, Some(1));
    let (left, _) = rig.run(FADE);
    assert!(largest_step(&left) <= step * 1.01);
    near(rig.settled(), (0.0, 0.0));
    rig.check_rules();
}

#[test]
fn a_way_that_would_bring_the_sound_back_is_not_taken() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.instrument(1, Box::new(Dc(0.01, 0.01)));
    rig.route(0, Some(1));
    rig.route(1, Some(2));
    rig.out(1, Some(2));
    near(rig.settled(), (0.11, 0.11));
    // 2 → 1 would close the ring: bus 2 still goes to the master.
    rig.out(2, Some(1));
    rig.out(2, Some(2));
    for _ in 0..20 {
        near(rig.settled(), (0.11, 0.11));
    }
    // Once 1 is out of the way, 2 → 1 is taken.
    rig.out(1, None);
    rig.out(2, Some(1));
    rig.level(MixStrip::Folder(1), 0.5, 0.0);
    near(rig.settled(), (0.055, 0.055));
    rig.check_rules();
}

#[test]
fn a_bus_made_new_goes_to_the_master_again() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.level(MixStrip::Folder(1), 0.0, 0.0);
    rig.route(0, Some(3));
    rig.out(3, Some(1));
    near(rig.settled(), (0.0, 0.0));
    // The folder goes while its track still fades out of it: the bus keeps its way until
    // then, and is new afterwards.
    rig.route(0, None);
    rig.send(EngineCommand::ClearFolder { folder: 3 });
    let (left, _) = rig.run(FADE + 256);
    let step = 0.1 / FADE as f32;
    assert!(largest_step(&left) <= step * 1.01);
    near(rig.settled(), (0.1, 0.1));
    rig.route(0, Some(3));
    near(rig.settled(), (0.1, 0.1));
    rig.check_rules();
}
