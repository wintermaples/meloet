//! The insert slot heard in and out in turn, at the same loudness
//! (`EngineCommand::SetListenSlot`, docs/architecture.md 27-9). The gain after
//! the master's inserts that brings the louder of two mixes down (`SetListenTrim`, 27-18).
//! Only for listening.

mod common;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts, FADE_S,
    Instrument, InstrumentEvent, LISTEN_DELAY_FRAMES, MixStrip, RAMP_S,
};

const RATE: usize = 48_000;
const RAMP: usize = (RAMP_S * RATE as f32) as usize;
const FADE: usize = (FADE_S * RATE as f32) as usize;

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

/// Counts its frames: frame n is n / 2^20, so that every frame is told apart.
struct Count(u32);

impl Instrument for Count {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.0 += 1;
            *l = self.0 as f32 / (1 << 20) as f32;
            *r = -*l;
        }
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

/// Gives what came in `frames` frames before, and says so.
struct Late {
    kept: Vec<[f32; 2]>,
    at: usize,
}

fn late(frames: usize) -> Box<dyn Effect> {
    Box::new(Late {
        kept: vec![[0.0; 2]; frames],
        at: 0,
    })
}

impl Effect for Late {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let [kept_l, kept_r] = self.kept[self.at];
            self.kept[self.at] = [*l, *r];
            (*l, *r) = (kept_l, kept_r);
            self.at = (self.at + 1) % self.kept.len();
        }
    }
    fn reset(&mut self) {}
    fn latency(&self) -> u32 {
        self.kept.len() as u32
    }
}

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

fn listen(parts: &mut EngineParts, at: Option<(MixStrip, usize)>, out: bool, gains: (f32, f32)) {
    listen_as(parts, at, out, gains, 1);
}

fn listen_as(
    parts: &mut EngineParts,
    at: Option<(MixStrip, usize)>,
    out: bool,
    (heard, passed): (f32, f32),
    serial: u32,
) {
    send(
        parts,
        EngineCommand::SetListenSlot {
            at,
            out,
            heard,
            passed,
            serial,
        },
    );
}

/// Renders in blocks of 256; left and right.
fn run(parts: &mut EngineParts, frames: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut out = [0.0f32; 512];
    while left.len() < frames {
        let n = 256.min(frames - left.len());
        let out = &mut out[..n * 2];
        parts.engine.process(out, BlockTiming::default());
        for frame in out.as_chunks::<2>().0 {
            left.push(frame[0]);
            right.push(frame[1]);
        }
    }
    (left, right)
}

fn settled(parts: &mut EngineParts) -> (f32, f32) {
    run(parts, RAMP.max(FADE) + 256);
    let (l, r) = run(parts, 1);
    (l[0], r[0])
}

fn near(got: (f32, f32), want: (f32, f32)) {
    assert!(
        (got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6,
        "got {got:?}, wanted {want:?}"
    );
}

fn largest_step(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

const TRACK: MixStrip = MixStrip::Track(0);

#[test]
fn the_compared_slot_is_heard_in_or_out_with_its_gains_moving_over_20_ms() {
    let mut parts = rig();
    effect(&mut parts, TRACK, 1, Box::new(Scale(2.0)));
    near(settled(&mut parts), (0.2, 0.4));

    // Compared, heard in at 0.5: the effect's 0.2 comes down to 0.1 in a straight line.
    listen(&mut parts, Some((TRACK, 1)), false, (0.5, 1.0));
    let (left, _) = run(&mut parts, RAMP + 256);
    let step = 0.1 / RAMP as f32;
    assert!((largest_step(&left) - step).abs() < step * 0.02);
    near((left[RAMP + 10], 0.0), (0.1, 0.0));

    // Heard out: the sound going in, at its own gain, over the fade of 「とばす」.
    listen(&mut parts, Some((TRACK, 1)), true, (0.5, 0.8));
    let (left, right) = run(&mut parts, RAMP + 256);
    assert!(largest_step(&left) < 0.03 / FADE as f32 * 1.5 + 0.02 / RAMP as f32);
    near((left[RAMP + 10], right[RAMP + 10]), (0.08, 0.16));

    // Not compared any more: as the slot's own marks say, the gains back at 1.0.
    listen(&mut parts, None, false, (1.0, 1.0));
    near(settled(&mut parts), (0.2, 0.4));
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn a_compared_slot_at_plain_gains_sounds_as_one_that_is_not_compared() {
    let mut a = rig();
    let mut b = rig();
    for parts in [&mut a, &mut b] {
        effect(parts, TRACK, 0, Box::new(Scale(0.7)));
        effect(parts, MixStrip::Master, 2, Box::new(Scale(1.5)));
        settled(parts);
    }
    listen(&mut b, Some((TRACK, 0)), false, (1.0, 1.0));
    assert_eq!(run(&mut a, 5000), run(&mut b, 5000));
    // Out and back, and the comparison over: every sample as the slot that was never compared.
    listen(&mut b, Some((TRACK, 0)), true, (1.0, 1.0));
    run(&mut b, 3000);
    listen(&mut b, Some((TRACK, 0)), false, (0.25, 4.0));
    run(&mut b, 3000);
    listen(&mut b, None, false, (1.0, 1.0));
    run(&mut b, 3000);
    run(&mut a, 9000);
    assert_eq!(run(&mut a, 5000), run(&mut b, 5000));
}

#[test]
fn heard_out_the_slot_keeps_its_delay_and_the_sound_around_it_stays_in_time() {
    let mut parts = Engine::new(EngineConfig::default());
    let count: Box<dyn Instrument> = Box::new(Count(0));
    assert!(parts.handle.swap_instrument(0, count).is_ok());
    let master = MixStrip::Master;
    effect(&mut parts, master, 0, late(300));
    run(&mut parts, 2048);
    assert_eq!(parts.engine.master_latency(), 300);

    listen(&mut parts, Some((master, 0)), false, (1.0, 1.0));
    run(&mut parts, 1024);
    listen(&mut parts, Some((master, 0)), true, (1.0, 1.0));
    let (left, right) = run(&mut parts, 4096);
    // The delay still counts, and what passes by is as late as what came through.
    assert_eq!(parts.engine.master_latency(), 300);
    let step = 1.0 / (1 << 20) as f32;
    assert!(
        largest_step(&left) <= step * 1.01,
        "{}",
        largest_step(&left)
    );
    assert!(largest_step(&right) <= step * 1.01);
    listen(&mut parts, Some((master, 0)), false, (1.0, 1.0));
    let (left, _) = run(&mut parts, 2048);
    assert!(largest_step(&left) <= step * 1.01);

    // 「とばす」 is another thing: the delay goes, as before.
    send(
        &mut parts,
        EngineCommand::SetBypass {
            strip: master,
            slot: 0,
            bypassed: true,
        },
    );
    run(&mut parts, 256);
    assert_eq!(parts.engine.master_latency(), 0);
    const { assert!(LISTEN_DELAY_FRAMES > 300) };
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// A slot passed by with 「とばす」 delays nothing. Compared from there and heard passed by,
/// its delay counts again: what goes past it goes over to the delayed sound in a blend, and
/// never steps back in time at once.
#[test]
fn a_compare_that_starts_passed_by_goes_over_to_the_delay_without_a_jump() {
    const DELAY: usize = 1_000;
    let mut parts = Engine::new(EngineConfig::default());
    let count: Box<dyn Instrument> = Box::new(Count(0));
    assert!(parts.handle.swap_instrument(0, count).is_ok());
    effect(&mut parts, TRACK, 0, late(DELAY));
    let bypass = |bypassed| EngineCommand::SetBypass {
        strip: TRACK,
        slot: 0,
        bypassed,
    };
    send(&mut parts, bypass(true));
    run(&mut parts, 10_240);

    // The compare box opens on it, as core asks: 「とばす」 off, heard passed by.
    send(&mut parts, bypass(false));
    listen(&mut parts, Some((TRACK, 0)), true, (1.0, 1.0));
    let (left, _) = run(&mut parts, 5_120);
    let step = 1.0 / (1 << 20) as f32;
    let most = step * (1.0 + DELAY as f32 / FADE as f32);
    assert!(
        largest_step(&left) <= most * 1.01,
        "{} against {most}",
        largest_step(&left)
    );
    // Once over, what goes past is as late as what comes through the effect.
    for (k, got) in left.iter().enumerate().skip(DELAY + FADE + 1) {
        let want = left[0] + (k - DELAY) as f32 * step;
        assert!((got - want).abs() < 1e-9, "frame {k}: {got} and {want}");
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn the_compare_ring_has_what_goes_in_and_comes_out_after_its_number() {
    let mut parts = rig();
    effect(&mut parts, TRACK, 2, Box::new(Scale(3.0)));
    settled(&mut parts);
    let mut reader = parts.handle.take_analysis().expect("once");
    let mut frames: Vec<[f32; 4]> = Vec::new();
    run(&mut parts, 512);
    assert_eq!(reader.read_compare(|p| frames.extend_from_slice(p)), 0);
    assert_eq!(reader.compare_serial(), 0);

    listen_as(&mut parts, Some((TRACK, 2)), true, (1.0, 0.5), 7);
    let (left, _) = run(&mut parts, 1024);
    assert_eq!(reader.compare_serial(), 7);
    assert_eq!(reader.read_compare(|p| frames.extend_from_slice(p)), 1024);
    // Whichever is heard, the same: what goes in, and what the effect gives, before the gains.
    for f in &frames {
        near((f[0], f[1]), (0.1, 0.2));
        near((f[2], f[3]), (0.3, 0.6));
    }
    near((left[1023], 0.0), (0.05, 0.0));

    // Another slot: the number comes first, and only that slot writes.
    effect(&mut parts, MixStrip::Master, 0, Box::new(Scale(0.5)));
    listen_as(
        &mut parts,
        Some((MixStrip::Master, 0)),
        false,
        (1.0, 1.0),
        8,
    );
    reader.read_compare(|_| {});
    frames.clear();
    run(&mut parts, RAMP + 256);
    assert_eq!(reader.compare_serial(), 8);
    reader.read_compare(|p| frames.extend_from_slice(p));
    let last = frames.last().copied().expect("frames");
    near((last[0], last[1]), (0.3, 0.6));
    near((last[2], last[3]), (0.15, 0.3));

    // None compared: nothing is written.
    listen_as(&mut parts, None, false, (1.0, 1.0), 9);
    run(&mut parts, 256);
    reader.read_compare(|_| {});
    run(&mut parts, 256);
    assert_eq!(reader.read_compare(|_| {}), 0);
    drop(reader);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn one_slot_is_compared_at_a_time_and_its_marks_move_with_it() {
    let mut parts = rig();
    effect(&mut parts, TRACK, 0, Box::new(Scale(2.0)));
    effect(&mut parts, TRACK, 3, Box::new(Scale(0.5)));
    near(settled(&mut parts), (0.1, 0.2));
    listen(&mut parts, Some((TRACK, 0)), true, (1.0, 1.0));
    near(settled(&mut parts), (0.05, 0.1));
    // Another slot of the same strip: the first is heard again.
    listen(&mut parts, Some((TRACK, 3)), true, (1.0, 1.0));
    near(settled(&mut parts), (0.2, 0.4));
    // The compared slot goes to the head of the strip with its marks; the commands number it
    // where it is now.
    send(
        &mut parts,
        EngineCommand::MoveEffect {
            strip: TRACK,
            from: 3,
            to: 0,
        },
    );
    near(settled(&mut parts), (0.2, 0.4));
    listen(&mut parts, Some((TRACK, 0)), false, (0.5, 1.0));
    near(settled(&mut parts), (0.05, 0.1));
    // On another strip, the one before is not compared any more.
    listen(&mut parts, Some((MixStrip::Master, 1)), false, (0.5, 1.0));
    near(settled(&mut parts), (0.05, 0.1));
    listen(&mut parts, None, false, (1.0, 1.0));
    near(settled(&mut parts), (0.1, 0.2));
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn a_compared_slot_that_loses_its_effect_takes_its_gains_back_smoothly() {
    let mut parts = rig();
    effect(&mut parts, TRACK, 1, Box::new(Scale(1.0)));
    listen(&mut parts, Some((TRACK, 1)), false, (0.5, 1.0));
    near(settled(&mut parts), (0.05, 0.1));
    assert!(parts.handle.set_effect(TRACK, 1, None).is_ok());
    listen(&mut parts, None, false, (1.0, 1.0));
    let (left, _) = run(&mut parts, RAMP + 512);
    assert!(
        largest_step(&left) < 0.05 / RAMP as f32 * 1.5,
        "{}",
        largest_step(&left)
    );
    near((left[RAMP + 300], 0.0), (0.1, 0.0));
    parts.handle.drop_retired();
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn listen_commands_on_every_strip_never_touch_the_allocator() {
    let mut parts = rig();
    let mut reader = parts.handle.take_analysis().expect("once");
    let strips = [
        TRACK,
        MixStrip::Track(1),
        MixStrip::Track(5000),
        MixStrip::Return(0),
        MixStrip::Return(9),
        MixStrip::Master,
        MixStrip::Folder(2),
    ];
    for strip in strips {
        effect(&mut parts, strip, 0, Box::new(Scale(0.9)));
        effect(&mut parts, strip, 2, late(64));
    }
    let mut seed = 99u32;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut out = vec![0.0f32; 2048 * 2];
    for block in 0..2000usize {
        let at = (next(8) > 0).then(|| (strips[next(strips.len())], next(5)));
        let gains = (next(20) as f32 / 10.0, next(20) as f32 / 10.0);
        match next(5) {
            0 => listen_as(&mut parts, at, next(2) == 0, gains, block as u32),
            3 => trim(&mut parts, next(30) as f32 / 10.0),
            1 => send(
                &mut parts,
                EngineCommand::MoveEffect {
                    strip: strips[next(strips.len())],
                    from: next(4),
                    to: next(4),
                },
            ),
            2 => send(
                &mut parts,
                EngineCommand::SetBypass {
                    strip: strips[next(strips.len())],
                    slot: next(4),
                    bypassed: next(2) == 0,
                },
            ),
            _ => {}
        }
        let frames = [64, 256, 1024, 2048, 333, 1][block % 6];
        let out = &mut out[..frames * 2];
        parts.engine.process(out, BlockTiming::default());
        assert!(out.iter().all(|s| s.is_finite()));
        if block % 7 == 0 {
            reader.read_compare(|_| {});
        }
    }
    parts.handle.drop_retired();
    assert_eq!(common::audio_block_counts(), (0, 0));
}

fn trim(parts: &mut EngineParts, gain: f32) {
    send(parts, EngineCommand::SetListenTrim { gain });
}

/// Lets what goes in through up to its ceiling.
struct Ceiling(f32);

impl Effect for Ceiling {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s = s.clamp(-self.0, self.0);
        }
    }
    fn reset(&mut self) {}
}

/// A sine of 440 Hz at `peak`.
struct Sine {
    peak: f32,
    n: u64,
}

impl Instrument for Sine {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let phase = (self.n % RATE as u64) as f32 / RATE as f32;
            *l = self.peak * (phase * 440.0 * std::f32::consts::TAU).sin();
            *r = *l;
            self.n += 1;
        }
    }
    fn reset(&mut self) {}
}

fn db_of(samples: &[f32]) -> f64 {
    let power: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
    10.0 * (power / samples.len() as f64).log10()
}

#[test]
fn the_master_trim_comes_after_the_master_s_inserts_and_moves_over_20_ms() {
    let mut parts = rig();
    // The ceiling holds the right side down: a gain before it would leave that side as it is.
    effect(&mut parts, MixStrip::Master, 0, Box::new(Ceiling(0.15)));
    let plain = settled(&mut parts);
    near(plain, (0.1, 0.15));

    trim(&mut parts, 0.5);
    let (left, _) = run(&mut parts, RAMP + 256);
    let step = 0.05 / RAMP as f32;
    assert!(
        (largest_step(&left) - step).abs() < step * 0.05,
        "{}",
        largest_step(&left)
    );
    near(settled(&mut parts), (0.05, 0.075));

    // Back at 1.0: as it was, to the bit.
    trim(&mut parts, 1.0);
    assert_eq!(settled(&mut parts), plain);
    trim(&mut parts, f32::NAN);
    assert_eq!(settled(&mut parts), plain);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn two_mixes_apart_by_a_known_gain_sound_as_loud_with_the_trim() {
    let mix = |fader_db: f32, trim_db: Option<f32>| {
        let mut parts = Engine::new(EngineConfig::default());
        let sine: Box<dyn Instrument> = Box::new(Sine { peak: 0.2, n: 0 });
        assert!(parts.handle.swap_instrument(0, sine).is_ok());
        let gain = 10f32.powf(fader_db / 20.0);
        send(
            &mut parts,
            EngineCommand::SetStrip {
                strip: TRACK,
                gain,
                pan: 0.0,
            },
        );
        if let Some(db) = trim_db {
            trim(&mut parts, 10f32.powf(db / 20.0));
        }
        settled(&mut parts);
        let (left, right) = run(&mut parts, RATE);
        assert_eq!(common::audio_block_counts(), (0, 0));
        db_of(&left) + db_of(&right)
    };
    let now = mix(0.0, None);
    // 「この時」 4.3 dB louder: it alone comes down by the difference.
    let then = mix(4.3, None);
    assert!((then - now - 2.0 * 4.3).abs() < 0.01, "{then} {now}");
    let matched = mix(4.3, Some(-4.3));
    assert!((matched - now).abs() / 2.0 < 0.1, "{matched} {now}");
    assert!((matched - now).abs() / 2.0 < 0.001, "{matched} {now}");
}

#[test]
fn an_engine_told_the_trim_at_1_sounds_as_one_never_told() {
    let mut a = rig();
    let mut b = rig();
    for parts in [&mut a, &mut b] {
        effect(parts, MixStrip::Master, 1, Box::new(Scale(1.5)));
        settled(parts);
    }
    trim(&mut b, 1.0);
    assert_eq!(run(&mut a, 5000), run(&mut b, 5000));
    trim(&mut b, 0.3);
    run(&mut b, 3000);
    trim(&mut b, 1.0);
    run(&mut b, 3000);
    run(&mut a, 6000);
    assert_eq!(run(&mut a, 5000), run(&mut b, 5000));
}
