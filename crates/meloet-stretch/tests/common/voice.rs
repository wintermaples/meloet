//! A made voice for tests and listening: pulses at the pitch through three resonances (an open
//! "a"), a little breath, and noise for a consonant.
#![allow(dead_code)]

use std::f64::consts::TAU;

pub fn hz_of(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

/// What sounds at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Silence,
    /// A sung note (a MIDI note number with its fraction).
    Note(f64),
    /// An "s".
    Noise,
}

struct Resonance {
    a1: f64,
    a2: f64,
    gain: f64,
    y1: f64,
    y2: f64,
}

impl Resonance {
    fn new(rate: f64, hz: f64, width: f64, gain: f64) -> Self {
        let r = (-std::f64::consts::PI * width / rate).exp();
        Resonance {
            a1: 2.0 * r * (TAU * hz / rate).cos(),
            a2: -r * r,
            gain: gain * (1.0 - r),
            y1: 0.0,
            y2: 0.0,
        }
    }
    fn run(&mut self, x: f64) -> f64 {
        let y = x * self.gain + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// `frames` frames at `rate` of the voice that sings `sound(seconds)`.
pub fn sing(rate: f64, frames: usize, sound: impl Fn(f64) -> Sound) -> Vec<f32> {
    let mut formants = [
        Resonance::new(rate, 700.0, 90.0, 1.0),
        Resonance::new(rate, 1150.0, 100.0, 0.6),
        Resonance::new(rate, 2600.0, 140.0, 0.35),
    ];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let (mut phase, mut tilt, mut level, mut hiss, mut last) = (0.0f64, 0.0f64, 0.0f64, 0.0, 0.0);
    // A pulse that falls between two samples is shared by them.
    let mut carry = 0.0f64;
    (0..frames)
        .map(|i| {
            let now = sound(i as f64 / rate);
            let mut pulse = carry;
            carry = 0.0;
            if let Sound::Note(note) = now {
                let step = hz_of(note) / rate;
                phase += step;
                if phase >= 1.0 {
                    phase -= 1.0;
                    // The pulse was `phase / step` of a sample ago.
                    let late = phase / step;
                    pulse += 1.0 - late;
                    carry = late;
                }
            }
            // The voice comes and goes over a few milliseconds.
            let want = if matches!(now, Sound::Note(_)) {
                1.0
            } else {
                0.0
            };
            level += (want - level) * (1.0 - (-1.0 / (0.008 * rate)).exp());
            let want = if now == Sound::Noise { 1.0 } else { 0.0 };
            hiss += (want - hiss) * (1.0 - (-1.0 / (0.004 * rate)).exp());
            tilt += (pulse * 40.0 - tilt) * 0.12;
            let white = noise();
            let source = (tilt + white * 0.004) * level;
            let voiced: f64 = formants.iter_mut().map(|f| f.run(source)).sum();
            let s = (white - last) * 0.08 * hiss;
            last = white;
            (voiced * 0.9 + s) as f32
        })
        .collect()
}

/// The power of `x` around `hz` (a band of two thirds of an octave), in dB.
pub fn band_db(x: &[f32], rate: f64, hz: f64) -> f64 {
    let mut power = 0.0;
    let mut count = 0;
    let mut f = hz / 1.26;
    while f <= hz * 1.26 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &s) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (TAU * i as f64 / x.len() as f64).cos();
            let a = TAU * f * i as f64 / rate;
            re += f64::from(s) * w * a.cos();
            im += f64::from(s) * w * a.sin();
        }
        power += re * re + im * im;
        count += 1;
        f += 2.0 * rate / x.len() as f64;
    }
    10.0 * (power / f64::from(count) / (x.len() as f64).powi(2))
        .max(1e-30)
        .log10()
}

pub fn rms_db(x: &[f32]) -> f64 {
    let sum: f64 = x.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    10.0 * (sum / x.len().max(1) as f64).max(1e-30).log10()
}
