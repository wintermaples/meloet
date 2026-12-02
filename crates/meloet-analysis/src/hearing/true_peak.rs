//! 「音の大きさ」: the true peak of what an export writes (spec 3; docs/architecture.md 25).

use ebur128::{EbuR128, Mode};

/// The true peak of interleaved stereo, as ITU-R BS.1770-4 Annex 2 finds it (4× oversampled
/// below 96 kHz), of the louder channel.
pub struct TruePeak {
    meter: EbuR128,
}

impl TruePeak {
    /// `None` at a rate the meter does not take.
    pub fn new(rate: u32) -> Option<TruePeak> {
        let meter = EbuR128::new(2, rate, Mode::TRUE_PEAK).ok()?;
        Some(TruePeak { meter })
    }

    /// ebur128 sets flush-to-zero in MXCSR while it filters and puts it back afterwards. Not
    /// inlined, so that no float work of the export's engine can be moved into that stretch.
    #[inline(never)]
    pub fn feed(&mut self, samples: &[f32]) {
        let samples = &samples[..samples.len() & !1];
        if samples.iter().all(|s| s.is_finite()) {
            let _ = self.meter.add_frames_f32(samples);
        } else {
            // One bad sample would stay in the filter for good.
            let finite: Vec<f32> = (samples.iter())
                .map(|s| if s.is_finite() { *s } else { 0.0 })
                .collect();
            let _ = self.meter.add_frames_f32(&finite);
        }
    }

    /// In dBTP; `None`: silence.
    pub fn db(&self) -> Option<f32> {
        let peak = (0..2)
            .filter_map(|c| self.meter.true_peak(c).ok())
            .fold(0.0f64, f64::max);
        (peak > 0.0).then(|| (20.0 * peak.log10()) as f32)
    }
}

#[cfg(test)]
mod tests;
