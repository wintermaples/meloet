//! The buses of folders (round 13 P1): tracks that go to a folder are summed into its bus,
//! which goes through its inserts, fader and pan to the master in the same block; their sends
//! stay where they were. The instruments and effects here are arithmetic, so that every
//! sample can be said in advance.

mod common;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts, FADE_S,
    FOLDER_BUSES, INSERT_SLOTS, Instrument, InstrumentEvent, MixStrip, RAMP_S, pan_gains,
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

/// Counts the frames it has given: frame n is `n × step`, so that a frame heard late or
/// early shows.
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

/// Multiplies by its parameter 0, or adds it.
struct Fx {
    add: bool,
    value: f32,
}

impl Effect for Fx {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, index: u32, value: f32) {
        if index == 0 {
            self.value = value;
        }
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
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

    fn route(&mut self, track: usize, folder: Option<usize>) {
        self.send(EngineCommand::SetTrackFolder { track, folder });
    }

    fn fx(&mut self, strip: MixStrip, slot: usize, add: bool, value: f32) {
        let effect: Box<dyn Effect> = Box::new(Fx { add, value });
        assert!(
            self.parts
                .handle
                .set_effect(strip, slot, Some(effect))
                .is_ok()
        );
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

/// The returns of a new engine are empty strips at unity: what is sent comes back as it is.
/// Silence them, so that only the folders and the master are heard.
fn without_returns(rig: &mut Rig) {
    rig.level(MixStrip::Return(0), 0.0, 0.0);
    rig.level(MixStrip::Return(1), 0.0, 0.0);
}

#[test]
fn a_folder_is_the_sum_of_its_tracks_through_its_inserts_fader_and_pan() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.1, 0.2)));
    rig.instrument(1, Box::new(Dc(0.05, 0.05)));
    rig.instrument(2, Box::new(Dc(0.3, 0.0)));
    rig.level(MixStrip::Track(1), 0.5, 0.0);
    let plain = rig.settled();
    near(plain, (0.1 + 0.025 + 0.3, 0.2 + 0.025));
    // 0 and 1 into folder bus 3: ×2 in its insert, then its fader at 0.5 and all left.
    rig.route(0, Some(3));
    rig.route(1, Some(3));
    rig.fx(MixStrip::Folder(3), 0, false, 2.0);
    rig.level(MixStrip::Folder(3), 0.5, -1.0);
    let [l, r] = pan_gains(-1.0);
    let bus = ((0.1 + 0.025) * 2.0 * 0.5 * l, (0.2 + 0.025) * 2.0 * 0.5 * r);
    near(rig.settled(), (bus.0 + 0.3, bus.1));
    // The bus's meter is after its fader and pan; the tracks' meters are their own.
    let meters = rig.parts.handle.meters().clone();
    meters.take_folder_peak(3);
    meters.take_track_peak(0);
    rig.run(256);
    let peak = meters.take_folder_peak(3);
    assert!((peak[0] - bus.0).abs() < 1e-5 && peak[1] == 0.0, "{peak:?}");
    assert_eq!(meters.take_track_peak(0), [0.1, 0.2]);
    assert_eq!(meters.take_folder_peak(4), [0.0, 0.0]);
    // Back to the master.
    rig.route(0, None);
    rig.route(1, None);
    near(rig.settled(), plain);
    rig.check_rules();
}

#[test]
fn a_folder_has_no_delay_and_the_bus_hears_the_whole_block() {
    // Blocks cut into many stretches (a loop of 100 frames makes the transport cut them) must
    // still put every frame of the tracks into the bus at its place.
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Count { n: 0, step: 1e-5 }));
    rig.instrument(5, Box::new(Count { n: 0, step: 1e-5 }));
    rig.route(5, Some(0));
    rig.send(EngineCommand::SetLoop {
        start: 0,
        end: 100,
        on: true,
    });
    rig.send(EngineCommand::Play { from: 0 });
    rig.run(2048);
    let (left, _) = rig.run_in(4096, 1024);
    // Both count the same frames: through the bus or not, the sum is twice one of them.
    for w in left.windows(2) {
        let step = w[1] - w[0];
        let wrapped = w[1] < w[0];
        assert!(wrapped || (step - 2e-5).abs() < 1e-6, "{w:?}");
    }
    rig.check_rules();
}

#[test]
fn sends_stay_where_they_were() {
    let mut rig = Rig::new();
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.send(EngineCommand::SetSends {
        track: 0,
        sends: meloet_engine::sends_ab(1.0, 0.0),
        pre: 0,
    });
    let before = rig.settled();
    // Return A is an empty strip at unity: the track is heard twice.
    near(before, (0.2, 0.2));
    rig.route(0, Some(1));
    rig.level(MixStrip::Folder(1), 0.0, 0.0);
    // The bus is silent; the send still goes from the track to return A.
    near(rig.settled(), (0.1, 0.1));
    rig.check_rules();
}

#[test]
fn changing_the_way_fades_and_never_jumps() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.5, 0.5)));
    rig.level(MixStrip::Folder(2), 0.0, 0.0);
    rig.settled();
    rig.route(0, Some(2));
    let (left, _) = rig.run(FADE + 256);
    let steepest = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(steepest <= 0.5 / FADE as f32 + 1e-6, "{steepest}");
    assert!(left.last().unwrap().abs() < 1e-6);
    rig.check_rules();
}

#[test]
fn a_folder_that_goes_keeps_its_bus_while_its_tracks_fade_out_of_it() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.5, 0.5)));
    rig.route(0, Some(2));
    rig.fx(MixStrip::Folder(2), 0, false, 0.0);
    near(rig.settled(), (0.0, 0.0));
    // As the core says it when a folder goes: the track to the master, the bus made new.
    rig.route(0, None);
    rig.send(EngineCommand::ClearFolder { folder: 2 });
    let (left, _) = rig.run(FADE + 256);
    let steepest = (left.windows(2))
        .map(|w| (w[1] - w[0]).abs())
        .fold(left[0].abs(), f32::max);
    assert!(steepest <= 0.5 / FADE as f32 + 1e-6, "{steepest}");
    near(rig.settled(), (0.5, 0.5));
    // Made new once nothing went to it: back in it, the track is heard as it is.
    rig.route(0, Some(2));
    near(rig.settled(), (0.5, 0.5));
    rig.check_rules();
}

#[test]
fn a_bus_waiting_to_be_made_new_is_so_before_it_is_used_again() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.5, 0.5)));
    rig.instrument(1, Box::new(Dc(0.25, 0.25)));
    rig.route(0, Some(3));
    rig.fx(MixStrip::Folder(3), 0, false, 0.0);
    rig.settled();
    // In one block: the folder goes, and another takes its bus with a fader of its own.
    rig.route(0, None);
    rig.send(EngineCommand::ClearFolder { folder: 3 });
    rig.level(MixStrip::Folder(3), 0.5, 0.0);
    rig.route(1, Some(3));
    near(rig.settled(), (0.5 + 0.125, 0.5 + 0.125));
    rig.check_rules();
}

#[test]
fn turning_back_halfway_never_jumps() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.5, 0.5)));
    rig.level(MixStrip::Folder(1), 0.0, 0.0);
    rig.settled();
    rig.route(0, Some(1));
    let (mut left, _) = rig.run(FADE / 2);
    rig.route(0, None);
    left.extend(rig.run(FADE + 256).0);
    let steepest = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(steepest <= 0.5 / FADE as f32 + 1e-6, "{steepest}");
    assert!((left.last().unwrap() - 0.5).abs() < 1e-6);
    rig.check_rules();
}

#[test]
fn a_bus_that_gives_what_is_not_a_number_is_left_out() {
    let mut rig = Rig::new();
    without_returns(&mut rig);
    rig.instrument(0, Box::new(Dc(0.1, 0.1)));
    rig.instrument(1, Box::new(Dc(0.2, 0.2)));
    rig.route(1, Some(0));
    rig.fx(MixStrip::Folder(0), 0, true, f32::NAN);
    near(rig.settled(), (0.1, 0.1));
    rig.check_rules();
}

/// Delays the sound by its frames, and says so.
struct Delay {
    line: Vec<[f32; 2]>,
    at: usize,
}

impl Effect for Delay {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let out = self.line[self.at];
            self.line[self.at] = [*l, *r];
            self.at = (self.at + 1) % self.line.len();
            (*l, *r) = (out[0], out[1]);
        }
    }
    fn reset(&mut self) {}
    fn latency(&self) -> u32 {
        self.line.len() as u32
    }
}

/// One sample of 0.25 at every key pressed.
struct Click {
    on: bool,
}

impl Instrument for Click {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, ev: InstrumentEvent) {
        if matches!(ev, InstrumentEvent::NoteOn { velocity, .. } if velocity > 0) {
            self.on = true;
        }
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        if std::mem::take(&mut self.on) {
            left[0] = 0.25;
            right[0] = 0.25;
        }
    }
    fn reset(&mut self) {}
}

#[test]
fn the_tracks_of_a_folder_read_ahead_by_the_delay_of_its_bus() {
    const DELAY: usize = 300;
    const Q: u64 = meloet_model::TICKS_PER_QUARTER;
    let mut rig = Rig::new();
    without_returns(&mut rig);
    assert!(
        rig.parts
            .handle
            .set_tempo_map(common::flat_map(12_000, 4, 4))
            .is_ok()
    );
    let note = InstrumentEvent::NoteOn {
        note: 60,
        velocity: 100,
    };
    for track in [0, 1] {
        rig.instrument(track, Box::new(Click { on: false }));
        let events = [Q, 2 * Q]
            .iter()
            .map(|&tick| meloet_engine::SequenceEvent { tick, event: note })
            .collect();
        let sequence = meloet_engine::Sequence::new(events);
        assert!(rig.parts.handle.swap_sequence(track, sequence).is_ok());
    }
    let delay: Box<dyn Effect> = Box::new(Delay {
        line: vec![[0.0; 2]; DELAY],
        at: 0,
    });
    assert!(
        rig.parts
            .handle
            .set_effect(MixStrip::Folder(0), 0, Some(delay))
            .is_ok()
    );
    rig.route(1, Some(0));
    rig.run(1024);
    rig.send(EngineCommand::Play { from: 0 });
    let (left, _) = rig.run(RATE * 2);
    let clicks: Vec<(usize, f32)> = (left.iter().enumerate())
        .filter(|(_, s)| **s > 0.0)
        .map(|(i, s)| (i, *s))
        .collect();
    // Both tracks' keys come out on the same frames: the one in the folder was early by the
    // bus's delay.
    assert_eq!(clicks.len(), 2, "{clicks:?}");
    assert!(
        clicks.iter().all(|(_, s)| (*s - 0.5).abs() < 1e-6),
        "{clicks:?}"
    );
    rig.check_rules();
}

#[test]
fn folders_moving_about_never_touch_the_allocator() {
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
    let mut seed = 4242u32;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut out = vec![0.0f32; 2048 * 2];
    for block in 0..3000usize {
        let track = next(17);
        let folder = next(FOLDER_BUSES + 2);
        match next(7) {
            0 | 1 => rig.route(track, (folder < FOLDER_BUSES + 1).then_some(folder)),
            2 => rig.fx(
                MixStrip::Folder(next(FOLDER_BUSES)),
                next(INSERT_SLOTS),
                next(2) == 0,
                0.5,
            ),
            3 => rig.level(
                MixStrip::Folder(folder),
                next(11) as f32 / 10.0,
                next(21) as f32 / 10.0 - 1.0,
            ),
            4 if block % 30 == 0 => rig.send(EngineCommand::ClearFolder { folder }),
            4 => rig.send(EngineCommand::ClearTrack { track }),
            5 => rig.instrument(track, Box::new(Dc(0.01, 0.02))),
            _ => rig.send(EngineCommand::SetBypass {
                strip: MixStrip::Folder(next(FOLDER_BUSES)),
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
