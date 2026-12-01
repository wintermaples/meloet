//! Round 14 M5: the EQ with its cuts and bands 5 to 8 sounds as the drawn view's line says
//! (`meloet_model::effects::eq_curve`), and its switches do not click.

mod support;

use meloet_engine::Effect;
use meloet_model::effects::eq_curve::eq_db;
use meloet_model::effects::{EffectKind, eq4};
use support::*;

/// The gain in dB the effect gives a steady sine, once the filters have settled.
fn sine_gain_db(fx: &mut dyn Effect, freq: f32) -> f32 {
    fx.reset();
    let mut l = sine(freq, 0.1, frames(1.5));
    let mut r = l.clone();
    let input = rms(&l[frames(1.0)..]);
    run(fx, &mut l, &mut r);
    db(rms(&l[frames(1.0)..]) / input)
}

fn set(fx: &mut dyn Effect, values: &mut [f32], param: u32, value: f32) {
    fx.set_param(param, value);
    values[param as usize] = value;
}

fn defaults() -> Vec<f32> {
    EffectKind::Eq4.params().iter().map(|p| p.default).collect()
}

/// Several settings, each with every kind of band at work.
fn settings() -> Vec<Vec<(u32, f32)>> {
    let extra = |e: u32, param: u32| eq4::extra(e, param);
    vec![
        vec![
            (eq4::LOW_CUT, 1.0),
            (eq4::LOW_FREQ, 120.0),
            (eq4::LOW_SLOPE, 0.0),
            (eq4::LOW_MID_GAIN, -6.0),
            (eq4::HIGH_MID_GAIN, 4.5),
            (eq4::HIGH_MID_WIDTH, 0.6),
            (eq4::HIGH_GAIN, -3.0),
        ],
        vec![
            (eq4::LOW_CUT, 1.0),
            (eq4::LOW_FREQ, 60.0),
            (eq4::LOW_SLOPE, 3.0),
            (eq4::HIGH_CUT, 1.0),
            (eq4::HIGH_FREQ, 6000.0),
            (eq4::HIGH_SLOPE, 2.0),
            (extra(0, eq4::ON), 1.0),
            (extra(0, eq4::FREQ), 300.0),
            (extra(0, eq4::GAIN), 9.0),
            (extra(3, eq4::ON), 1.0),
            (extra(3, eq4::FREQ), 2400.0),
            (extra(3, eq4::GAIN), -12.0),
            (extra(3, eq4::WIDTH), 2.5),
        ],
        vec![
            (eq4::LOW_GAIN, 6.0),
            (eq4::HIGH_CUT, 1.0),
            (eq4::HIGH_FREQ, 12000.0),
            (eq4::HIGH_SLOPE, 1.0),
            (extra(1, eq4::ON), 1.0),
            (extra(1, eq4::GAIN), 3.0),
            (extra(2, eq4::ON), 1.0),
            (extra(2, eq4::FREQ), 4000.0),
            (extra(2, eq4::GAIN), -18.0),
            (extra(2, eq4::WIDTH), 0.2),
        ],
    ]
}

#[test]
fn it_sounds_as_its_line_says() {
    for (n, setting) in settings().into_iter().enumerate() {
        let mut fx = prepared(EffectKind::Eq4);
        let mut values = defaults();
        for (param, value) in setting {
            set(fx.as_mut(), &mut values, param, value);
        }
        for freq in [
            30.0, 55.0, 90.0, 130.0, 300.0, 700.0, 1500.0, 2400.0, 4000.0, 6500.0, 11000.0, 16000.0,
        ] {
            let want = eq_db(&values, f64::from(freq), f64::from(SR)) as f32;
            if want < -60.0 {
                continue;
            }
            let got = sine_gain_db(fx.as_mut(), freq);
            assert!(
                (got - want).abs() < 0.05,
                "setting {n}, {freq} Hz: {got} dB, the line says {want}"
            );
        }
    }
}

#[test]
fn a_cut_falls_by_its_slope() {
    for step in 0..4_u32 {
        let mut fx = prepared(EffectKind::Eq4);
        fx.set_param(eq4::LOW_CUT, 1.0);
        fx.set_param(eq4::LOW_FREQ, 400.0);
        fx.set_param(eq4::LOW_SLOPE, step as f32);
        let octave = sine_gain_db(fx.as_mut(), 100.0) - sine_gain_db(fx.as_mut(), 200.0);
        let want = -(eq4::SLOPES_DB[step as usize] as f32);
        assert!((octave - want).abs() < 1.5, "{step}: {octave}");
        let at = sine_gain_db(fx.as_mut(), 400.0);
        assert!((at + 3.01).abs() < 0.05, "{step}: {at}");
    }
}

#[test]
fn the_shelf_of_a_band_that_cuts_is_not_heard() {
    let mut fx = prepared(EffectKind::Eq4);
    fx.set_param(eq4::HIGH_GAIN, 12.0);
    fx.set_param(eq4::HIGH_FREQ, 2000.0);
    assert!((sine_gain_db(fx.as_mut(), 15000.0) - 12.0).abs() < 0.5);
    fx.set_param(eq4::HIGH_CUT, 1.0);
    assert!(sine_gain_db(fx.as_mut(), 15000.0) < -50.0);
    assert!(sine_gain_db(fx.as_mut(), 200.0).abs() < 0.05);
    fx.set_param(eq4::HIGH_CUT, 0.0);
    assert!(
        (sine_gain_db(fx.as_mut(), 15000.0) - 12.0).abs() < 0.5,
        "back"
    );
}

/// Largest step between neighbouring frames.
fn steepest(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// As `effects.rs` measures clicks: the steepest step around the change over the steepest
/// step of the steady sound before and after it.
fn click_ratio(fx: &mut dyn Effect, change: &mut dyn FnMut(&mut dyn Effect)) -> f32 {
    let total = frames(3.0);
    let mut l = sine(110.0, 0.25, total);
    let mut r = l.clone();
    let input = steepest(&l);
    let at = frames(2.0) / BLOCK * BLOCK;
    run(fx, &mut l[..at], &mut r[..at]);
    change(fx);
    run(fx, &mut l[at..], &mut r[at..]);
    let moved = at + frames(0.15);
    let steady = steepest(&l[at - frames(0.5)..at])
        .max(steepest(&l[moved..]))
        .max(input * 0.05);
    steepest(&l[at - 1..moved + 1]) / steady
}

/// Rows and their values.
type Sets = Vec<(u32, f32)>;

#[test]
fn switching_cuts_slopes_and_bands_does_not_click() {
    let band5 = |param| eq4::extra(0, param);
    let cases: Vec<(&str, Sets, Sets)> = vec![
        (
            "low cut on",
            vec![(eq4::LOW_FREQ, 110.0), (eq4::LOW_GAIN, 12.0)],
            vec![(eq4::LOW_CUT, 1.0)],
        ),
        (
            "low cut off",
            vec![(eq4::LOW_FREQ, 110.0), (eq4::LOW_CUT, 1.0)],
            vec![(eq4::LOW_CUT, 0.0)],
        ),
        (
            "slope 12 to 48",
            vec![(eq4::LOW_FREQ, 110.0), (eq4::LOW_CUT, 1.0)],
            vec![(eq4::LOW_SLOPE, 3.0)],
        ),
        (
            "slope 48 to 12",
            vec![
                (eq4::LOW_FREQ, 90.0),
                (eq4::LOW_CUT, 1.0),
                (eq4::LOW_SLOPE, 3.0),
            ],
            vec![(eq4::LOW_SLOPE, 0.0)],
        ),
        (
            "high cut on",
            vec![(eq4::HIGH_FREQ, 1000.0)],
            vec![(eq4::HIGH_CUT, 1.0)],
        ),
        (
            "band 5 in use",
            vec![(band5(eq4::FREQ), 110.0), (band5(eq4::GAIN), 18.0)],
            vec![(band5(eq4::ON), 1.0)],
        ),
        (
            "band 5 not in use",
            vec![
                (band5(eq4::ON), 1.0),
                (band5(eq4::FREQ), 110.0),
                (band5(eq4::GAIN), -18.0),
            ],
            vec![(band5(eq4::ON), 0.0)],
        ),
        (
            "band 5 put in use where it is dropped",
            vec![(band5(eq4::FREQ), 20000.0)],
            vec![
                (band5(eq4::FREQ), 110.0),
                (band5(eq4::GAIN), 18.0),
                (band5(eq4::ON), 1.0),
            ],
        ),
    ];
    for (name, before, change) in cases {
        let mut fx = prepared(EffectKind::Eq4);
        for (param, value) in before {
            fx.set_param(param, value);
        }
        let ratio = click_ratio(fx.as_mut(), &mut |fx| {
            for &(param, value) in &change {
                fx.set_param(param, value);
            }
        });
        println!("{name:40} {ratio:.2}");
        assert!(ratio <= 2.5, "{name}: {ratio}");
    }
}

#[test]
fn a_band_not_in_use_moves_nothing() {
    let mut fx = prepared(EffectKind::Eq4);
    for e in 0..eq4::EXTRA_COUNT {
        fx.set_param(eq4::extra(e, eq4::GAIN), 18.0);
        fx.set_param(eq4::extra(e, eq4::FREQ), 440.0);
    }
    fx.set_param(eq4::LOW_SLOPE, 3.0);
    let mut l = noise(0.8, frames(0.5), 3);
    let mut r = noise(0.8, frames(0.5), 4);
    let (in_l, in_r) = (l.clone(), r.clone());
    run(fx.as_mut(), &mut l, &mut r);
    assert!(l == in_l && r == in_r, "bit for bit");
}
