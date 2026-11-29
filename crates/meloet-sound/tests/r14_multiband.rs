//! Round 14 M3: what the multiband compressor and the dynamic EQ do to known signals, with and
//! without a key. The speed (ignored):
//! `cargo test --release -p meloet-sound --test r14_multiband -- --ignored --nocapture`

mod support;

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::{EffectKind, dynamic_eq as d, multiband as m};
use meloet_sound::effects::static_gain_db;
use support::*;

const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];

fn sine_at(rate: f32, freq: f32, amp: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| {
            let phase = std::f64::consts::TAU * f64::from(freq) * i as f64 / f64::from(rate);
            (f64::from(amp) * phase.sin()) as f32
        })
        .collect()
}

fn mixed(parts: &[&[f32]]) -> Vec<f32> {
    (0..parts[0].len())
        .map(|i| parts.iter().map(|p| p[i]).sum())
        .collect()
}

/// How loud the `freq` part of `x` is (the height of that sine). `x` must hold whole cycles.
fn tone_level(x: &[f32], rate: f32, freq: f32) -> f32 {
    let (mut s, mut c) = (0.0_f64, 0.0_f64);
    for (i, v) in x.iter().enumerate() {
        let phase = std::f64::consts::TAU * f64::from(freq) * i as f64 / f64::from(rate);
        s += f64::from(*v) * phase.sin();
        c += f64::from(*v) * phase.cos();
    }
    (2.0 * (s * s + c * c).sqrt() / x.len() as f64) as f32
}

/// A new effect at `rate`, set up by `setup`, run over `input` on both sides, with `key` on
/// both sides of the key if there is one. Gives the left side.
fn render(
    kind: EffectKind,
    rate: f32,
    setup: &dyn Fn(&mut dyn Effect),
    input: &[f32],
    key: Option<&[f32]>,
) -> Vec<f32> {
    let mut fx = meloet_sound::effects::create(kind);
    fx.prepare(rate, 1024);
    setup(fx.as_mut());
    let ctx = EffectContext { tempo_bpm: TEMPO };
    let mut l = input.to_vec();
    let mut r = input.to_vec();
    for (n, (l, r)) in l.chunks_mut(1024).zip(r.chunks_mut(1024)).enumerate() {
        match key {
            Some(key) => {
                let k = &key[n * 1024..n * 1024 + l.len()];
                fx.process_keyed(l, r, k, k, &ctx);
            }
            None => fx.process(l, r, &ctx),
        }
    }
    l
}

/// The gain in dB of the `freq` part over the last second of `output`.
fn tone_gain_db(rate: f32, input: &[f32], output: &[f32], freq: f32) -> f32 {
    let from = input.len() - rate as usize;
    db(tone_level(&output[from..], rate, freq) / tone_level(&input[from..], rate, freq))
}

// ---------------------------------------------------------------------------------------------
// The multiband compressor.

/// Every band the same: nothing held down (ratio 1), nothing lifted.
fn untouched(fx: &mut dyn Effect) {
    for band in 0..3 {
        fx.set_param(m::of(band, m::RATIO), 1.0);
    }
}

fn band_with(band: u32, threshold: f32, ratio: f32, makeup: f32) -> impl Fn(&mut dyn Effect) {
    move |fx| {
        fx.set_param(m::of(band, m::THRESHOLD), threshold);
        fx.set_param(m::of(band, m::RATIO), ratio);
        fx.set_param(m::of(band, m::MAKEUP), makeup);
        // Fast attack and slow release: the detector sits on the sine's peaks.
        fx.set_param(m::ATTACK, 0.1);
        fx.set_param(m::RELEASE, 1000.0);
    }
}

/// How far the sum of the bands may be from the input's level at any frequency, in dB.
const FLAT_DB: f32 = 0.01;

#[test]
fn multiband_untouched_sums_flat_at_every_frequency() {
    let tones = [
        20.0, 50.0, 100.0, 160.0, 200.0, 250.0, 400.0, 1000.0, 2400.0, 3000.0, 3700.0, 8000.0,
        16000.0, 20000.0,
    ];
    let mut worst = 0.0_f32;
    for rate in RATES {
        for freq in tones {
            let input = sine_at(rate, freq, 0.5, 2 * rate as usize);
            let out = render(EffectKind::Multiband, rate, &untouched, &input, None);
            let got = tone_gain_db(rate, &input, &out, freq);
            assert!(got.abs() < FLAT_DB, "{freq} Hz at {rate}: {got} dB");
            worst = worst.max(got.abs());
        }
    }
    println!(
        "the worst of {} tones at 5 rates: {worst:.5} dB",
        tones.len()
    );
    // A full sound keeps its level too.
    let input = noise(0.5, frames(2.0), 41);
    let out = render(EffectKind::Multiband, SR, &untouched, &input, None);
    let got = db(rms(&out[frames(1.0)..]) / rms(&input[frames(1.0)..]));
    assert!(got.abs() < FLAT_DB, "noise: {got} dB");
}

#[test]
fn multiband_sums_flat_wherever_the_crossovers_sit() {
    for (low, high) in [
        (40.0, 16000.0),
        (1000.0, 1000.0),
        (40.0, 1000.0),
        (1000.0, 16000.0),
    ] {
        let setup = |fx: &mut dyn Effect| {
            untouched(fx);
            fx.set_param(m::LOW_SPLIT, low);
            fx.set_param(m::HIGH_SPLIT, high);
        };
        for freq in [30.0, 40.0, 300.0, 1000.0, 5000.0, 16000.0] {
            let input = sine(freq, 0.5, frames(2.0));
            let out = render(EffectKind::Multiband, SR, &setup, &input, None);
            let got = tone_gain_db(SR, &input, &out, freq);
            assert!(got.abs() < FLAT_DB, "{low} and {high}, {freq} Hz: {got} dB");
        }
    }
}

#[test]
fn multiband_with_the_defaults_leaves_quiet_sound_flat() {
    // 12 dB under the threshold of every band, the knee included.
    let input = noise(gain(-30.0), frames(2.0), 42);
    let out = render(EffectKind::Multiband, SR, &|_| {}, &input, None);
    let got = db(rms(&out[frames(1.0)..]) / rms(&input[frames(1.0)..]));
    assert!(got.abs() < FLAT_DB, "{got} dB");
    // The same samples as with nothing held down at all.
    assert!(out == render(EffectKind::Multiband, SR, &untouched, &input, None));
}

#[test]
fn multiband_holds_each_band_down_by_the_compressors_formula() {
    // One tone deep inside each band, the crossovers far from it: 24 dB/oct lets a little of
    // a tone near a crossover through the band next to it, which is not held down.
    let tones = [
        (50.0, 1000.0, 16000.0),
        (800.0, 40.0, 16000.0),
        (12000.0, 40.0, 1000.0),
    ];
    for (band, (freq, low_split, high_split)) in tones.into_iter().enumerate() {
        for (threshold, ratio, makeup) in [(-20.0, 4.0, 0.0), (-30.0, 20.0, 6.0), (-18.0, 2.0, 3.0)]
        {
            for level in [-50.0, -20.0, -10.0, 0.0] {
                let input = sine(freq, gain(level), frames(2.0));
                let setup = |fx: &mut dyn Effect| {
                    untouched(fx);
                    fx.set_param(m::LOW_SPLIT, low_split);
                    fx.set_param(m::HIGH_SPLIT, high_split);
                    band_with(band as u32, threshold, ratio, makeup)(fx);
                };
                let out = render(EffectKind::Multiband, SR, &setup, &input, None);
                let got = tone_gain_db(SR, &input, &out, freq);
                let want = static_gain_db(level, threshold, ratio) + makeup;
                assert!(
                    (got - want).abs() < 0.5,
                    "band {band} threshold {threshold} ratio {ratio} level {level}: {got} dB, want {want}"
                );
            }
        }
    }
}

#[test]
fn multiband_holds_down_the_loud_band_and_leaves_the_others() {
    let n = frames(2.0);
    let (low, mid, high) = (
        sine(50.0, gain(-6.0), n),
        sine(800.0, gain(-30.0), n),
        sine(12000.0, gain(-30.0), n),
    );
    let input = mixed(&[&low, &mid, &high]);
    let setup = |fx: &mut dyn Effect| {
        for band in 0..3 {
            band_with(band, -24.0, 4.0, 0.0)(fx);
        }
    };
    let mut fx = prepared(EffectKind::Multiband);
    setup(fx.as_mut());
    let (mut l, mut r) = (input.clone(), input.clone());
    run(fx.as_mut(), &mut l, &mut r);
    let want = static_gain_db(-6.0, -24.0, 4.0);
    let got = tone_gain_db(SR, &input, &l, 50.0);
    assert!((got - want).abs() < 0.5, "low: {got} dB, want {want}");
    for freq in [800.0, 12000.0] {
        let got = tone_gain_db(SR, &input, &l, freq);
        assert!(got.abs() < 0.1, "{freq} Hz: {got} dB");
    }
    assert!(l == r);
    // What the strip is told: the band held down the most.
    assert!(
        (fx.reduction_db() + want).abs() < 0.5,
        "{}",
        fx.reduction_db()
    );
}

#[test]
fn multiband_links_the_sides() {
    let mut fx = prepared(EffectKind::Multiband);
    band_with(1, -30.0, 4.0, 0.0)(fx.as_mut());
    let mut l = sine(1000.0, 0.8, frames(0.5));
    let mut r = sine(1000.0, 0.01, frames(0.5));
    run(fx.as_mut(), &mut l, &mut r);
    let from = frames(0.4);
    let left = db(peak(&l[from..]) / 0.8);
    let right = db(peak(&r[from..]) / 0.01);
    assert!(left < -10.0);
    assert!((left - right).abs() < 0.1, "{left} {right}");
}

#[test]
fn a_keyed_multiband_lowers_the_band_the_key_sounds_in() {
    let n = frames(2.0);
    let input = mixed(&[&sine(40.0, gain(-12.0), n), &sine(15000.0, gain(-12.0), n)]);
    let setup = |fx: &mut dyn Effect| {
        for band in 0..3 {
            band_with(band, -30.0, 8.0, 0.0)(fx);
        }
    };
    // A low key: the lows go down by what the key is over, the highs stay.
    let kick = sine(60.0, gain(-6.0), n);
    let out = render(EffectKind::Multiband, SR, &setup, &input, Some(&kick));
    let want = static_gain_db(-6.0, -30.0, 8.0);
    let low = tone_gain_db(SR, &input, &out, 40.0);
    let high = tone_gain_db(SR, &input, &out, 15000.0);
    assert!((low - want).abs() < 0.5, "low {low} dB, want {want}");
    assert!(high.abs() < 0.05, "high {high} dB");
    // A high key: the other way round.
    let hat = sine(10000.0, gain(-6.0), n);
    let out = render(EffectKind::Multiband, SR, &setup, &input, Some(&hat));
    let low = tone_gain_db(SR, &input, &out, 40.0);
    let high = tone_gain_db(SR, &input, &out, 15000.0);
    assert!(low.abs() < 0.05, "low {low} dB");
    assert!((high - want).abs() < 0.5, "high {high} dB, want {want}");
}

#[test]
fn a_silent_key_leaves_the_multiband_flat_however_loud_the_sound() {
    let input = noise(0.9, frames(1.0), 43);
    let silent = vec![0.0; input.len()];
    let setup = |fx: &mut dyn Effect| {
        for band in 0..3 {
            band_with(band, -50.0, 20.0, 0.0)(fx);
        }
    };
    let out = render(EffectKind::Multiband, SR, &setup, &input, Some(&silent));
    assert!(out == render(EffectKind::Multiband, SR, &untouched, &input, None));
}

// ---------------------------------------------------------------------------------------------
// The dynamic EQ.

fn eq_band(
    band: u32,
    freq: f32,
    width: f32,
    threshold: f32,
    amount: f32,
) -> impl Fn(&mut dyn Effect) {
    move |fx| {
        fx.set_param(d::of(band, d::FREQUENCY), freq);
        fx.set_param(d::of(band, d::WIDTH), width);
        fx.set_param(d::of(band, d::THRESHOLD), threshold);
        fx.set_param(d::of(band, d::GAIN), amount);
    }
}

#[test]
fn dynamic_eq_untouched_gives_the_very_same_samples() {
    let input = noise(0.9, frames(0.5), 44);
    assert!(render(EffectKind::DynamicEq, SR, &|_| {}, &input, None) == input);
    for amount in [-18.0, 6.0] {
        // And a band that is set but never over its threshold.
        let quiet = noise(gain(-40.0), frames(0.5), 45);
        let setup = eq_band(1, 1000.0, 1.0, -20.0, amount);
        assert!(render(EffectKind::DynamicEq, SR, &setup, &quiet, None) == quiet);
        // A loud tone far from the band does not set it off.
        let far = sine(100.0, gain(-6.0), frames(0.5));
        let setup = eq_band(2, 3000.0, 1.0, -30.0, amount);
        assert!(render(EffectKind::DynamicEq, SR, &setup, &far, None) == far);
    }
}

#[test]
fn dynamic_eq_moves_by_what_is_over_up_to_its_amount() {
    for (band, freq) in [(0, 60.0), (1, 1000.0), (2, 9000.0)] {
        let input = sine(freq, gain(-10.0), frames(2.0));
        for (threshold, amount, want) in [
            (-20.0, -18.0, -10.0),
            (-20.0, -6.0, -6.0),
            (-13.0, -18.0, -3.0),
            (-10.0, -18.0, 0.0),
            (-40.0, -18.0, -18.0),
            // Up: what is over, at most the amount, at most 6 dB.
            (-13.0, 6.0, 3.0),
            (-20.0, 6.0, 6.0),
            (-20.0, 2.5, 2.5),
            (-12.0, 6.0, 2.0),
            (-10.0, 6.0, 0.0),
            (-60.0, 6.0, 6.0),
            (-60.0, 18.0, 6.0),
        ] {
            let setup = eq_band(band, freq, 1.0, threshold, amount);
            let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
            let got = tone_gain_db(SR, &input, &out, freq);
            assert!(
                (got - want).abs() < 0.1,
                "{freq} Hz, threshold {threshold}, amount {amount}: {got} dB, want {want}"
            );
        }
    }
}

#[test]
fn dynamic_eq_raises_no_more_than_6_db() {
    // A loud tone right on the band, far over the threshold: +6 dB, from its first sample on.
    let input = sine(1000.0, gain(-12.0), frames(2.0));
    let setup = eq_band(1, 1000.0, 1.0, -60.0, 6.0);
    let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
    let got = tone_gain_db(SR, &input, &out, 1000.0);
    assert!((got - 6.0).abs() < 0.02, "{got} dB");
    let most = gain(-12.0 + 6.0) * 1.001;
    assert!(peak(&out) <= most, "{} over {most}", peak(&out));
    // Beside the band less, never more.
    for step in -8..=8 {
        let freq = 1000.0 * 2.0_f32.powf(step as f32 / 4.0);
        let input = sine(freq, gain(-12.0), frames(2.0));
        let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
        let got = tone_gain_db(SR, &input, &out, freq);
        assert!(got <= 6.01 && got > -0.01, "{freq} Hz: {got} dB");
    }
    // The amount never goes past 6 dB, however it is asked for.
    let mut fx = prepared(EffectKind::DynamicEq);
    eq_band(1, 1000.0, 1.0, -60.0, 40.0)(fx.as_mut());
    let mut l = sine(1000.0, gain(-12.0), frames(1.0));
    let mut r = l.clone();
    run(fx.as_mut(), &mut l, &mut r);
    assert!(peak(&l[frames(0.5)..]) <= most);
    assert_eq!(fx.reduction_db(), 0.0, "raising is no reduction");
}

#[test]
fn dynamic_eq_raises_only_around_its_frequency() {
    let n = frames(2.0);
    let input = mixed(&[
        &sine(1000.0, gain(-10.0), n),
        &sine(100.0, gain(-30.0), n),
        &sine(10000.0, gain(-30.0), n),
    ]);
    let setup = eq_band(1, 1000.0, 1.0, -22.0, 6.0);
    let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
    let at = tone_gain_db(SR, &input, &out, 1000.0);
    assert!((at - 6.0).abs() < 0.05, "at the frequency: {at} dB");
    for freq in [100.0, 10000.0] {
        let got = tone_gain_db(SR, &input, &out, freq);
        assert!(got.abs() < 0.3, "{freq} Hz: {got} dB");
    }
}

#[test]
fn dynamic_eq_lowers_only_around_its_frequency() {
    let n = frames(2.0);
    let input = mixed(&[
        &sine(1000.0, gain(-10.0), n),
        &sine(100.0, gain(-30.0), n),
        &sine(10000.0, gain(-30.0), n),
    ]);
    let setup = eq_band(1, 1000.0, 1.0, -22.0, -12.0);
    let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
    let at = tone_gain_db(SR, &input, &out, 1000.0);
    assert!((at + 12.0).abs() < 0.2, "at the frequency: {at} dB");
    for freq in [100.0, 10000.0] {
        let got = tone_gain_db(SR, &input, &out, freq);
        assert!(got.abs() < 0.5, "{freq} Hz: {got} dB");
    }
    // A narrower band reaches less far: an octave away, 0.3 octaves wide against 3.
    let beside = mixed(&[&sine(1000.0, gain(-10.0), n), &sine(2000.0, gain(-40.0), n)]);
    let gain_beside = |width: f32| {
        let setup = eq_band(1, 1000.0, width, -22.0, -12.0);
        let out = render(EffectKind::DynamicEq, SR, &setup, &beside, None);
        tone_gain_db(SR, &beside, &out, 2000.0)
    };
    let (narrow, wide) = (gain_beside(0.3), gain_beside(3.0));
    assert!(narrow > -1.0 && wide < -5.0, "narrow {narrow}, wide {wide}");
}

#[test]
fn dynamic_eq_does_not_bend_a_low_tone_it_holds_down() {
    // On the band's frequency and beside it: the cut is steady, so no overtones appear.
    for (centre, freq) in [(40.0, 40.0), (40.0, 60.0), (100.0, 80.0)] {
        let input = sine(freq, gain(-6.0), frames(3.0));
        let setup = eq_band(0, centre, 1.0, -40.0, -12.0);
        let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
        let last = &out[frames(2.0)..];
        let tone = tone_level(last, SR, freq);
        assert!(db(tone / gain(-6.0)) < -3.0, "{freq} Hz is held down");
        for times in [2.0, 3.0] {
            let over = db(tone_level(last, SR, freq * times) / tone);
            assert!(
                over < -80.0,
                "{freq} Hz in a band at {centre}: x{times} at {over} dB"
            );
        }
    }
}

#[test]
fn dynamic_eq_does_not_bend_a_low_tone_it_raises() {
    for (centre, freq) in [(40.0, 40.0), (40.0, 60.0), (100.0, 80.0)] {
        let input = sine(freq, gain(-12.0), frames(3.0));
        let setup = eq_band(0, centre, 1.0, -40.0, 6.0);
        let out = render(EffectKind::DynamicEq, SR, &setup, &input, None);
        let last = &out[frames(2.0)..];
        let tone = tone_level(last, SR, freq);
        assert!(db(tone / gain(-12.0)) > 2.0, "{freq} Hz is raised");
        for times in [2.0, 3.0] {
            let over = db(tone_level(last, SR, freq * times) / tone);
            assert!(
                over < -80.0,
                "{freq} Hz in a band at {centre}: x{times} at {over} dB"
            );
        }
    }
}

#[test]
fn dynamic_eq_moves_both_sides_together() {
    let mut fx = prepared(EffectKind::DynamicEq);
    eq_band(1, 2000.0, 1.0, -30.0, -12.0)(fx.as_mut());
    let mut l = sine(2000.0, 0.5, frames(1.0));
    let mut r = sine(2000.0, 0.005, frames(1.0));
    run(fx.as_mut(), &mut l, &mut r);
    let from = frames(0.5);
    let left = db(peak(&l[from..]) / 0.5);
    let right = db(peak(&r[from..]) / 0.005);
    assert!((left + 12.0).abs() < 0.2, "{left}");
    assert!((left - right).abs() < 0.1, "{left} {right}");
    assert!((fx.reduction_db() - 12.0).abs() < 0.01);
}

#[test]
fn a_keyed_dynamic_eq_lowers_its_band_while_the_key_sounds_there() {
    let n = frames(2.0);
    let input = mixed(&[&sine(300.0, gain(-30.0), n), &sine(3000.0, gain(-30.0), n)]);
    let setup = eq_band(1, 3000.0, 1.0, -26.0, -18.0);
    // The sound itself is under the threshold.
    assert!(render(EffectKind::DynamicEq, SR, &setup, &input, None) == input);
    // A voice at the band's frequency, 10 dB over: the band goes down by 10.
    let voice = sine(3000.0, gain(-16.0), n);
    let out = render(EffectKind::DynamicEq, SR, &setup, &input, Some(&voice));
    let at = tone_gain_db(SR, &input, &out, 3000.0);
    let away = tone_gain_db(SR, &input, &out, 300.0);
    assert!((at + 10.0).abs() < 0.1, "{at} dB");
    assert!(away.abs() < 0.3, "{away} dB");
    // A key that sounds somewhere else, or not at all, lowers nothing.
    let bass = sine(80.0, gain(-6.0), n);
    assert!(render(EffectKind::DynamicEq, SR, &setup, &input, Some(&bass)) == input);
    let loud = noise(0.9, n, 46);
    let silent = vec![0.0; n];
    assert!(render(EffectKind::DynamicEq, SR, &setup, &loud, Some(&silent)) == loud);
    // A band that raises goes up while the key sounds there: 4 dB over, 4 dB up.
    let setup = eq_band(1, 3000.0, 1.0, -20.0, 6.0);
    let out = render(EffectKind::DynamicEq, SR, &setup, &input, Some(&voice));
    let at = tone_gain_db(SR, &input, &out, 3000.0);
    assert!((at - 4.0).abs() < 0.1, "{at} dB");
    assert!(render(EffectKind::DynamicEq, SR, &setup, &input, Some(&bass)) == input);
}

#[test]
fn dynamic_eq_comes_back_when_the_sound_goes_quiet() {
    // 0.5 s loud, then 20 dB quieter (under the threshold): the cut lets go in the release.
    let n = frames(1.5);
    let input: Vec<f32> = (sine(1000.0, 1.0, n).iter().enumerate())
        .map(|(i, v)| {
            v * if i < frames(0.5) {
                gain(-10.0)
            } else {
                gain(-30.0)
            }
        })
        .collect();
    let mut fx = prepared(EffectKind::DynamicEq);
    eq_band(1, 1000.0, 1.0, -22.0, -12.0)(fx.as_mut());
    let (mut l, mut r) = (input.clone(), input.clone());
    run(fx.as_mut(), &mut l[..frames(0.5)], &mut r[..frames(0.5)]);
    assert!((fx.reduction_db() - 12.0).abs() < 0.01);
    run(fx.as_mut(), &mut l[frames(0.5)..], &mut r[frames(0.5)..]);
    let after = db(peak(&l[frames(1.2)..]) / gain(-30.0));
    assert!(after.abs() < 0.05, "{after} dB");
    assert!(fx.reduction_db() < 0.01);

    // Up as well: 6 dB up while loud, as it was once quiet.
    let mut fx = prepared(EffectKind::DynamicEq);
    eq_band(1, 1000.0, 1.0, -22.0, 6.0)(fx.as_mut());
    let (mut l, mut r) = (input.clone(), input.clone());
    run(fx.as_mut(), &mut l[..frames(0.5)], &mut r[..frames(0.5)]);
    let loud = db(peak(&l[frames(0.3)..frames(0.5)]) / gain(-10.0));
    assert!((loud - 6.0).abs() < 0.05, "{loud} dB");
    run(fx.as_mut(), &mut l[frames(0.5)..], &mut r[frames(0.5)..]);
    let after = db(peak(&l[frames(1.2)..]) / gain(-30.0));
    assert!(after.abs() < 0.05, "{after} dB");
}

// ---------------------------------------------------------------------------------------------
// Both.

fn at_work(kind: EffectKind) -> impl Fn(&mut dyn Effect) {
    move |fx| match kind {
        EffectKind::Multiband => {
            for band in 0..3 {
                fx.set_param(m::of(band, m::THRESHOLD), -30.0);
                fx.set_param(m::of(band, m::RATIO), 4.0);
                fx.set_param(m::of(band, m::MAKEUP), 3.0);
            }
        }
        _ => {
            eq_band(0, 150.0, 1.0, -40.0, -12.0)(fx);
            eq_band(1, 1000.0, 1.0, -40.0, -12.0)(fx);
            eq_band(2, 6000.0, 1.0, -40.0, 6.0)(fx);
        }
    }
}

#[test]
fn the_two_add_no_delay() {
    for kind in [EffectKind::Multiband, EffectKind::DynamicEq] {
        let mut fx = prepared(kind);
        at_work(kind)(fx.as_mut());
        assert_eq!(fx.latency(), 0);
        let mut l = vec![0.0; BLOCK];
        l[0] = 0.5;
        let mut r = l.clone();
        run(fx.as_mut(), &mut l, &mut r);
        assert!(l[0] != 0.0 && r[0] != 0.0, "{}", kind.name());
    }
}

#[test]
fn the_two_do_the_same_at_every_rate() {
    for rate in RATES {
        let n = 2 * rate as usize;
        let input = sine_at(rate, 800.0, gain(-10.0), n);
        let out = render(
            EffectKind::Multiband,
            rate,
            &band_with(1, -30.0, 4.0, 0.0),
            &input,
            None,
        );
        let got = tone_gain_db(rate, &input, &out, 800.0);
        let want = static_gain_db(-10.0, -30.0, 4.0);
        assert!((got - want).abs() < 0.5, "multiband at {rate}: {got} dB");

        let input = sine_at(rate, 5000.0, gain(-10.0), n);
        let setup = eq_band(2, 5000.0, 1.0, -18.0, -18.0);
        let out = render(EffectKind::DynamicEq, rate, &setup, &input, None);
        let got = tone_gain_db(rate, &input, &out, 5000.0);
        assert!((got + 8.0).abs() < 0.1, "dynamic EQ at {rate}: {got} dB");
    }
}

#[test]
fn the_two_do_the_same_in_every_block_size() {
    // Loud and quiet in turns, so the gains keep moving.
    let n = frames(1.0);
    let input: Vec<f32> = noise(0.3, n, 47)
        .iter()
        .enumerate()
        .map(|(i, v)| if i / 7000 % 2 == 0 { *v } else { v * 1.0e-3 })
        .collect();
    let key = noise(0.3, n, 48);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for kind in [EffectKind::Multiband, EffectKind::DynamicEq] {
        for keyed in [false, true] {
            let render = |sizes: &[usize]| {
                let mut fx = meloet_sound::effects::create(kind);
                fx.prepare(SR, 2048);
                at_work(kind)(fx.as_mut());
                let (mut l, mut r) = (input.clone(), input.clone());
                let (mut at, mut turn) = (0, 0);
                while at < n {
                    let len = sizes[turn % sizes.len()].min(n - at);
                    let (l, r, k) = (
                        &mut l[at..at + len],
                        &mut r[at..at + len],
                        &key[at..at + len],
                    );
                    if keyed {
                        fx.process_keyed(l, r, k, k, &ctx);
                    } else {
                        fx.process(l, r, &ctx);
                    }
                    at += len;
                    turn += 1;
                }
                l
            };
            let whole = render(&[2048]);
            assert!(whole != input, "{}: at work", kind.name());
            for sizes in [&[32][..], &[256], &[1, 7, 64, 333, 1024, 2048]] {
                assert!(
                    render(sizes) == whole,
                    "{} (keyed: {keyed}) in blocks of {sizes:?}",
                    kind.name()
                );
            }
        }
    }
}

#[test]
#[ignore = "a measurement, not a check"]
fn time_per_block() {
    use std::time::Instant;
    const BLOCKS: usize = 20_000;
    let block_us = BLOCK as f64 / f64::from(SR) * 1.0e6;
    println!("48 kHz, {BLOCK} frames ({block_us:.0} us), {BLOCKS} blocks each, us per block");
    let source_l = noise(0.25, BLOCK, 1);
    let source_r = noise(0.25, BLOCK, 2);
    let ctx = EffectContext { tempo_bpm: TEMPO };
    for kind in [
        EffectKind::Multiband,
        EffectKind::DynamicEq,
        EffectKind::Compressor,
    ] {
        // As it is new; at work; at work with a key; at work with every parameter moving.
        let mut row = Vec::new();
        for (work, keyed, moving) in [
            (false, false, false),
            (true, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            let mut fx = prepared(kind);
            if work && kind != EffectKind::Compressor {
                at_work(kind)(fx.as_mut());
            }
            let (mut left, mut right) = (source_l.clone(), source_r.clone());
            let params = kind.params();
            let began = Instant::now();
            for block in 0..BLOCKS {
                if moving {
                    for (index, spec) in params.iter().enumerate() {
                        let t = ((block + index) % 7) as f32 / 6.0;
                        fx.set_param(index as u32, spec.min + (spec.max - spec.min) * t);
                    }
                }
                left.copy_from_slice(&source_l);
                right.copy_from_slice(&source_r);
                if keyed {
                    fx.process_keyed(&mut left, &mut right, &source_r, &source_l, &ctx);
                } else {
                    fx.process(&mut left, &mut right, &ctx);
                }
                std::hint::black_box((&left, &right));
            }
            row.push(began.elapsed().as_secs_f64() * 1.0e6 / BLOCKS as f64);
        }
        println!(
            "{:12} new {:6.2}  at work {:6.2}  keyed {:6.2}  all moving {:6.2}   (x128 at work: {:.1} % of a block)",
            kind.name(),
            row[0],
            row[1],
            row[2],
            row[3],
            row[1] * 128.0 / block_us * 100.0
        );
    }
}
