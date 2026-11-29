//! The chains of 「声の音 ▾」 (round 13, V3) as sound: at 「強さ」 0 % they leave the voice as
//! it is, sample for sample; at 60 % and 100 % they change it, and stay finite.

mod support;

use meloet_engine::Effect;
use meloet_model::voice::{STRENGTH_DEFAULT, STRENGTH_MAX, VoicePreset};
use meloet_sound::effects::create;
use support::*;

/// As core builds an insert: made, given its values, then prepared.
fn chain_at(preset: VoicePreset, strength: u8) -> Vec<Box<dyn Effect>> {
    (preset.chain().iter())
        .map(|link| {
            let mut fx = create(link.kind);
            for (param, value) in (0u32..).zip(link.values_at(strength)) {
                fx.set_param(param, value);
            }
            fx.prepare(SR, BLOCK);
            fx
        })
        .collect()
}

/// Something like a voice in a home recording: a tone with words that come and go over a
/// little room noise.
fn voice() -> (Vec<f32>, Vec<f32>) {
    let n = frames(2.0);
    let tone = sine(220.0, 0.25, n);
    let hiss = noise(0.004, n, 7);
    let air = noise(0.08, n, 11);
    let left: Vec<f32> = (0..n)
        .map(|i| {
            let word = (i / frames(0.25)).is_multiple_of(2);
            hiss[i] + if word { tone[i] + air[i] } else { 0.0 }
        })
        .collect();
    let right = left.clone();
    (left, right)
}

fn through(
    chain: &mut [Box<dyn Effect>],
    (mut l, mut r): (Vec<f32>, Vec<f32>),
) -> (Vec<f32>, Vec<f32>) {
    for fx in chain {
        run(fx.as_mut(), &mut l, &mut r);
    }
    (l, r)
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0_f32, |m, (x, y)| m.max((x - y).abs()))
}

#[test]
fn zero_percent_leaves_the_voice_as_it_is() {
    for preset in VoicePreset::ALL {
        let input = voice();
        let (l, r) = through(&mut chain_at(preset, 0), input.clone());
        let diff = worst(&l, &input.0).max(worst(&r, &input.1));
        assert!(diff < 1.0e-5, "{preset:?}: {diff:e}");
    }
}

#[test]
fn sixty_and_a_hundred_percent_change_it() {
    for preset in VoicePreset::ALL {
        let input = voice();
        let written = through(&mut chain_at(preset, STRENGTH_DEFAULT), input.clone());
        let top = through(&mut chain_at(preset, STRENGTH_MAX), input.clone());
        for (out, at) in [(&written, STRENGTH_DEFAULT), (&top, STRENGTH_MAX)] {
            assert!(
                out.0.iter().chain(&out.1).all(|v| v.is_finite()),
                "{preset:?} at {at}"
            );
            let diff = worst(&out.0, &input.0);
            assert!(diff > 1.0e-2, "{preset:?} at {at}: {diff:e}");
            assert!(peak(&out.0) < 2.0, "{preset:?} at {at}: {}", peak(&out.0));
        }
        assert!(worst(&written.0, &top.0) > 1.0e-3, "{preset:?}");
    }
}
