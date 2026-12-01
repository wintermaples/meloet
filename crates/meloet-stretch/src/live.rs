//! The pitch of a voice as it comes in, block by block (round 13 V9, the tuner): the YIN of
//! [`crate::pitch`] on the newest stretch of what came, one point every 10 ms, with the same
//! low-pass and the same rate brought down.
//!
//! Not for the audio thread. Everything is made in [`LivePitch::new`]: nothing is allocated
//! while samples come in.

use crate::pitch::{POINTS_PER_SECOND, Yin, decimation, lowpass, note_of_hz};

pub struct LivePitch {
    sample_rate: u32,
    factor: usize,
    taps: Box<[f32]>,
    /// The last `taps.len()` samples that came, twice over, so that they lie in a row from
    /// `input_at` on.
    input: Box<[f32]>,
    input_at: usize,
    /// Samples since the last low-rate one.
    phase: usize,
    yin: Yin,
    /// The last `yin.frame_len()` low-rate samples, twice over, as `input`.
    low: Box<[f32]>,
    low_at: usize,
    /// Low-rate samples since the start, up to the window's length.
    filled: usize,
    hop_low: usize,
    /// Low-rate samples since the last point.
    since: usize,
}

impl LivePitch {
    pub fn new(sample_rate: u32) -> LivePitch {
        let factor = decimation(sample_rate);
        let taps = lowpass(factor).into_boxed_slice();
        let yin = Yin::new(f64::from(sample_rate) / factor as f64);
        let hop_low = ((f64::from(sample_rate) / (POINTS_PER_SECOND * factor as f64)).round()
            as usize)
            .max(1);
        LivePitch {
            sample_rate,
            factor,
            input: vec![0.0; 2 * taps.len()].into_boxed_slice(),
            taps,
            input_at: 0,
            phase: 0,
            low: vec![0.0; 2 * yin.frame_len()].into_boxed_slice(),
            yin,
            low_at: 0,
            filled: 0,
            hop_low,
            since: 0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Round 14 R9: how many samples before the newest one a point is about (as
    /// [`crate::track_pitch`] places its points): where its window looks, and the delay of
    /// the low-pass.
    pub fn lag_frames(&self) -> usize {
        (self.yin.frame_len() - 1 - self.yin.centre()) * self.factor + self.taps.len() / 2
    }

    /// Samples from one point to the next.
    pub fn hop_frames(&self) -> usize {
        self.hop_low * self.factor
    }

    /// What came before is let go of: the next window is all new samples.
    pub fn restart(&mut self) {
        self.input.fill(0.0);
        self.low.fill(0.0);
        (
            self.input_at,
            self.phase,
            self.low_at,
            self.filled,
            self.since,
        ) = (0, 0, 0, 0, 0);
    }

    /// Takes `samples` (one channel, at the rate given to [`LivePitch::new`]). For every 10 ms
    /// of them, `point` gets the pitch of the newest window as a MIDI note number with its
    /// fraction (69.0 is 440 Hz), or `None` where no single voice sounds and while the first
    /// window is not full. What is not a number is taken as silence.
    pub fn push(
        &mut self,
        samples: impl IntoIterator<Item = f32>,
        mut point: impl FnMut(Option<f64>),
    ) {
        let taps = self.taps.len();
        let window = self.yin.frame_len();
        for sample in samples {
            let sample = if sample.is_finite() { sample } else { 0.0 };
            self.input[self.input_at] = sample;
            self.input[self.input_at + taps] = sample;
            self.input_at = (self.input_at + 1) % taps;
            self.phase += 1;
            if self.phase < self.factor {
                continue;
            }
            self.phase = 0;
            let recent = &self.input[self.input_at..self.input_at + taps];
            let low: f32 = (self.taps.iter().zip(recent)).map(|(t, x)| t * x).sum();
            self.low[self.low_at] = low;
            self.low[self.low_at + window] = low;
            self.low_at = (self.low_at + 1) % window;
            self.filled = (self.filled + 1).min(window);
            self.since += 1;
            if self.since < self.hop_low {
                continue;
            }
            self.since = 0;
            let note = if self.filled < window {
                None
            } else {
                let newest = &self.low[self.low_at..self.low_at + window];
                self.yin.detect(newest).map(note_of_hz)
            };
            point(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saw(rate: u32, hz: f64, seconds: f64) -> Vec<f32> {
        let n = (f64::from(rate) * seconds) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                (1..=8)
                    .map(|h| {
                        (2.0 * std::f64::consts::PI * hz * f64::from(h) * t).sin() / f64::from(h)
                    })
                    .sum::<f64>() as f32
                    * 0.3
            })
            .collect()
    }

    fn points(live: &mut LivePitch, signal: &[f32], block: usize) -> Vec<Option<f64>> {
        let mut got = Vec::new();
        for piece in signal.chunks(block) {
            live.push(piece.iter().copied(), |p| got.push(p));
        }
        got
    }

    #[test]
    fn steady_notes_are_found_within_a_few_cents_at_every_rate() {
        for rate in [44_100u32, 48_000, 96_000] {
            for hz in [82.4, 110.0, 196.0, 261.63, 440.0, 660.0, 987.8] {
                let mut live = LivePitch::new(rate);
                let got = points(&mut live, &saw(rate, hz, 0.5), 256);
                assert!(
                    (49..=51).contains(&got.len()),
                    "{rate}: {} points",
                    got.len()
                );
                let want = note_of_hz(hz);
                // The first points look at a window that is not full yet.
                assert_eq!(got[0], None);
                for (i, p) in got.iter().enumerate().skip(5) {
                    let p = p.unwrap_or_else(|| panic!("{hz} Hz at {rate}: no pitch at {i}"));
                    assert!(
                        (p - want).abs() < 0.03,
                        "{hz} Hz at {rate}: {p}, not {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_blocks_may_be_of_any_length() {
        let rate = 48_000;
        let signal = saw(rate, 196.0, 0.3);
        let whole = points(&mut LivePitch::new(rate), &signal, signal.len());
        for block in [1, 37, 64, 1024, 8192] {
            assert_eq!(
                points(&mut LivePitch::new(rate), &signal, block),
                whole,
                "{block}"
            );
        }
    }

    #[test]
    fn silence_noise_and_non_numbers_have_no_pitch() {
        let rate = 48_000;
        let mut live = LivePitch::new(rate);
        assert!(
            points(&mut live, &vec![0.0; 24_000], 480)
                .iter()
                .all(Option::is_none)
        );
        let mut s = 7u64;
        let noise: Vec<f32> = (0..24_000)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((s >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.6
            })
            .collect();
        assert!(points(&mut live, &noise, 480).iter().all(Option::is_none));
        let broken = vec![f32::NAN; 24_000];
        assert!(points(&mut live, &broken, 480).iter().all(Option::is_none));
    }

    #[test]
    fn a_new_note_is_followed_and_a_restart_forgets_the_old_one() {
        let rate = 48_000;
        let mut live = LivePitch::new(rate);
        let low = points(&mut live, &saw(rate, 220.0, 0.3), 480);
        assert!((low[29].unwrap() - 57.0).abs() < 0.03);
        // Within 50 ms of the change the newest window holds only the new note.
        let high = points(&mut live, &saw(rate, 330.0, 0.3), 480);
        assert!((high[5].unwrap() - note_of_hz(330.0)).abs() < 0.03);

        live.restart();
        let again = points(&mut live, &saw(rate, 440.0, 0.1), 480);
        assert_eq!(again[0], None, "the window starts empty again");
        assert!((again[9].unwrap() - 69.0).abs() < 0.03);
    }
}
