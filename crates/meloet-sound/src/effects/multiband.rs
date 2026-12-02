//! Multiband compressor: the sound is split into low, mid and high, each band is held down by
//! its own compressor (the curve and the detector of [`super::Compressor`]), and the bands are
//! added again.
//!
//! The split is two Linkwitz-Riley crossovers of 24 dB/oct (each side two Butterworth
//! sections), which are minimum phase: no delay is added. The low band also passes the
//! all-pass that the second crossover is for the other two, so with the same gain on every
//! band the sum is the input through two all-passes: the level of every frequency is kept,
//! only the phase turns. This holds wherever the two crossovers sit, also in the wrong order.
//!
//! With a key, each band listens to the same band of the key.

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::{EffectKind, multiband as p};

use super::compressor::reduction;
use super::dsp::{self, LN10_OVER_20, Ramp, SMOOTH_S, Svf, SvfCoefs};

const BANDS: usize = p::BAND_COUNT;
/// 1 / Q of a Butterworth section.
const K: f32 = std::f32::consts::SQRT_2;
const FLOOR: f32 = 1.0e-6;

/// One channel of one crossover.
#[derive(Clone, Copy, Default)]
struct Split {
    first: Svf,
    low: Svf,
    high: Svf,
}

impl Split {
    /// The part below and the part above the crossover.
    #[inline]
    fn tick(&mut self, c: &SvfCoefs, x: f32) -> (f32, f32) {
        let (band, low) = self.first.tick(c, x);
        let high = x - K * band - low;
        (self.low.tick(c, low).1, self.high.high(c, high))
    }

    fn flush(&mut self) {
        self.first.flush();
        self.low.flush();
        self.high.flush();
    }
}

/// One channel split in three.
#[derive(Clone, Copy, Default)]
struct Tree {
    lower: Split,
    upper: Split,
    /// What the upper crossover does to the phase of the two bands it makes.
    turn: Svf,
}

impl Tree {
    #[inline]
    fn tick(&mut self, lower: &SvfCoefs, upper: &SvfCoefs, x: f32) -> [f32; BANDS] {
        let (low, rest) = self.lower.tick(lower, x);
        let (mid, high) = self.upper.tick(upper, rest);
        let (band, _) = self.turn.tick(upper, low);
        [low - 2.0 * K * band, mid, high]
    }

    fn flush(&mut self) {
        self.lower.flush();
        self.upper.flush();
        self.turn.flush();
    }
}

struct Band {
    threshold: Ramp,
    /// 1 - 1/ratio.
    slope: Ramp,
    makeup_db: Ramp,
    /// How far the band is held down, in dB (0 or more).
    held: f32,
}

impl Band {
    const fn new() -> Band {
        Band {
            threshold: Ramp::new(0.0),
            slope: Ramp::new(0.0),
            makeup_db: Ramp::new(0.0),
            held: 0.0,
        }
    }
}

pub struct Multiband {
    sample_rate: f32,
    ramp_frames: u32,
    fresh: bool,
    /// The natural logs of the two crossover frequencies, the lower one first.
    log_split: [Ramp; 2],
    coefs: [SvfCoefs; 2],
    attack_ms: f32,
    release_ms: f32,
    attack_coef: f32,
    release_coef: f32,
    bands: [Band; BANDS],
    /// Left and right.
    sound: [Tree; 2],
    /// The key's bands; their phase does not matter, so the crossovers alone.
    key: [[Split; 2]; 2],
}

impl Multiband {
    pub fn new() -> Multiband {
        let mut m = Multiband {
            sample_rate: 48_000.0,
            ramp_frames: 960,
            fresh: true,
            log_split: [Ramp::new(0.0); 2],
            coefs: [SvfCoefs::default(); 2],
            attack_ms: 10.0,
            release_ms: 100.0,
            attack_coef: 0.0,
            release_coef: 0.0,
            bands: [Band::new(), Band::new(), Band::new()],
            sound: [Tree::default(); 2],
            key: [[Split::default(); 2]; 2],
        };
        for (i, spec) in EffectKind::Multiband.params().iter().enumerate() {
            m.set_param(i as u32, spec.default);
        }
        m
    }

    fn update_times(&mut self) {
        self.attack_coef = (-1000.0 / (self.attack_ms * self.sample_rate)).exp();
        self.release_coef = (-1000.0 / (self.release_ms * self.sample_rate)).exp();
    }

    fn tune(&mut self, split: usize) {
        let freq = (self.log_split[split].get().exp()).min(0.45 * self.sample_rate);
        let g = (std::f32::consts::PI * freq / self.sample_rate).tan();
        self.coefs[split] = SvfCoefs::new(g, K);
    }

    /// `key`: what the detectors hear in place of `left` and `right`.
    fn run(&mut self, left: &mut [f32], right: &mut [f32], key: Option<(&[f32], &[f32])>) {
        if self.fresh {
            self.fresh = false;
            for split in 0..2 {
                self.log_split[split].snap();
                self.tune(split);
            }
            for band in &mut self.bands {
                band.threshold.snap();
                band.slope.snap();
                band.makeup_db.snap();
            }
        }
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            for split in 0..2 {
                if self.log_split[split].active() {
                    self.log_split[split].next();
                    self.tune(split);
                }
            }
            let [lower, upper] = &self.coefs;
            let [sound_l, sound_r] = &mut self.sound;
            let in_l = sound_l.tick(lower, upper, *l);
            let in_r = sound_r.tick(lower, upper, *r);
            let heard = match key {
                Some((kl, kr)) => {
                    let mut peaks = [0.0_f32; BANDS];
                    for (side, splits) in [kl, kr].into_iter().zip(&mut self.key) {
                        let x = side.get(i).copied().unwrap_or(0.0);
                        let (low, rest) = splits[0].tick(lower, x);
                        let (mid, high) = splits[1].tick(upper, rest);
                        for (peak, part) in peaks.iter_mut().zip([low, mid, high]) {
                            *peak = peak.max(part.abs());
                        }
                    }
                    peaks
                }
                None => std::array::from_fn(|b| in_l[b].abs().max(in_r[b].abs())),
            };

            let (mut out_l, mut out_r) = (0.0, 0.0);
            for (b, band) in self.bands.iter_mut().enumerate() {
                let threshold = band.threshold.next();
                let slope = band.slope.next();
                let makeup = band.makeup_db.next();
                let level_db = heard[b].max(FLOOR).ln() / LN10_OVER_20;
                let want = reduction(level_db, threshold, slope);
                let coef = if want > band.held {
                    self.attack_coef
                } else {
                    self.release_coef
                };
                band.held = dsp::flush(want + coef * (band.held - want));
                let db = makeup - band.held;
                // The same gain on every band keeps the sum flat; 0 dB is exactly 1.
                let gain = if db == 0.0 {
                    1.0
                } else {
                    (db * LN10_OVER_20).exp()
                };
                out_l += gain * in_l[b];
                out_r += gain * in_r[b];
            }
            *l = out_l;
            *r = out_r;
        }
        for tree in &mut self.sound {
            tree.flush();
        }
        for split in self.key.iter_mut().flatten() {
            split.flush();
        }
        let held_finite = self.bands.iter().all(|b| b.held.is_finite());
        if !held_finite || !dsp::all_finite(left, right) {
            self.reset();
            dsp::silence(left, right);
        }
    }
}

impl Default for Multiband {
    fn default() -> Multiband {
        Multiband::new()
    }
}

impl Effect for Multiband {
    fn prepare(&mut self, sample_rate: f32, _max_frames: usize) {
        self.sample_rate = sample_rate;
        self.ramp_frames = (SMOOTH_S * sample_rate) as u32;
        self.update_times();
        self.reset();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let Some(v) = dsp::accept(EffectKind::Multiband, index, value) else {
            return;
        };
        let n = self.ramp_frames;
        match index {
            p::LOW_SPLIT => self.log_split[0].set(v.ln(), n),
            p::HIGH_SPLIT => self.log_split[1].set(v.ln(), n),
            p::ATTACK => {
                self.attack_ms = v;
                self.update_times();
            }
            p::RELEASE => {
                self.release_ms = v;
                self.update_times();
            }
            _ => {
                let at = index - p::BANDS;
                let Some(band) = self.bands.get_mut((at / p::BAND_PARAMS) as usize) else {
                    return;
                };
                match at % p::BAND_PARAMS {
                    p::THRESHOLD => band.threshold.set(v, n),
                    p::RATIO => band.slope.set(1.0 - 1.0 / v, n),
                    _ => band.makeup_db.set(v, n),
                }
            }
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
        self.sound = [Tree::default(); 2];
        self.key = [[Split::default(); 2]; 2];
        for band in &mut self.bands {
            band.held = 0.0;
        }
        self.fresh = true;
    }

    /// The band held down the most.
    fn reduction_db(&self) -> f32 {
        self.bands.iter().fold(0.0, |most, b| most.max(b.held))
    }
}
