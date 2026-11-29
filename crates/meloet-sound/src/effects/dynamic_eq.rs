//! Dynamic EQ: three bells (the peak of the EQ) that move only while the sound around their
//! frequency is over the threshold, by what is over, at most by the band's 「上げ下げ」: down
//! when it is below 0, up when it is above 0. Going down, the rule is the de-esser's, on a band
//! with two sides. A band whose 「上げ下げ」 is 0 is not run, and a band that is not moved
//! gives its input sample for sample. Both sides share one gain. No delay is added.
//!
//! The bands work one after the other, so a band watches the sound the bands before it left;
//! with a key every band watches the key.
//!
//! The watched level comes from a band-pass with the bell's frequency and width (Simper's SVF).
//! For a steady tone its three outputs are a quarter turn apart, so `band² − low · high` is
//! the square of the band-pass's size at every sample: a level with no ripple, which lets the
//! cut follow low tones without bending them.

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::{EffectKind, dynamic_eq as p};

use super::dsp::{self, LN10_OVER_20, Ramp, SMOOTH_S, Svf, SvfCoefs};

/// The move covers 63 % of a step away from 0 dB in the first time, of a step back in the
/// second.
pub const ATTACK_MS: f32 = 3.0;
pub const RELEASE_MS: f32 = 80.0;

const BANDS: usize = p::BAND_COUNT;
/// The square of the quietest level that is looked at.
const FLOOR_POWER: f32 = 1.0e-12;

struct Band {
    /// The natural log of the frequency.
    log_freq: Ramp,
    width: Ramp,
    threshold_db: Ramp,
    /// The 「上げ下げ」, in dB.
    amount_db: Ramp,
    /// tan(pi * frequency / sample rate).
    g: f32,
    /// 1 / Q.
    k: f32,
    /// The band-pass that watches, and the bell while it lowers nothing.
    flat: SvfCoefs,
    watch: [Svf; 2],
    bell: [Svf; 2],
    /// Where the bell is now, in dB: below 0 down, above 0 up.
    gain_db: f32,
}

impl Band {
    fn new() -> Band {
        Band {
            log_freq: Ramp::new(0.0),
            width: Ramp::new(1.0),
            threshold_db: Ramp::new(0.0),
            amount_db: Ramp::new(0.0),
            g: 0.0,
            k: 1.0,
            flat: SvfCoefs::default(),
            watch: [Svf::default(); 2],
            bell: [Svf::default(); 2],
            gain_db: 0.0,
        }
    }

    fn snap(&mut self) {
        self.log_freq.snap();
        self.width.snap();
        self.threshold_db.snap();
        self.amount_db.snap();
    }

    fn tune(&mut self, sample_rate: f32) {
        let freq = self.log_freq.get().exp().min(0.45 * sample_rate);
        self.g = (std::f32::consts::PI * freq / sample_rate).tan();
        self.k = 2.0 * (std::f32::consts::LN_2 * 0.5 * self.width.get()).sinh();
        self.flat = SvfCoefs::new(self.g, self.k);
    }

    /// Nothing to do and nothing still sounding.
    fn rests(&self) -> bool {
        self.amount_db.get() == 0.0 && !self.amount_db.active() && self.gain_db == 0.0
    }

    fn clear(&mut self) {
        self.watch = [Svf::default(); 2];
        self.bell = [Svf::default(); 2];
        self.gain_db = 0.0;
    }

    fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key: Option<(&[f32], &[f32])>,
        sample_rate: f32,
        (attack, release): (f32, f32),
    ) {
        if self.rests() {
            self.snap();
            self.tune(sample_rate);
            self.clear();
            return;
        }
        let mut gain = self.gain_db;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            if self.log_freq.active() || self.width.active() {
                self.log_freq.next();
                self.width.next();
                self.tune(sample_rate);
            }
            let threshold = self.threshold_db.next();
            let amount = self.amount_db.next();

            let heard = match key {
                Some((kl, kr)) => [kl, kr].map(|side| side.get(i).copied().unwrap_or(0.0)),
                None => [*l, *r],
            };
            let mut power = 0.0_f32;
            for (x, state) in heard.into_iter().zip(&mut self.watch) {
                let (band, low) = state.tick(&self.flat, x);
                let high = x - self.k * band - low;
                power = power.max(band * band - low * high);
            }
            let power = (self.k * self.k * power).max(FLOOR_POWER);
            let over = 0.5 * power.ln() / LN10_OVER_20 - threshold;
            // A level that is not a number asks for nothing here; the end of the block sees it.
            let want = over.max(0.0).min(amount.abs()).copysign(amount);
            let coef = if want.abs() > gain.abs() {
                attack
            } else {
                release
            };
            gain = dsp::flush(want + coef * (gain - want));

            if gain == 0.0 {
                // The states go on, so the bell starts from the sound when it next moves.
                self.bell[0].tick(&self.flat, *l);
                self.bell[1].tick(&self.flat, *r);
            } else {
                // The peak of the EQ at `gain` dB.
                let a = (gain * (LN10_OVER_20 * 0.5)).exp();
                let k = self.k / a;
                let coefs = SvfCoefs::new(self.g, k);
                let m1 = k * (a * a - 1.0);
                for (x, state) in [&mut *l, &mut *r].into_iter().zip(&mut self.bell) {
                    let (band, _) = state.tick(&coefs, *x);
                    *x += m1 * band;
                }
            }
        }
        self.gain_db = gain;
        for state in self.watch.iter_mut().chain(&mut self.bell) {
            state.flush();
        }
    }
}

pub struct DynamicEq {
    sample_rate: f32,
    ramp_frames: u32,
    fresh: bool,
    attack_coef: f32,
    release_coef: f32,
    bands: [Band; BANDS],
}

impl DynamicEq {
    pub fn new() -> DynamicEq {
        let mut d = DynamicEq {
            sample_rate: 48_000.0,
            ramp_frames: 960,
            fresh: true,
            attack_coef: 0.0,
            release_coef: 0.0,
            bands: [Band::new(), Band::new(), Band::new()],
        };
        for (i, spec) in EffectKind::DynamicEq.params().iter().enumerate() {
            d.set_param(i as u32, spec.default);
        }
        d.update_times();
        d
    }

    fn update_times(&mut self) {
        self.attack_coef = (-1000.0 / (ATTACK_MS * self.sample_rate)).exp();
        self.release_coef = (-1000.0 / (RELEASE_MS * self.sample_rate)).exp();
    }

    /// `key`: what the bands watch in place of `left` and `right`.
    fn run(&mut self, left: &mut [f32], right: &mut [f32], key: Option<(&[f32], &[f32])>) {
        if self.fresh {
            self.fresh = false;
            for band in &mut self.bands {
                band.snap();
                band.tune(self.sample_rate);
            }
        }
        let times = (self.attack_coef, self.release_coef);
        for band in &mut self.bands {
            band.process(left, right, key, self.sample_rate, times);
        }
        let gains_finite = self.bands.iter().all(|b| b.gain_db.is_finite());
        if !gains_finite || !dsp::all_finite(left, right) {
            self.reset();
            dsp::silence(left, right);
        }
    }
}

impl Default for DynamicEq {
    fn default() -> DynamicEq {
        DynamicEq::new()
    }
}

impl Effect for DynamicEq {
    fn prepare(&mut self, sample_rate: f32, _max_frames: usize) {
        self.sample_rate = sample_rate;
        self.ramp_frames = (SMOOTH_S * sample_rate) as u32;
        self.update_times();
        self.reset();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let Some(v) = dsp::accept(EffectKind::DynamicEq, index, value) else {
            return;
        };
        let n = self.ramp_frames;
        let Some(band) = self.bands.get_mut((index / p::BAND_PARAMS) as usize) else {
            return;
        };
        match index % p::BAND_PARAMS {
            p::FREQUENCY => band.log_freq.set(v.ln(), n),
            p::WIDTH => band.width.set(v, n),
            p::THRESHOLD => band.threshold_db.set(v, n),
            _ => band.amount_db.set(v, n),
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        self.run(left, right, None);
    }

    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        _ctx: &EffectContext,
    ) {
        self.run(left, right, Some((key_l, key_r)));
    }

    fn reset(&mut self) {
        for band in &mut self.bands {
            band.clear();
        }
        self.fresh = true;
    }

    /// The band lowered the most; a band that is up lowers nothing.
    fn reduction_db(&self) -> f32 {
        self.bands.iter().fold(0.0, |most, b| most.max(-b.gain_db))
    }
}
