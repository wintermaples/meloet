//! Round 14 M5: the one insert slot whose sound goes to the watch ring, for the spectrum behind
//! the drawn EQ (`EngineCommand::SetWatchSlot`, docs/architecture.md 27-17). Only for listening.

mod common;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    Instrument, InstrumentEvent, MixStrip,
};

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

/// Multiplies by its factor.
struct Scale(f32);

impl Effect for Scale {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, value: f32) {
        self.0 = value;
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s *= self.0;
        }
    }
    fn reset(&mut self) {}
}

const TRACK: MixStrip = MixStrip::Track(0);

fn rig() -> EngineParts {
    let mut parts = Engine::new(EngineConfig::default());
    let dc: Box<dyn Instrument> = Box::new(Dc(0.1, 0.2));
    assert!(parts.handle.swap_instrument(0, dc).is_ok());
    run(&mut parts, 256);
    parts
}

fn send(parts: &mut EngineParts, command: EngineCommand) {
    assert!(parts.handle.send(command).is_ok(), "command ring full");
}

fn effect(parts: &mut EngineParts, strip: MixStrip, slot: usize, effect: Box<dyn Effect>) {
    assert!(parts.handle.set_effect(strip, slot, Some(effect)).is_ok());
}

fn watch(parts: &mut EngineParts, at: Option<(MixStrip, usize)>, serial: u32) {
    send(parts, EngineCommand::SetWatchSlot { at, serial });
}

fn run(parts: &mut EngineParts, frames: usize) {
    let mut out = [0.0f32; 512];
    let mut done = 0;
    while done < frames {
        let n = 256.min(frames - done);
        parts
            .engine
            .process(&mut out[..n * 2], BlockTiming::default());
        done += n;
    }
}

fn near(got: [f32; 2], want: [f32; 2]) {
    assert!(
        (got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6,
        "got {got:?}, wanted {want:?}"
    );
}

#[test]
fn the_watch_ring_has_what_comes_out_of_the_watched_slot_after_its_number() {
    let mut parts = rig();
    effect(&mut parts, TRACK, 1, Box::new(Scale(3.0)));
    effect(&mut parts, TRACK, 2, Box::new(Scale(0.5)));
    run(&mut parts, 2048);
    let mut reader = parts.handle.take_analysis().expect("once");
    let mut frames: Vec<[f32; 2]> = Vec::new();
    run(&mut parts, 512);
    assert_eq!(reader.read_watch(|p| frames.extend_from_slice(p)), 0);
    assert_eq!(reader.watch_serial(), 0);

    watch(&mut parts, Some((TRACK, 1)), 4);
    run(&mut parts, 1024);
    assert_eq!(reader.watch_serial(), 4);
    assert_eq!(reader.read_watch(|p| frames.extend_from_slice(p)), 1024);
    for f in &frames {
        near(*f, [0.3, 0.6]);
    }

    // The mark goes with its slot; the commands number it where it is now.
    send(
        &mut parts,
        EngineCommand::MoveEffect {
            strip: TRACK,
            from: 1,
            to: 3,
        },
    );
    run(&mut parts, 4096);
    reader.read_watch(|_| {});
    frames.clear();
    run(&mut parts, 256);
    reader.read_watch(|p| frames.extend_from_slice(p));
    near(*frames.last().expect("frames"), [0.15, 0.3]);

    // Another strip: only that slot writes, after its number.
    effect(&mut parts, MixStrip::Master, 2, Box::new(Scale(2.0)));
    watch(&mut parts, Some((MixStrip::Master, 2)), 5);
    run(&mut parts, 4096);
    reader.read_watch(|_| {});
    frames.clear();
    run(&mut parts, 256);
    assert_eq!(reader.watch_serial(), 5);
    assert_eq!(reader.read_watch(|p| frames.extend_from_slice(p)), 256);
    for f in &frames {
        near(*f, [0.3, 0.6]);
    }

    // None watched: nothing is written.
    watch(&mut parts, None, 0);
    run(&mut parts, 256);
    reader.read_watch(|_| {});
    run(&mut parts, 256);
    assert_eq!(reader.read_watch(|_| {}), 0);
    assert_eq!(reader.watch_serial(), 0);
    drop(reader);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn a_watched_slot_sounds_as_one_that_is_not() {
    let mut a = rig();
    let mut b = rig();
    for parts in [&mut a, &mut b] {
        effect(parts, TRACK, 0, Box::new(Scale(0.7)));
    }
    let _reader = a.handle.take_analysis().expect("once");
    watch(&mut a, Some((TRACK, 0)), 1);
    let (mut out_a, mut out_b) = ([0.0f32; 512], [0.0f32; 512]);
    for _ in 0..20 {
        a.engine.process(&mut out_a, BlockTiming::default());
        b.engine.process(&mut out_b, BlockTiming::default());
        assert_eq!(out_a, out_b);
    }
}

#[test]
fn watch_commands_never_touch_the_allocator() {
    let mut parts = rig();
    let mut reader = parts.handle.take_analysis().expect("once");
    let strips = [
        TRACK,
        MixStrip::Track(1),
        MixStrip::Track(5000),
        MixStrip::Return(0),
        MixStrip::Master,
        MixStrip::Folder(2),
    ];
    for strip in strips {
        effect(&mut parts, strip, 0, Box::new(Scale(0.9)));
    }
    let mut seed = 7u32;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut out = vec![0.0f32; 2048 * 2];
    for block in 0..1500usize {
        match next(3) {
            0 => {
                let at = (next(6) > 0).then(|| (strips[next(strips.len())], next(5)));
                watch(&mut parts, at, block as u32);
            }
            1 => send(
                &mut parts,
                EngineCommand::MoveEffect {
                    strip: strips[next(strips.len())],
                    from: next(4),
                    to: next(4),
                },
            ),
            _ => {}
        }
        let frames = [64, 256, 1024, 2048, 333, 1][block % 6];
        let out = &mut out[..frames * 2];
        parts.engine.process(out, BlockTiming::default());
        assert!(out.iter().all(|s| s.is_finite()));
        if block % 5 == 0 {
            reader.read_watch(|_| {});
        }
    }
    parts.handle.drop_retired();
    assert_eq!(common::audio_block_counts(), (0, 0));
}
