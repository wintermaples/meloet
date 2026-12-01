//! EQ: low shelf, two peaks, high shelf, and (round 14 M5) four more peaks while in use, and a
//! cut in place of each shelf. Design: Andrew Simper's linear trapezoidal state variable filter
//! (cytomic.com, "SvfLinearTrapOptimised2"); width to Q as in RBJ's cookbook; the cuts are
//! Butterworth. What it does at each frequency is `meloet_model::effects::eq_curve`, the line
//! the drawn view shows.

use meloet_engine::{Effect, EffectContext, FADE_S};
use meloet_model::effects::eq_curve::{butterworth_q, slope_sections};
use meloet_model::effects::{EffectKind, eq4 as p};

use super::dsp::{self, Ramp, SMOOTH_S, Svf, SvfCoefs};

const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

#[derive(Clone, Copy, Default)]
struct Coefs {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

pub(super) struct Band {
    shape: Shape,
    /// The natural log of the frequency, so a sweep takes the same time per octave.
    pub(super) log_freq: Ramp,
    pub(super) gain_db: Ramp,
    width: Ramp,
    coefs: Coefs,
    /// Per channel: the two integrator states.
    pub(super) state: [[f32; 2]; 2],
}

impl Band {
    pub(super) fn new(shape: Shape) -> Band {
        Band {
            shape,
            log_freq: Ramp::new(0.0),
            gain_db: Ramp::new(0.0),
            width: Ramp::new(1.0),
            coefs: Coefs::default(),
            state: [[0.0; 2]; 2],
        }
    }

    pub(super) fn ramping(&self) -> bool {
        self.log_freq.active() || self.gain_db.active() || self.width.active()
    }

    /// Silence in gives silence out and leaves the band as it is.
    fn rests(&self) -> bool {
        !self.ramping() && self.state.iter().flatten().all(|s| *s == 0.0)
    }

    pub(super) fn snap(&mut self) {
        self.log_freq.snap();
        self.gain_db.snap();
        self.width.snap();
    }

    pub(super) fn update(&mut self, sample_rate: f32) {
        let freq = self.log_freq.get().exp().min(0.45 * sample_rate);
        let a = (self.gain_db.get() * (std::f32::consts::LN_10 / 40.0)).exp();
        let t = (std::f32::consts::PI * freq / sample_rate).tan();
        let (g, k, m0, m1, m2) = match self.shape {
            Shape::Peak => {
                let q = 1.0 / (2.0 * (std::f32::consts::LN_2 * 0.5 * self.width.get()).sinh());
                let k = 1.0 / (q * a);
                (t, k, 1.0, k * (a * a - 1.0), 0.0)
            }
            Shape::LowShelf => {
                let k = 1.0 / SHELF_Q;
                (t / a.sqrt(), k, 1.0, k * (a - 1.0), a * a - 1.0)
            }
            Shape::HighShelf => {
                let k = 1.0 / SHELF_Q;
                (t * a.sqrt(), k, a * a, k * (1.0 - a) * a, 1.0 - a * a)
            }
        };
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        self.coefs = Coefs {
            a1,
            a2,
            a3: g * a2,
            m0,
            m1,
            m2,
        };
    }

    #[inline]
    fn tick(c: &Coefs, s: &mut [f32; 2], v0: f32) -> f32 {
        let v3 = v0 - s[1];
        let v1 = c.a1 * s[0] + c.a2 * v3;
        let v2 = s[1] + c.a2 * s[0] + c.a3 * v3;
        s[0] = 2.0 * v1 - s[0];
        s[1] = 2.0 * v2 - s[1];
        c.m0 * v0 + c.m1 * v1 + c.m2 * v2
    }

    pub(super) fn process(&mut self, left: &mut [f32], right: &mut [f32], sample_rate: f32) {
        let mut i = 0;
        while i < left.len() && self.ramping() {
            self.log_freq.next();
            self.gain_db.next();
            self.width.next();
            self.update(sample_rate);
            left[i] = Self::tick(&self.coefs, &mut self.state[0], left[i]);
            right[i] = Self::tick(&self.coefs, &mut self.state[1], right[i]);
            i += 1;
        }
        let c = self.coefs;
        let [sl, sr] = &mut self.state;
        for (l, r) in left[i..].iter_mut().zip(&mut right[i..]) {
            *l = Self::tick(&c, sl, *l);
            *r = Self::tick(&c, sr, *r);
        }
        for s in self.state.iter_mut().flatten() {
            *s = dsp::flush(*s);
        }
    }
}

/// The highest frequency of a cut, as a share of the rate (the bands' own limit).
const CUT_MOST_OF_RATE: f32 = 0.45;

/// A Butterworth cut of 1 to 4 second-order sections, on both sides.
#[derive(Clone, Copy)]
struct CutFilter {
    sections: usize,
    k: [f32; 4],
    coefs: [SvfCoefs; 4],
    svf: [[Svf; 2]; 4],
}

impl CutFilter {
    fn new() -> CutFilter {
        let mut filter = CutFilter {
            sections: 0,
            k: [0.0; 4],
            coefs: [SvfCoefs::default(); 4],
            svf: [[Svf::default(); 2]; 4],
        };
        filter.set_sections(2);
        filter
    }

    fn set_sections(&mut self, sections: usize) {
        self.sections = sections.clamp(1, 4);
        for i in 0..4 {
            self.k[i] = (1.0 / butterworth_q(self.sections, i)) as f32;
        }
    }

    fn set_g(&mut self, g: f32) {
        for i in 0..self.sections {
            self.coefs[i] = SvfCoefs::new(g, self.k[i]);
        }
    }

    #[inline]
    fn run(&mut self, high_pass: bool, side: usize, x: f32) -> f32 {
        let mut y = x;
        for i in 0..self.sections {
            let (band, low) = self.svf[i][side].tick(&self.coefs[i], y);
            y = if high_pass {
                y - self.coefs[i].k * band - low
            } else {
                low
            };
        }
        y
    }

    fn clear(&mut self) {
        self.svf = [[Svf::default(); 2]; 4];
    }

    fn is_zero(&self) -> bool {
        self.svf[..self.sections].iter().flatten().all(Svf::is_zero)
    }

    fn flush(&mut self) {
        for svf in self.svf.iter_mut().flatten() {
            svf.flush();
        }
    }
}

/// Round 14 M5: 「低い音を切る」 (a high-pass) or 「高い音を切る」 (a low-pass) of a band. Turning it
/// on or off fades it in or out over [`FADE_S`]; another slope fades from the cut as it was
/// into the new one over the same time. Not run at all while off.
struct Cut {
    high_pass: bool,
    log_freq: Ramp,
    on: bool,
    /// How much of the cut is heard, 0 to 1.
    mix: Ramp,
    now: CutFilter,
    was: CutFilter,
    /// Frames until only `now` is heard.
    swap_left: u32,
}

impl Cut {
    fn new(high_pass: bool) -> Cut {
        Cut {
            high_pass,
            log_freq: Ramp::new(0.0),
            on: false,
            mix: Ramp::new(0.0),
            now: CutFilter::new(),
            was: CutFilter::new(),
            swap_left: 0,
        }
    }

    fn idle(&self) -> bool {
        !self.on && !self.mix.active() && self.mix.get() == 0.0 && self.swap_left == 0
    }

    /// Silence in gives silence out and leaves the cut as it is.
    fn rests(&self) -> bool {
        self.idle()
            || !self.mix.active()
                && !self.log_freq.active()
                && self.swap_left == 0
                && self.now.is_zero()
    }

    fn g(&self, sample_rate: f32) -> f32 {
        let freq = self
            .log_freq
            .get()
            .exp()
            .min(CUT_MOST_OF_RATE * sample_rate);
        (std::f32::consts::PI * freq / sample_rate).tan()
    }

    fn set_freq(&mut self, log_freq: f32, frames: u32) {
        let frames = if self.idle() { 0 } else { frames };
        self.log_freq.set(log_freq, frames);
    }

    fn set_on(&mut self, on: bool, fade: u32, sample_rate: f32) {
        if on == self.on {
            return;
        }
        if on && self.idle() {
            self.now.clear();
            self.log_freq.snap();
            self.now.set_g(self.g(sample_rate));
        }
        self.on = on;
        self.mix.set(if on { 1.0 } else { 0.0 }, fade);
    }

    fn set_slope(&mut self, step: f32, fade: u32, sample_rate: f32) {
        let sections = slope_sections(step);
        if sections == self.now.sections {
            return;
        }
        if self.idle() || fade == 0 {
            self.now.set_sections(sections);
            self.now.clear();
        } else {
            self.was = self.now;
            self.now.set_sections(sections);
            self.now.clear();
            self.swap_left = fade;
        }
        self.now.set_g(self.g(sample_rate));
    }

    fn snap(&mut self, sample_rate: f32) {
        self.log_freq.snap();
        self.mix.snap();
        self.swap_left = 0;
        self.now.set_g(self.g(sample_rate));
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], sample_rate: f32, fade: u32) {
        if self.idle() {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.log_freq.active() {
                self.log_freq.next();
                let g = self.g(sample_rate);
                self.now.set_g(g);
                if self.swap_left > 0 {
                    self.was.set_g(g);
                }
            }
            let m = self.mix.next();
            let (x_l, x_r) = (*l, *r);
            let mut y_l = self.now.run(self.high_pass, 0, x_l);
            let mut y_r = self.now.run(self.high_pass, 1, x_r);
            if self.swap_left > 0 {
                let new = 1.0 - self.swap_left as f32 / fade.max(1) as f32;
                let old_l = self.was.run(self.high_pass, 0, x_l);
                let old_r = self.was.run(self.high_pass, 1, x_r);
                y_l = old_l + (y_l - old_l) * new;
                y_r = old_r + (y_r - old_r) * new;
                self.swap_left -= 1;
            }
            *l = x_l + (y_l - x_l) * m;
            *r = x_r + (y_r - x_r) * m;
        }
        self.now.flush();
        self.was.flush();
        if self.idle() {
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.now.clear();
        self.was.clear();
    }
}

/// Round 14 M5: bands 5 to 8, peaks that are heard only while in use. One not in use goes to
/// 0 dB over [`SMOOTH_S`] and is then not run at all; put in use, it comes in from 0 dB where it
/// was put, with no sweep.
struct Extra {
    band: Band,
    on: bool,
    gain_db: f32,
}

impl Extra {
    fn new() -> Extra {
        Extra {
            band: Band::new(Shape::Peak),
            on: false,
            gain_db: 0.0,
        }
    }

    fn idle(&self) -> bool {
        !self.on && !self.band.ramping() && self.band.gain_db.get() == 0.0
    }

    /// Frequency and width move at once while the band is not heard.
    fn frames(&self, n: u32) -> u32 {
        if self.idle() { 0 } else { n }
    }

    fn set_on(&mut self, on: bool, n: u32, sample_rate: f32) {
        if on && self.idle() {
            self.band.state = [[0.0; 2]; 2];
            self.band.snap();
            self.band.update(sample_rate);
        }
        self.on = on;
        let gain = if on { self.gain_db } else { 0.0 };
        self.band.gain_db.set(gain, n);
    }

    fn set_gain(&mut self, gain_db: f32, n: u32) {
        self.gain_db = gain_db;
        if self.on {
            self.band.gain_db.set(gain_db, n);
        }
    }

    fn rests(&self) -> bool {
        self.idle() || self.band.rests()
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], sample_rate: f32) {
        if self.idle() {
            return;
        }
        self.band.process(left, right, sample_rate);
        if self.idle() {
            self.band.state = [[0.0; 2]; 2];
        }
    }
}

pub struct Eq4 {
    sample_rate: f32,
    ramp_frames: u32,
    fade_frames: u32,
    fresh: bool,
    bands: [Band; 4],
    // round 14 M5
    /// The gains set on the low and the high band; the shelf of a band that cuts is at 0 dB.
    shelf_gain: [f32; 2],
    /// Of the low band, of the high band.
    cuts: [Cut; 2],
    extras: [Extra; p::EXTRA_COUNT as usize],
}

impl Eq4 {
    pub fn new() -> Eq4 {
        let mut eq = Eq4 {
            sample_rate: 48_000.0,
            ramp_frames: 960,
            fade_frames: 480,
            fresh: true,
            bands: [
                Band::new(Shape::LowShelf),
                Band::new(Shape::Peak),
                Band::new(Shape::Peak),
                Band::new(Shape::HighShelf),
            ],
            shelf_gain: [0.0; 2],
            cuts: [Cut::new(true), Cut::new(false)],
            extras: std::array::from_fn(|_| Extra::new()),
        };
        for (i, spec) in EffectKind::Eq4.params().iter().enumerate() {
            eq.set_param(i as u32, spec.default);
        }
        eq
    }

    /// The low (0) or the high (1) band's shelf goes to its gain, or to 0 dB while it cuts.
    fn aim_shelf(&mut self, side: usize) {
        let gain = if self.cuts[side].on {
            0.0
        } else {
            self.shelf_gain[side]
        };
        self.bands[side * 3].gain_db.set(gain, self.ramp_frames);
    }
}

impl Default for Eq4 {
    fn default() -> Eq4 {
        Eq4::new()
    }
}

impl Effect for Eq4 {
    fn prepare(&mut self, sample_rate: f32, _max_frames: usize) {
        self.sample_rate = sample_rate;
        self.ramp_frames = (SMOOTH_S * sample_rate) as u32;
        self.fade_frames = ((FADE_S * sample_rate) as u32).max(1);
        self.reset();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let Some(v) = dsp::accept(EffectKind::Eq4, index, value) else {
            return;
        };
        let n = self.ramp_frames;
        let (fade, rate) = (self.fade_frames, self.sample_rate);
        let b = &mut self.bands;
        match index {
            p::LOW_FREQ => {
                b[0].log_freq.set(v.ln(), n);
                self.cuts[0].set_freq(v.ln(), n);
            }
            p::LOW_GAIN => {
                self.shelf_gain[0] = v;
                self.aim_shelf(0);
            }
            p::LOW_MID_FREQ => b[1].log_freq.set(v.ln(), n),
            p::LOW_MID_GAIN => b[1].gain_db.set(v, n),
            p::LOW_MID_WIDTH => b[1].width.set(v, n),
            p::HIGH_MID_FREQ => b[2].log_freq.set(v.ln(), n),
            p::HIGH_MID_GAIN => b[2].gain_db.set(v, n),
            p::HIGH_MID_WIDTH => b[2].width.set(v, n),
            p::HIGH_FREQ => {
                b[3].log_freq.set(v.ln(), n);
                self.cuts[1].set_freq(v.ln(), n);
            }
            p::HIGH_GAIN => {
                self.shelf_gain[1] = v;
                self.aim_shelf(1);
            }
            p::LOW_CUT | p::HIGH_CUT => {
                let side = usize::from(index == p::HIGH_CUT);
                self.cuts[side].set_on(v >= 0.5, fade, rate);
                self.aim_shelf(side);
            }
            p::LOW_SLOPE => self.cuts[0].set_slope(v, fade, rate),
            p::HIGH_SLOPE => self.cuts[1].set_slope(v, fade, rate),
            _ => {
                let Some(at) = index.checked_sub(p::EXTRA) else {
                    return;
                };
                let Some(extra) = self.extras.get_mut((at / p::EXTRA_PARAMS) as usize) else {
                    return;
                };
                match at % p::EXTRA_PARAMS {
                    p::ON => extra.set_on(v >= 0.5, n, rate),
                    p::FREQ => {
                        let frames = extra.frames(n);
                        extra.band.log_freq.set(v.ln(), frames);
                    }
                    p::GAIN => extra.set_gain(v, n),
                    _ => {
                        let frames = extra.frames(n);
                        extra.band.width.set(v, frames);
                    }
                }
            }
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        let (rate, fade) = (self.sample_rate, self.fade_frames);
        if self.fresh {
            self.fresh = false;
            for band in &mut self.bands {
                band.snap();
                band.update(rate);
            }
            for extra in &mut self.extras {
                extra.band.snap();
                extra.band.update(rate);
            }
            for cut in &mut self.cuts {
                cut.snap(rate);
            }
        }
        let [low, low_mid, high_mid, high] = &mut self.bands;
        low.process(left, right, rate);
        self.cuts[0].process(left, right, rate, fade);
        low_mid.process(left, right, rate);
        high_mid.process(left, right, rate);
        for extra in &mut self.extras {
            extra.process(left, right, rate);
        }
        high.process(left, right, rate);
        self.cuts[1].process(left, right, rate, fade);
        if !dsp::all_finite(left, right) {
            self.reset();
            dsp::silence(left, right);
        }
    }

    fn reset(&mut self) {
        for band in &mut self.bands {
            band.state = [[0.0; 2]; 2];
        }
        for extra in &mut self.extras {
            extra.band.state = [[0.0; 2]; 2];
        }
        for cut in &mut self.cuts {
            cut.clear();
        }
        self.fresh = true;
    }

    fn resting(&self) -> bool {
        !self.fresh
            && self.bands.iter().all(Band::rests)
            && self.cuts.iter().all(Cut::rests)
            && self.extras.iter().all(Extra::rests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The EQ as it was before round 14 M5: its four bands in a row.
    struct Before {
        bands: [Band; 4],
        fresh: bool,
    }

    impl Before {
        fn set(&mut self, index: u32, v: f32, n: u32) {
            let b = &mut self.bands;
            match index {
                p::LOW_FREQ => b[0].log_freq.set(v.ln(), n),
                p::LOW_GAIN => b[0].gain_db.set(v, n),
                p::LOW_MID_FREQ => b[1].log_freq.set(v.ln(), n),
                p::LOW_MID_GAIN => b[1].gain_db.set(v, n),
                p::LOW_MID_WIDTH => b[1].width.set(v, n),
                p::HIGH_MID_FREQ => b[2].log_freq.set(v.ln(), n),
                p::HIGH_MID_GAIN => b[2].gain_db.set(v, n),
                p::HIGH_MID_WIDTH => b[2].width.set(v, n),
                p::HIGH_FREQ => b[3].log_freq.set(v.ln(), n),
                p::HIGH_GAIN => b[3].gain_db.set(v, n),
                _ => {}
            }
        }

        fn process(&mut self, left: &mut [f32], right: &mut [f32], rate: f32) {
            if self.fresh {
                self.fresh = false;
                for band in &mut self.bands {
                    band.snap();
                    band.update(rate);
                }
            }
            for band in &mut self.bands {
                band.process(left, right, rate);
            }
        }
    }

    /// A song of before round 14 sounds the same, to the bit: its new rows are at their
    /// defaults, and a band or a cut that is not heard is not run.
    #[test]
    fn the_first_ten_rows_sound_as_before() {
        let rate = 48_000.0;
        let mut eq = Eq4::new();
        eq.prepare(rate, 256);
        let mut before = Before {
            bands: [
                Band::new(Shape::LowShelf),
                Band::new(Shape::Peak),
                Band::new(Shape::Peak),
                Band::new(Shape::HighShelf),
            ],
            fresh: true,
        };
        let n = eq.ramp_frames;
        for (i, spec) in EffectKind::Eq4.params().iter().enumerate().take(10) {
            before.set(i as u32, spec.default, n);
        }
        let mut seed = 7_u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 - 0.5
        };
        let ctx = EffectContext { tempo_bpm: 120.0 };
        for block in 0..400 {
            if block % 37 == 5 {
                let index = (noise().abs() * 20.0) as u32 % p::FIRST_PARAMS;
                let spec = EffectKind::Eq4.param(index).unwrap();
                let v = spec.min + (spec.max - spec.min) * (noise() + 0.5);
                eq.set_param(index, v);
                before.set(index, v, n);
            }
            let frames = [256, 64, 1, 200][block % 4];
            let mut l: Vec<f32> = (0..frames).map(|_| noise()).collect();
            let mut r: Vec<f32> = (0..frames).map(|_| noise()).collect();
            let (mut bl, mut br) = (l.clone(), r.clone());
            eq.process(&mut l, &mut r, &ctx);
            before.process(&mut bl, &mut br, rate);
            assert!(l == bl && r == br, "block {block}");
        }
    }
}
