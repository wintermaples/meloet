//! A key (「何の音で下げるか」, round 13 P2): the compressor and the gate hear another sound
//! than the one they work on.

mod support;

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::{EffectKind, gate};
use support::*;

fn run_keyed(fx: &mut dyn Effect, left: &mut [f32], right: &mut [f32], key: &[f32]) {
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for ((l, r), k) in (left.chunks_mut(BLOCK))
        .zip(right.chunks_mut(BLOCK))
        .zip(key.chunks(BLOCK))
    {
        fx.process_keyed(l, r, k, k, &ctx);
    }
}

/// A bass of 80 Hz at −12 dB, and a "kick" of 60 Hz at −6 dB that sounds for 100 ms every
/// 500 ms.
fn bass_and_kick(seconds: f32) -> (Vec<f32>, Vec<f32>) {
    let n = frames(seconds);
    let bass = sine(80.0, gain(-12.0), n);
    let hit = sine(60.0, gain(-6.0), n);
    let kick = (hit.iter().enumerate())
        .map(|(i, v)| {
            if i % frames(0.5) < frames(0.1) {
                *v
            } else {
                0.0
            }
        })
        .collect();
    (bass, kick)
}

fn kick_duck() -> Box<dyn Effect> {
    let kind = EffectKind::Compressor;
    let mut fx = prepared(kind);
    let preset = meloet_model::presets::find(kind, "kickDuck").unwrap();
    for (param, value) in preset.values_of(kind).into_iter().enumerate() {
        fx.set_param(param as u32, value);
    }
    fx
}

#[test]
fn a_keyed_compressor_brings_its_sound_down_while_the_key_is_loud() {
    let (bass, kick) = bass_and_kick(2.0);
    let mut fx = kick_duck();
    let (mut l, mut r) = (bass.clone(), bass.clone());
    run_keyed(fx.as_mut(), &mut l, &mut r, &kick);
    // In the middle of a kick the bass is far down; just before the next it is back.
    let during = |x: &[f32]| peak(&x[frames(1.05)..frames(1.1)]);
    let before = |x: &[f32]| peak(&x[frames(1.4)..frames(1.5)]);
    let down = db(during(&l) / during(&bass));
    let back = db(before(&l) / before(&bass));
    assert!(down < -12.0, "{down} dB during the kick");
    assert!(back > -1.5, "{back} dB before the next");
    assert!(l == r);
}

#[test]
fn a_silent_key_leaves_the_sound_as_it_is_however_loud() {
    let (bass, _) = bass_and_kick(1.0);
    let silent = vec![0.0; bass.len()];
    for kind in [EffectKind::Compressor, EffectKind::Gate] {
        let mut fx = prepared(kind);
        fx.set_param(0, -40.0);
        if kind == EffectKind::Gate {
            fx.set_param(gate::RANGE, 0.0);
        }
        let (mut l, mut r) = (bass.clone(), bass.clone());
        run_keyed(fx.as_mut(), &mut l, &mut r, &silent);
        assert!(l == bass && r == bass, "{}", kind.name());
        assert_eq!(fx.reduction_db(), 0.0);
    }
}

#[test]
fn a_keyed_gate_opens_with_the_key_and_not_with_its_own_sound() {
    let n = frames(1.0);
    let pad = sine(440.0, gain(-10.0), n);
    let key: Vec<f32> = (sine(1000.0, gain(-10.0), n).iter().enumerate())
        .map(|(i, v)| if i < frames(0.5) { *v } else { 0.0 })
        .collect();
    let mut fx = prepared(EffectKind::Gate);
    fx.set_param(gate::THRESHOLD, -30.0);
    fx.set_param(gate::RANGE, -60.0);
    fx.set_param(gate::RELEASE, 50.0);
    let (mut l, mut r) = (pad.clone(), pad.clone());
    run_keyed(fx.as_mut(), &mut l, &mut r, &key);
    let open = db(peak(&l[frames(0.2)..frames(0.3)]) / gain(-10.0));
    assert!(open.abs() < 0.01, "{open} dB while the key sounds");
    // The key went quiet at 0.5 s: 30 ms held, then 60 dB down in 50 ms.
    assert!(peak(&l[frames(0.7)..]) < gain(-65.0));
}

#[test]
fn a_keyed_effect_gives_the_same_in_every_block_size() {
    let (bass, kick) = bass_and_kick(1.0);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for kind in [EffectKind::Compressor, EffectKind::Gate] {
        let render = |sizes: &[usize]| {
            let mut fx = meloet_sound::effects::create(kind);
            fx.prepare(SR, 2048);
            fx.set_param(0, -30.0);
            let (mut l, mut r) = (bass.clone(), bass.clone());
            let (mut at, mut turn) = (0, 0);
            while at < l.len() {
                let len = sizes[turn % sizes.len()].min(l.len() - at);
                let key = &kick[at..at + len];
                fx.process_keyed(&mut l[at..at + len], &mut r[at..at + len], key, key, &ctx);
                at += len;
                turn += 1;
            }
            l
        };
        let whole = render(&[2048]);
        assert!(whole != bass, "{}: at work", kind.name());
        for sizes in [&[32][..], &[1, 7, 64, 333, 1024, 2048]] {
            assert!(
                render(sizes) == whole,
                "{} in blocks of {sizes:?}",
                kind.name()
            );
        }
    }
}

#[test]
fn an_effect_with_no_use_for_a_key_works_on_its_own_sound() {
    let (bass, kick) = bass_and_kick(0.5);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for kind in [EffectKind::Reverb, EffectKind::Limiter, EffectKind::Eq4] {
        let mut keyed = prepared(kind);
        let mut plain = prepared(kind);
        let (mut a, mut b) = (bass.clone(), bass.clone());
        let (mut c, mut d) = (bass.clone(), bass.clone());
        for at in (0..bass.len()).step_by(BLOCK) {
            let to = (at + BLOCK).min(bass.len());
            let key = &kick[at..to];
            keyed.process_keyed(&mut a[at..to], &mut b[at..to], key, key, &ctx);
            plain.process(&mut c[at..to], &mut d[at..to], &ctx);
        }
        assert!(a == c && b == d, "{}", kind.name());
    }
}
