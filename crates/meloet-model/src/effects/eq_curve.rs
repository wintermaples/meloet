//! Round 14 M5: how much the built-in EQ (`EffectKind::Eq4`) raises or lowers each frequency,
//! once its values have moved where they go: the line of the drawn view, and the check of the
//! effect on the audio thread (`meloet-sound`, `effects/eq4.rs`), which must sound as drawn.
//!
//! Every band is Andrew Simper's trapezoidal state variable filter, which is the bilinear
//! transform of the analog one with its integrators at `g`: at `f` it does what the analog
//! filter does at Ω = tan(π f / rate) / g. With the analog filter's outputs
//! `low = 1 / D`, `band = S / D` (D = S² + k S + 1, S = jΩ), a band gives
//! `m0 · x + m1 · band + m2 · low`.

use std::f64::consts::{LN_2, PI, SQRT_2};

use super::{EffectKind, eq4};

/// One state variable filter: its integrator gain, damping and the mix of its outputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Svf {
    pub g: f64,
    pub k: f64,
    pub m0: f64,
    pub m1: f64,
    pub m2: f64,
}

impl Svf {
    /// |H|² at `t` = tan(π f / rate).
    fn power(&self, t: f64) -> f64 {
        let w = t / self.g;
        let (d_re, d_im) = (1.0 - w * w, self.k * w);
        let n_re = self.m0 * d_re + self.m2;
        let n_im = self.m0 * d_im + self.m1 * w;
        (n_re * n_re + n_im * n_im) / (d_re * d_re + d_im * d_im)
    }
}

/// The highest frequency a band is set to, as a share of the rate.
pub const MOST_OF_RATE: f64 = 0.45;

/// The Q of section `i` of a Butterworth cut of `sections` second-order sections (12 dB an
/// octave each), so that the sections together are flat below (or above) the cut and 3 dB
/// down at its 「高さ」.
pub fn butterworth_q(sections: usize, i: usize) -> f64 {
    let n = sections.max(1) as f64;
    1.0 / (2.0 * (PI * (2 * i + 1) as f64 / (4.0 * n)).cos())
}

/// How many sections the slope of step `step` has (12, 24, 36, 48 dB an octave).
pub fn slope_sections(step: f32) -> usize {
    (step.round().clamp(0.0, (eq4::SLOPES_DB.len() - 1) as f32) as usize) + 1
}

/// The width of a peak in octaves as its Q (RBJ's cookbook).
pub fn peak_q(width: f64) -> f64 {
    1.0 / (2.0 * (LN_2 * 0.5 * width).sinh())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    LowShelf,
    Peak,
    HighShelf,
    /// Lets through what is above (a low cut).
    HighPass,
    /// Lets through what is below (a high cut).
    LowPass,
}

/// The filter of one shape at `freq` Hz, `gain_db`, `width` octaves (peaks) or `q` (cuts).
pub fn svf(shape: Shape, freq: f64, gain_db: f64, shape_q: f64, rate: f64) -> Svf {
    let freq = freq.min(MOST_OF_RATE * rate);
    let t = (PI * freq / rate).tan();
    let a = 10f64.powf(gain_db / 40.0);
    match shape {
        Shape::Peak => {
            let k = 1.0 / (shape_q * a);
            Svf {
                g: t,
                k,
                m0: 1.0,
                m1: k * (a * a - 1.0),
                m2: 0.0,
            }
        }
        Shape::LowShelf => Svf {
            g: t / a.sqrt(),
            k: SQRT_2,
            m0: 1.0,
            m1: SQRT_2 * (a - 1.0),
            m2: a * a - 1.0,
        },
        Shape::HighShelf => Svf {
            g: t * a.sqrt(),
            k: SQRT_2,
            m0: a * a,
            m1: SQRT_2 * (1.0 - a) * a,
            m2: 1.0 - a * a,
        },
        Shape::HighPass => Svf {
            g: t,
            k: 1.0 / shape_q,
            m0: 1.0,
            m1: -1.0 / shape_q,
            m2: -1.0,
        },
        Shape::LowPass => Svf {
            g: t,
            k: 1.0 / shape_q,
            m0: 0.0,
            m1: 0.0,
            m2: 1.0,
        },
    }
}

fn value(values: &[f32], param: u32) -> f64 {
    let spec = &EffectKind::Eq4.params()[param as usize];
    f64::from(spec.clamp(values.get(param as usize).copied().unwrap_or(spec.default)))
}

/// Whether `band` (0 to 7) changes the sound: bands 5 to 8 only while in use.
pub fn in_use(values: &[f32], band: u32) -> bool {
    match eq4::band(band) {
        Some(rows) => rows.on.is_none_or(|on| value(values, on) >= 0.5),
        None => false,
    }
}

/// Whether the low (0) or the high (3) band cuts in place of its shelf.
pub fn cuts(values: &[f32], band: u32) -> bool {
    (eq4::band(band).and_then(|rows| rows.cut)).is_some_and(|(cut, _)| value(values, cut) >= 0.5)
}

/// The filters of `band` as its values say, in the order the sound goes through them.
/// Nothing for a band that is not in use.
pub fn band_filters(values: &[f32], band: u32, rate: f64) -> Vec<Svf> {
    let Some(rows) = eq4::band(band).filter(|_| in_use(values, band)) else {
        return Vec::new();
    };
    let freq = value(values, rows.freq);
    let gain = value(values, rows.gain);
    match rows.cut {
        Some((cut, slope)) if value(values, cut) >= 0.5 => {
            let shape = if band == 0 {
                Shape::HighPass
            } else {
                Shape::LowPass
            };
            let n = slope_sections(value(values, slope) as f32);
            (0..n)
                .map(|i| svf(shape, freq, 0.0, butterworth_q(n, i), rate))
                .collect()
        }
        Some(_) => {
            let shape = if band == 0 {
                Shape::LowShelf
            } else {
                Shape::HighShelf
            };
            vec![svf(shape, freq, gain, 0.0, rate)]
        }
        None => {
            let width = rows.width.map_or(1.0, |w| value(values, w));
            vec![svf(Shape::Peak, freq, gain, peak_q(width), rate)]
        }
    }
}

/// What `band` does at `freq` Hz, in dB; 0 for a band not in use.
pub fn band_db(values: &[f32], band: u32, freq: f64, rate: f64) -> f64 {
    let t = (PI * freq.min(0.4999 * rate) / rate).tan();
    let power: f64 = (band_filters(values, band, rate).iter())
        .map(|f| f.power(t))
        .product();
    10.0 * power.max(1e-30).log10()
}

/// What the whole EQ does at `freq` Hz, in dB.
pub fn eq_db(values: &[f32], freq: f64, rate: f64) -> f64 {
    (0..eq4::BANDS)
        .map(|band| band_db(values, band, freq, rate))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<f32> {
        EffectKind::Eq4.params().iter().map(|p| p.default).collect()
    }

    #[test]
    fn as_it_is_new_it_is_flat() {
        let v = defaults();
        for f in [20.0, 100.0, 1000.0, 9000.0, 19000.0] {
            assert!(eq_db(&v, f, 48_000.0).abs() < 1e-9, "{f}");
        }
        assert!(!in_use(&v, 4) && in_use(&v, 0) && in_use(&v, 3));
    }

    #[test]
    fn a_peak_has_its_gain_at_its_middle_and_a_shelf_far_out() {
        let mut v = defaults();
        v[eq4::LOW_MID_FREQ as usize] = 1000.0;
        v[eq4::LOW_MID_GAIN as usize] = 6.0;
        assert!((band_db(&v, 1, 1000.0, 48_000.0) - 6.0).abs() < 1e-9);
        v[eq4::LOW_GAIN as usize] = -9.0;
        assert!((band_db(&v, 0, 20.0, 48_000.0) + 9.0).abs() < 0.2);
        v[eq4::HIGH_GAIN as usize] = 4.0;
        assert!((band_db(&v, 3, 19_000.0, 48_000.0) - 4.0).abs() < 0.2);
    }

    #[test]
    fn a_cut_is_3_db_down_at_its_place_and_falls_by_its_slope() {
        for step in 0..4 {
            let mut v = defaults();
            v[eq4::LOW_CUT as usize] = 1.0;
            v[eq4::LOW_SLOPE as usize] = step as f32;
            v[eq4::LOW_FREQ as usize] = 200.0;
            v[eq4::LOW_GAIN as usize] = 12.0;
            let at = band_db(&v, 0, 200.0, 48_000.0);
            assert!((at + 3.0103).abs() < 0.01, "{step}: {at}");
            assert!(
                band_db(&v, 0, 4000.0, 48_000.0).abs() < 0.01,
                "the gain is not heard"
            );
            let slope = band_db(&v, 0, 25.0, 48_000.0) - band_db(&v, 0, 50.0, 48_000.0);
            let want = -f64::from(eq4::SLOPES_DB[step]);
            assert!((slope - want).abs() < 0.5, "{step}: {slope}");
            v[eq4::HIGH_CUT as usize] = 1.0;
            v[eq4::HIGH_SLOPE as usize] = step as f32;
            v[eq4::HIGH_FREQ as usize] = 2000.0;
            assert!((band_db(&v, 3, 2000.0, 48_000.0) + 3.0103).abs() < 0.05);
        }
    }

    #[test]
    fn bands_5_to_8_count_only_while_in_use() {
        let mut v = defaults();
        v[eq4::extra(1, eq4::GAIN) as usize] = 9.0;
        v[eq4::extra(1, eq4::FREQ) as usize] = 500.0;
        assert_eq!(band_db(&v, 5, 500.0, 48_000.0), 0.0);
        v[eq4::extra(1, eq4::ON) as usize] = 1.0;
        assert!((band_db(&v, 5, 500.0, 48_000.0) - 9.0).abs() < 1e-9);
        assert!((eq_db(&v, 500.0, 48_000.0) - 9.0).abs() < 1e-6);
    }

    #[test]
    fn the_butterworth_qs() {
        assert!((butterworth_q(1, 0) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12);
        assert!((butterworth_q(2, 0) - 0.541_196).abs() < 1e-6);
        assert!((butterworth_q(2, 1) - 1.306_563).abs() < 1e-6);
        assert_eq!(slope_sections(1.0), 2);
        assert_eq!(slope_sections(9.0), 4);
    }
}
