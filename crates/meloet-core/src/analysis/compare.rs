//! Round 14 M11 「聞きくらべ」: the loudness of what goes into the insert slot being compared and
//! of what comes out of its effect, over the same frames, by ITU-R BS.1770-4 through `ebur128`
//! (as the finishing meters, M3): integrated and gated, from when the slot last changed (the
//! compare ring carries another number then). The difference is read once both have had
//! [`COMPARE_MEASURE_S`] of sound over the gates; silence is under the absolute gate and counts
//! for nothing, so a pause neither moves the number nor brings it sooner.
//!
//! The blocks are kept one by one, not in the 1000 steps of 0.1 LU of `Mode::HISTOGRAM` (the two
//! would each be off by up to 0.05 LU, and their difference is shown to 0.1 dB). So that they
//! do not grow without end, the measurement starts again after [`MOST_BLOCKS`].

use ebur128::{EbuR128, Mode};
use meloet_engine::ANALYSIS_RING_FRAMES;
use meloet_protocol::COMPARE_MEASURE_S;

/// Gating blocks are 400 ms long and one starts every 100 ms.
const BLOCKS_PER_S: u64 = 10;

/// 8 minutes of sound: under the room ebur128 makes for the blocks at first (5000).
const MOST_BLOCKS: u64 = 4800;

pub struct CompareMeter {
    input: EbuR128,
    output: EbuR128,
    rate: u32,
    /// Left in, right in, left out, right out of a piece, apart. Made with room for a ring.
    sides: [Vec<f32>; 4],
}

impl CompareMeter {
    /// `None` at a rate the meters do not take.
    pub fn new(rate: u32) -> Option<CompareMeter> {
        let mode = Mode::I;
        Some(CompareMeter {
            input: EbuR128::new(2, rate, mode).ok()?,
            output: EbuR128::new(2, rate, mode).ok()?,
            rate,
            sides: std::array::from_fn(|_| Vec::with_capacity(ANALYSIS_RING_FRAMES)),
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn restart(&mut self) {
        self.input.reset();
        self.output.reset();
    }

    /// Frames of the compare ring, in order. Not inlined, as `Loudness::feed`: ebur128 sets
    /// flush-to-zero while it filters.
    #[inline(never)]
    pub fn feed(&mut self, frames: &[[f32; 4]]) {
        for side in &mut self.sides {
            side.clear();
        }
        for frame in frames {
            for (side, sample) in self.sides.iter_mut().zip(frame) {
                side.push(*sample);
            }
        }
        let [in_l, in_r, out_l, out_r] = &self.sides;
        let _ = self.input.add_frames_planar_f32(&[in_l, in_r]);
        let _ = self.output.add_frames_planar_f32(&[out_l, out_r]);
        if blocks(&self.input).max(blocks(&self.output)) >= MOST_BLOCKS {
            self.restart();
        }
    }

    /// How many dB louder what comes out is than what goes in; `None` until both have had
    /// [`COMPARE_MEASURE_S`] of sound over the gates.
    pub fn louder_db(&self) -> Option<f64> {
        let enough = |meter: &EbuR128| blocks(meter) >= u64::from(COMPARE_MEASURE_S) * BLOCKS_PER_S;
        if !enough(&self.input) || !enough(&self.output) {
            return None;
        }
        let into = self.input.loudness_global().ok()?;
        let out = self.output.loudness_global().ok()?;
        (into.is_finite() && out.is_finite()).then_some(out - into)
    }
}

/// The gating blocks that count.
fn blocks(meter: &EbuR128) -> u64 {
    meter.gating_block_count_and_energy().map_or(0, |(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// `seconds` of a 1 kHz tone at `into` going in and `out` coming out (amplitudes).
    fn tone(meter: &mut CompareMeter, seconds: f64, into: f32, out: f32) {
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut piece = Vec::with_capacity(480);
        for n in 0..frames {
            let s = (n as f32 * std::f32::consts::TAU * 1000.0 / RATE as f32).sin();
            piece.push([s * into, s * into, s * out, s * out]);
            if piece.len() == 480 {
                meter.feed(&piece);
                piece.clear();
            }
        }
        meter.feed(&piece);
    }

    #[test]
    fn the_difference_comes_after_3_s_of_sound_and_silence_counts_for_nothing() {
        let mut meter = CompareMeter::new(RATE).expect("48 kHz");
        // Out twice as loud as in: +6.02 dB.
        tone(&mut meter, 2.0, 0.1, 0.2);
        assert_eq!(meter.louder_db(), None, "2 s is not enough");
        // Silence does not bring it sooner.
        tone(&mut meter, 5.0, 0.0, 0.0);
        assert_eq!(meter.louder_db(), None);
        tone(&mut meter, 1.5, 0.1, 0.2);
        let db = meter.louder_db().expect("3.5 s of sound");
        assert!((db - 6.0206).abs() < 0.001, "{db}");
        // Nor does it move the number (only the blocks across the edge of the sound count).
        tone(&mut meter, 3.0, 0.0, 0.0);
        let after = meter.louder_db().expect("still measured");
        assert!((after - db).abs() < 0.01, "{after} after {db}");

        // Measured anew: a quieter out.
        meter.restart();
        assert_eq!(meter.louder_db(), None);
        tone(&mut meter, 4.0, 0.2, 0.1);
        let db = meter.louder_db().expect("4 s");
        assert!((db + 6.0206).abs() < 0.001, "{db}");

        // After 8 minutes of sound, measured anew.
        tone(&mut meter, 470.0, 0.2, 0.1);
        assert!(meter.louder_db().is_some());
        tone(&mut meter, 7.5, 0.2, 0.1);
        assert_eq!(meter.louder_db(), None);
    }

    #[test]
    fn an_effect_that_silences_what_it_is_given_is_not_measured() {
        let mut meter = CompareMeter::new(RATE).expect("48 kHz");
        tone(&mut meter, 5.0, 0.1, 0.0);
        assert_eq!(meter.louder_db(), None);
    }
}
