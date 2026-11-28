//! 「効果 ▾」 of a vocal track (round 13 V2): what is heard through 「モニター」 gets the reverb
//! and the shelf, the recording does not, and at 0 % and 0.0 dB the monitor is as it was.

mod support;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    InputEnds, InputFeed, InputRingReader, InputTap, Voice, input_ends,
};
use meloet_sound::effects::MonitorFx;
use meloet_sound::effects::monitor::{BRIGHTNESS, REVERB};
use support::*;

const RATE: u32 = 48_000;

fn monitor_fx(reverb: f32, brightness_db: f32) -> Box<MonitorFx> {
    let mut fx = Box::new(MonitorFx::new());
    fx.prepare(SR, BLOCK);
    fx.set_param(REVERB, reverb);
    fx.set_param(BRIGHTNESS, brightness_db);
    fx
}

/// The gain of a sine through `fx` once it has settled, in dB.
fn sine_gain_db(fx: &mut dyn Effect, freq: f32) -> f32 {
    let source = sine(freq, 0.25, frames(0.5));
    let (mut left, mut right) = (source.clone(), source.clone());
    run(fx, &mut left, &mut right);
    let from = frames(0.3);
    db(rms(&left[from..]) / rms(&source[from..]))
}

#[test]
fn brightness_raises_or_lowers_the_highs_and_leaves_the_lows() {
    for (db_set, high_want) in [(6.0, 6.0), (-6.0, -6.0), (3.0, 3.0)] {
        let mut fx = monitor_fx(0.0, db_set);
        let high = sine_gain_db(fx.as_mut(), 14_000.0);
        let mut fx = monitor_fx(0.0, db_set);
        let low = sine_gain_db(fx.as_mut(), 150.0);
        assert!((high - high_want).abs() < 0.6, "{db_set} dB: highs {high}");
        assert!(low.abs() < 0.2, "{db_set} dB: lows {low}");
    }
}

#[test]
fn the_reverb_is_laid_on_top_of_the_voice_without_delaying_it() {
    let burst = noise(0.3, frames(0.05), 7);
    let mut source = burst.clone();
    source.resize(frames(1.0), 0.0);
    let (mut left, mut right) = (source.clone(), source.clone());
    let mut fx = monitor_fx(60.0, 0.0);
    run(fx.as_mut(), &mut left, &mut right);
    // The voice itself is not moved: the first frames, before the reverb's pre-delay, are it.
    let pre = frames(0.02);
    assert_eq!(&left[..pre], &source[..pre]);
    // Then the room rings on after the voice has stopped.
    let after = &left[frames(0.1)..frames(0.4)];
    assert!(rms(after) > 0.01, "tail {}", rms(after));
    assert_ne!(
        left[frames(0.2)..frames(0.3)],
        right[frames(0.2)..frames(0.3)]
    );
}

#[test]
fn at_nothing_the_sound_goes_through_to_the_bit_also_after_being_on() {
    let source = noise(0.4, frames(0.4), 3);
    let (mut left, mut right) = (source.clone(), source.clone());
    let mut fx = monitor_fx(0.0, 0.0);
    run(fx.as_mut(), &mut left, &mut right);
    assert_eq!(left, source);
    assert_eq!(right, source);

    // On for a while, then back to 0 %: once the 20 ms have passed nothing is added.
    let mut fx = monitor_fx(40.0, 4.0);
    let (mut l, mut r) = (source.clone(), source.clone());
    run(fx.as_mut(), &mut l, &mut r);
    fx.set_param(REVERB, 0.0);
    fx.set_param(BRIGHTNESS, 0.0);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    let (mut l, mut r) = (source.clone(), source.clone());
    let glide = frames(0.02).div_ceil(BLOCK) * BLOCK;
    for (l, r) in l[..glide]
        .chunks_mut(BLOCK)
        .zip(r[..glide].chunks_mut(BLOCK))
    {
        fx.process(l, r, &ctx);
    }
    let (mut l, mut r) = (l[glide..].to_vec(), r[glide..].to_vec());
    run(fx.as_mut(), &mut l, &mut r);
    assert_eq!(l, source[glide..]);
    assert_eq!(r, source[glide..]);
}

#[test]
fn values_move_over_twenty_ms() {
    let source = sine(14_000.0, 0.25, frames(0.2));
    let (mut left, mut right) = (source.clone(), source.clone());
    let mut fx = monitor_fx(0.0, 0.0);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    fx.process(&mut left[..BLOCK], &mut right[..BLOCK], &ctx);
    fx.set_param(BRIGHTNESS, 6.0);
    run(fx.as_mut(), &mut left[BLOCK..], &mut right[BLOCK..]);
    let level = |at: usize| db(rms(&left[at..at + 96]) / rms(&source[at..at + 96]));
    // 5 ms in, a quarter of the way; 40 ms in, there.
    let early = level(BLOCK + frames(0.004));
    let late = level(BLOCK + frames(0.04));
    assert!(early > 0.3 && early < 3.5, "after 5 ms: {early} dB");
    assert!((late - 6.0).abs() < 0.6, "after 40 ms: {late} dB");
}

struct Rig {
    parts: EngineParts,
    tap: InputTap,
    record: InputRingReader,
    out: Vec<f32>,
    frames: u64,
}

impl Rig {
    fn new(fx: Option<Box<MonitorFx>>) -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        let InputEnds {
            tap,
            monitor,
            record,
            meters,
        } = input_ends(1, RATE);
        meters.set_recording(true);
        let feed = InputFeed::new(monitor, meters);
        assert!(parts.handle.set_input(Some(feed)).is_ok());
        let on = Voice {
            left: 0,
            right: 0,
            on: true,
        };
        let voice = EngineCommand::SetVoice {
            track: 1,
            voice: Some(on),
        };
        assert!(parts.handle.send(voice).is_ok());
        if let Some(fx) = fx {
            assert!(parts.handle.set_voice_effects(1, Some(fx)).is_ok());
        }
        Rig {
            parts,
            tap,
            record,
            out: vec![0.0; BLOCK * 2],
            frames: 0,
        }
    }

    /// One block in through the input, then one out of the engine: its left and right.
    fn block(&mut self, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        self.tap.block(input, 0, 0);
        let t_us = 1_000_000 + self.frames * 1_000_000 / u64::from(RATE);
        let timing = BlockTiming {
            callback_us: t_us,
            playback_us: t_us + 5_000,
        };
        self.parts.engine.process(&mut self.out, timing);
        self.frames += BLOCK as u64;
        let (frames, _) = self.out.as_chunks::<2>();
        (
            frames.iter().map(|f| f[0]).collect(),
            frames.iter().map(|f| f[1]).collect(),
        )
    }

    /// Everything the recording got so far.
    fn recorded(&mut self) -> Vec<f32> {
        let mut into = vec![0.0f32; 8_192];
        let mut all = Vec::new();
        while let Some(block) = self.record.pop(&mut into) {
            assert!(!block.dropped);
            all.extend_from_slice(&into[..block.frames as usize]);
        }
        all
    }
}

#[test]
fn the_monitored_voice_gets_the_reverb_and_the_recording_does_not() {
    let mut voice = noise(0.3, frames(0.1), 11);
    voice.resize(frames(1.0).div_ceil(BLOCK) * BLOCK, 0.0);
    let mut plain = Rig::new(None);
    let mut with = Rig::new(Some(monitor_fx(70.0, 3.0)));
    let (mut heard_plain, mut heard_with) = (Vec::new(), Vec::new());
    for block in voice.chunks(BLOCK) {
        heard_plain.extend(plain.block(block).0);
        heard_with.extend(with.block(block).0);
    }
    // The recording is the voice as it came in, with or without the effects.
    assert_eq!(plain.recorded(), voice);
    assert_eq!(with.recorded(), voice);
    // What is heard rings on after the voice stops only with the effects.
    let tail = frames(0.25)..frames(0.6);
    assert!(rms(&heard_plain[tail.clone()]) < 1e-6);
    assert!(
        rms(&heard_with[tail.clone()]) > 0.01,
        "{}",
        rms(&heard_with[tail])
    );
    // And while it sings, it is the voice, brighter, with the room on top: not the plain one.
    let singing = frames(0.06)..frames(0.09);
    assert!(rms(&heard_with[singing.clone()]) > rms(&heard_plain[singing]) * 1.05);
}

#[test]
fn at_nothing_the_monitor_is_the_one_of_before_to_the_bit() {
    let voice = noise(0.3, 40 * BLOCK, 5);
    let mut plain = Rig::new(None);
    let mut with = Rig::new(Some(monitor_fx(0.0, 0.0)));
    for (i, block) in voice.chunks(BLOCK).enumerate() {
        let (a, b) = (plain.block(block), with.block(block));
        let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(
            (bits(&a.0), bits(&a.1)),
            (bits(&b.0), bits(&b.1)),
            "block {i}"
        );
    }
}
