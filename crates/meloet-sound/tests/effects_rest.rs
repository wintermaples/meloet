//! An effect that says it rests (`Effect::resting`) gives silence for silence and stays as it
//! is, so the engine may leave it out (docs/architecture.md 27-1): it comes to rest after its
//! tail, and an effect that was given more silence while resting sounds the same afterwards,
//! bit for bit, as one that was not.

mod support;

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::{EffectKind, compressor, eq4};
use support::*;

/// A name, the effect, what is set on it, and whether it hears a key.
type Case = (&'static str, EffectKind, Vec<(u32, f32)>, bool);

/// The effects that say when they rest.
fn cases() -> Vec<Case> {
    use EffectKind as K;
    vec![
        ("EQ", K::Eq4, vec![], false),
        (
            "EQ with gains, cuts and the extra bands",
            K::Eq4,
            vec![
                (eq4::LOW_GAIN, 9.0),
                (eq4::HIGH_MID_GAIN, -6.0),
                (eq4::LOW_CUT, 1.0),
                (eq4::HIGH_CUT, 1.0),
                (eq4::HIGH_SLOPE, 48.0),
                (eq4::EXTRA + eq4::ON, 1.0),
                (eq4::EXTRA + eq4::GAIN, 12.0),
            ],
            false,
        ),
        ("compressor", K::Compressor, vec![], false),
        (
            "compressor, hard and slow",
            K::Compressor,
            vec![
                (compressor::THRESHOLD, -60.0),
                (compressor::RATIO, 20.0),
                (compressor::MAKEUP, 12.0),
            ],
            false,
        ),
        ("compressor with a key", K::Compressor, vec![], true),
    ]
}

fn made(kind: EffectKind, params: &[(u32, f32)]) -> Box<dyn Effect> {
    let mut fx = prepared(kind);
    for &(param, value) in params {
        fx.set_param(param, value);
    }
    fx
}

/// Runs `left` and `right` through in blocks; with `key`, the effect hears it (as long).
fn feed(fx: &mut dyn Effect, left: &mut [f32], right: &mut [f32], key: Option<&[f32]>) {
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for (at, (l, r)) in left
        .chunks_mut(BLOCK)
        .zip(right.chunks_mut(BLOCK))
        .enumerate()
    {
        match key {
            Some(key) => {
                let key = &key[at * BLOCK..at * BLOCK + l.len()];
                fx.process_keyed(l, r, key, key, &ctx);
            }
            None => fx.process(l, r, &ctx),
        }
    }
}

/// Seconds of silence (in blocks) until the effect rests, at most `limit`.
fn rest(fx: &mut dyn Effect, limit: f32, keyed: bool) -> Option<f32> {
    let silence = vec![0.0; BLOCK];
    for block in 0..frames(limit) / BLOCK {
        if fx.resting() {
            return Some((block * BLOCK) as f32 / SR);
        }
        let (mut l, mut r) = (silence.clone(), silence.clone());
        feed(fx, &mut l, &mut r, keyed.then_some(&silence[..]));
    }
    None
}

#[test]
fn an_effect_rests_after_its_tail_and_more_silence_changes_nothing() {
    let loud = noise(0.9, frames(0.5), 7);
    let after = noise(0.5, frames(0.3), 8);
    for (name, kind, params, keyed) in cases() {
        let mut fx = [made(kind, &params), made(kind, &params)];
        assert!(!fx[0].resting(), "{name}: rests before it has run");
        for fx in &mut fx {
            let (mut l, mut r) = (loud.clone(), loud.clone());
            let key = keyed.then(|| noise(0.9, loud.len(), 9));
            feed(fx.as_mut(), &mut l, &mut r, key.as_deref());
            assert!(!fx.resting(), "{name}: rests while its tail is heard");
            let took = rest(fx.as_mut(), 10.0, keyed);
            assert!(took.is_some(), "{name}: never rests");
        }
        // One of the two is given more silence while it rests, as an engine that runs
        // everything would; the other is left out, as the engine does.
        let more = rest(fx[0].as_mut(), 1.0, keyed);
        assert_eq!(more, Some(0.0), "{name}");
        let zeros = vec![0.0; frames(2.0)];
        let (mut l, mut r) = (zeros.clone(), zeros.clone());
        feed(fx[0].as_mut(), &mut l, &mut r, keyed.then_some(&zeros[..]));
        assert_eq!(peak(&l).max(peak(&r)), 0.0, "{name}");
        assert!(fx[0].resting(), "{name}: silence woke it");

        let [a, b] = &mut fx;
        let ((mut al, mut ar), (mut bl, mut br)) = (
            (after.clone(), after.clone()),
            (after.clone(), after.clone()),
        );
        let key = keyed.then(|| noise(0.2, after.len(), 10));
        feed(a.as_mut(), &mut al, &mut ar, key.as_deref());
        feed(b.as_mut(), &mut bl, &mut br, key.as_deref());
        let same = |x: &[f32], y: &[f32]| x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits());
        assert!(
            same(&al, &bl) && same(&ar, &br),
            "{name}: sounds otherwise after resting"
        );
        assert!(peak(&al) > 0.0, "{name}");
    }
}

#[test]
fn an_effect_on_its_way_to_a_new_value_does_not_rest() {
    for (name, kind, params, keyed) in cases() {
        let mut fx = made(kind, &params);
        assert!(rest(fx.as_mut(), 1.0, keyed).is_some(), "{name}");
        let param = match kind {
            EffectKind::Eq4 => eq4::LOW_MID_GAIN,
            _ => compressor::MAKEUP,
        };
        fx.set_param(param, 3.0);
        assert!(!fx.resting(), "{name}");
        assert!(rest(fx.as_mut(), 1.0, keyed).is_some(), "{name}");
    }
}
