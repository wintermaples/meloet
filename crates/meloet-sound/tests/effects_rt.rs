//! The audio thread's rule: processing and parameter changes never allocate or free.
//! One test only, so nothing else runs in this binary while the counts are taken.

#[path = "../../meloet-engine/tests/common/mod.rs"]
mod common;
mod support;

use meloet_engine::EffectContext;
use meloet_model::effects::{EffectKind, dynamic_eq, eq4};
use support::*;

#[test]
fn processing_and_parameter_changes_do_not_allocate() {
    let mut effects: Vec<_> = EffectKind::ALL.into_iter().map(prepared).collect();
    // A dynamic EQ whose three bands are up (round 14 M3, 「上げ下げ」 above 0).
    let mut raising = prepared(EffectKind::DynamicEq);
    for band in 0..3 {
        raising.set_param(dynamic_eq::of(band, dynamic_eq::THRESHOLD), -60.0);
        raising.set_param(dynamic_eq::of(band, dynamic_eq::GAIN), 6.0);
    }
    // Round 14 M5: an EQ with all eight bands and both cuts.
    let mut full_eq = prepared(EffectKind::Eq4);
    for e in 0..eq4::EXTRA_COUNT {
        full_eq.set_param(eq4::extra(e, eq4::ON), 1.0);
        full_eq.set_param(eq4::extra(e, eq4::GAIN), 6.0);
    }
    full_eq.set_param(eq4::LOW_CUT, 1.0);
    full_eq.set_param(eq4::HIGH_CUT, 1.0);
    let mut left = noise(0.5, BLOCK, 1);
    let mut right = noise(0.5, BLOCK, 2);
    let source = left.clone();
    assert_eq!(common::audio_block_counts(), (0, 0));

    let mut blocks = 0_u64;
    {
        let _block = meloet_engine::rt::enter();
        for (kind, fx) in EffectKind::ALL.into_iter().zip(&mut effects) {
            let params = kind.params();
            for round in 0..400_usize {
                let spec = &params[round % params.len()];
                let value = match round % 5 {
                    0 => spec.min,
                    1 => spec.max,
                    2 => spec.default,
                    3 => spec.min + (spec.max - spec.min) * 0.37,
                    _ => f32::NAN,
                };
                fx.set_param((round % params.len()) as u32, value);
                fx.set_param(99, 1.0);

                left.copy_from_slice(&source);
                right.copy_from_slice(&source);
                match round {
                    150 => left[3] = f32::NAN,
                    250 => right[9] = f32::INFINITY,
                    300 => fx.reset(),
                    _ => {}
                }
                let frames = [BLOCK, 1, 64, 200][round % 4];
                let ctx = EffectContext {
                    tempo_bpm: [120.0, 30.0, 300.0][round / 50 % 3],
                };
                if round % 3 == 0 {
                    let key = &source[..frames];
                    fx.process_keyed(&mut left[..frames], &mut right[..frames], key, key, &ctx);
                } else {
                    fx.process(&mut left[..frames], &mut right[..frames], &ctx);
                }
                let held = fx.reduction_db();
                assert!(held.is_finite() && held >= 0.0, "{kind:?}: {held}");
                assert_eq!(fx.is_limiter(), kind == EffectKind::Limiter);
                blocks += 1;
            }
        }
        let ctx = EffectContext { tempo_bpm: 120.0 };
        for round in 0..100_usize {
            left.copy_from_slice(&source);
            right.copy_from_slice(&source);
            raising.set_param(
                dynamic_eq::of(1, dynamic_eq::GAIN),
                [6.0, 3.0][round / 25 % 2],
            );
            if round % 2 == 0 {
                raising.process_keyed(&mut left, &mut right, &source, &source, &ctx);
            } else {
                raising.process(&mut left, &mut right, &ctx);
            }
            assert!(left.iter().any(|v| v.abs() > 0.5), "raised");
        }
        for round in 0..100_usize {
            left.copy_from_slice(&source);
            right.copy_from_slice(&source);
            full_eq.set_param(eq4::LOW_SLOPE, (round % 4) as f32);
            full_eq.set_param(eq4::HIGH_FREQ, [3000.0, 9000.0][round / 10 % 2]);
            full_eq.set_param(
                eq4::extra((round % 4) as u32, eq4::ON),
                (round / 7 % 2) as f32,
            );
            full_eq.set_param(eq4::HIGH_CUT, (round / 13 % 2) as f32);
            full_eq.process(&mut left, &mut right, &ctx);
            assert!(left.iter().all(|v| v.is_finite()));
        }
    }
    assert_eq!(blocks, 400 * EffectKind::ALL.len() as u64);
    assert_eq!(common::audio_block_counts(), (0, 0));
}
