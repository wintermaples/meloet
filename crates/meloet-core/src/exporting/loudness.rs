//! 「音の大きさ」: the one gain that brings a file to the loudness the publishing sites play at
//! (spec 3; docs/architecture.md 25). The loudness itself is
//! [`meloet_analysis::hearing::Listener`]'s, the true peak
//! [`meloet_analysis::hearing::TruePeak`]'s.

use meloet_protocol::{
    EXPORT_MATCH_LUFS, EXPORT_MATCH_QUIETEST_LUFS, EXPORT_MATCH_TRUE_PEAK_DB, ExportLoudnessResult,
};

/// What 「公開先に合わせる」 does to a file of this loudness (LUFS, the range without the tail)
/// and true peak (dBTP, the tail counted): the gain to [`EXPORT_MATCH_LUFS`], or less, so
/// that the true peak stays at [`EXPORT_MATCH_TRUE_PEAK_DB`]; it turns down too. `None`: the
/// loudness is not measured, or is below [`EXPORT_MATCH_QUIETEST_LUFS`].
pub(crate) fn match_gain(
    lufs: Option<f32>,
    true_peak_db: Option<f32>,
) -> Option<ExportLoudnessResult> {
    let lufs = lufs.filter(|l| l.is_finite() && *l >= EXPORT_MATCH_QUIETEST_LUFS)?;
    let wanted = EXPORT_MATCH_LUFS - lufs;
    let room = (true_peak_db.filter(|p| p.is_finite()))
        .map_or(f32::INFINITY, |p| EXPORT_MATCH_TRUE_PEAK_DB - p);
    let gain_db = wanted.min(room);
    Some(ExportLoudnessResult {
        gain_db,
        limited: wanted > room,
        lufs: lufs + gain_db,
    })
}

/// The factor of a gain in dB.
pub(crate) fn factor(gain_db: f32) -> f32 {
    10f64.powf(f64::from(gain_db) / 20.0) as f32
}

#[cfg(test)]
mod tests;
