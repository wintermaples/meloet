//! The gain of 「公開先に合わせる」.

use super::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn the_gain_brings_the_loudness_to_minus_14_unless_the_true_peak_would_pass_minus_1() {
    // Quiet, with room: louder by what is missing.
    let m = match_gain(Some(-18.6), Some(-6.0)).unwrap();
    assert!(
        near(m.gain_db, 4.6) && !m.limited && near(m.lufs, -14.0),
        "{m:?}"
    );
    // Quiet, without that much room: up to −1 dBTP.
    let m = match_gain(Some(-16.0), Some(-2.0)).unwrap();
    assert!(
        near(m.gain_db, 1.0) && m.limited && near(m.lufs, -15.0),
        "{m:?}"
    );
    // Loud: quieter, and the true peak is then far below the limit.
    let m = match_gain(Some(-8.0), Some(0.5)).unwrap();
    assert!(
        near(m.gain_db, -6.0) && !m.limited && near(m.lufs, -14.0),
        "{m:?}"
    );
    // A peak far above the rest: quieter than −14, to keep the peak at −1.
    let m = match_gain(Some(-16.0), Some(2.0)).unwrap();
    assert!(
        near(m.gain_db, -3.0) && m.limited && near(m.lufs, -19.0),
        "{m:?}"
    );
    // Exactly at the limit is not stopped by it.
    let m = match_gain(Some(-10.0), Some(3.0)).unwrap();
    assert!(near(m.gain_db, -4.0) && !m.limited, "{m:?}");
}

#[test]
fn a_loudness_not_measured_or_below_minus_70_cannot_be_matched() {
    assert_eq!(match_gain(None, Some(-20.0)), None);
    assert_eq!(match_gain(None, None), None);
    assert_eq!(match_gain(Some(-70.5), Some(-50.0)), None);
    assert_eq!(match_gain(Some(f32::NAN), Some(-50.0)), None);
    assert!(match_gain(Some(-70.0), Some(-50.0)).is_some());
    // A true peak that is not known does not stop the gain.
    let m = match_gain(Some(-20.0), None).unwrap();
    assert!(near(m.gain_db, 6.0) && !m.limited);
}

#[test]
fn the_factor_is_the_gain_as_a_ratio() {
    assert_eq!(factor(0.0), 1.0);
    assert!((factor(-6.0) - 0.501_187_2).abs() < 1e-6);
    assert!((factor(20.0) - 10.0).abs() < 1e-5);
}
