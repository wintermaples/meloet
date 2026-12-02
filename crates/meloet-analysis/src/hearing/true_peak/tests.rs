//! The true peak.

use super::*;

/// A sine at a quarter of the rate, its samples at 45°: every sample is at 0.707 of the
/// height the wave reaches between them.
fn between_samples(amplitude: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let s = amplitude * [1.0, 1.0, -1.0, -1.0][i % 4] * std::f32::consts::FRAC_1_SQRT_2;
            [s, s]
        })
        .collect()
}

#[test]
fn the_true_peak_hears_what_is_between_the_samples() {
    let mut tp = TruePeak::new(48_000).unwrap();
    assert_eq!(tp.db(), None);
    tp.feed(&[0.0; 512]);
    assert_eq!(tp.db(), None, "silence");

    let wave = between_samples(0.5, 48_000);
    let sample_peak = wave.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((20.0 * sample_peak.log10() + 9.03).abs() < 0.01);
    for block in wave.chunks(2 * 256) {
        tp.feed(block);
    }
    let db = tp.db().unwrap();
    assert!((db + 6.02).abs() < 0.2, "{db} dBTP");

    // The louder channel counts.
    let mut tp = TruePeak::new(44_100).unwrap();
    let left_only: Vec<f32> = (wave.chunks(2)).flat_map(|f| [f[0], 0.0]).collect();
    tp.feed(&left_only);
    assert!((tp.db().unwrap() + 6.02).abs() < 0.2);
}

#[test]
fn a_sample_that_is_not_a_number_does_not_spoil_the_true_peak() {
    let mut tp = TruePeak::new(48_000).unwrap();
    tp.feed(&[0.25, 0.25, f32::NAN, f32::INFINITY, -0.25, -0.25]);
    tp.feed(&between_samples(0.5, 4_800));
    let db = tp.db().unwrap();
    assert!(db.is_finite() && (db + 6.02).abs() < 0.2, "{db}");
}

/// The thread keeps numbers smaller than the smallest normal one (no flush-to-zero).
fn denormals_kept() -> bool {
    let tiny = std::hint::black_box(f32::MIN_POSITIVE);
    let half = std::hint::black_box(0.5f32);
    tiny * half != 0.0 && std::hint::black_box(tiny * half) * std::hint::black_box(1.0) != 0.0
}

#[test]
fn the_true_peak_leaves_the_threads_float_settings_as_they_were() {
    assert!(denormals_kept());
    let mut tp = TruePeak::new(48_000).unwrap();
    tp.feed(&between_samples(0.5, 4_800));
    assert!(denormals_kept(), "flush-to-zero was left on");
}
