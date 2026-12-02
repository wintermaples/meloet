//! The volume line of a vocal clip in the song file (round 14, R5): `clips[i].level` as
//! `[[tick, centi-dB], …]`, ticks from the clip's start. Left out for a clip without a
//! line, so the file stays version 7; a meloet from before this drops the line when it
//! saves.

use meloet_model::song::Clip;
use meloet_model::{ClipGain, ClipLevel, LevelPoint, level_is_valid};

pub(super) fn level_file(clip: &Clip) -> Option<Vec<(u64, i32)>> {
    let points = clip.level.points();
    (!points.is_empty()).then(|| points.iter().map(|p| (p.tick, p.gain.centi())).collect())
}

/// The line of a clip `length` long. None when it is not one: on a keys clip, a gain out of
/// the range, ticks out of order or past the clip.
pub(super) fn level_of(file: Option<Vec<(u64, i32)>>, vocal: bool, length: u64) -> ClipLevel {
    let Some(file) = file.filter(|_| vocal) else {
        return ClipLevel::NONE;
    };
    let points: Option<Vec<LevelPoint>> = (file.into_iter())
        .map(|(tick, centi)| {
            Some(LevelPoint {
                tick,
                gain: ClipGain::from_centi(centi)?,
            })
        })
        .collect();
    match points.filter(|p| level_is_valid(p, length)) {
        Some(points) => ClipLevel::new(points),
        None => ClipLevel::NONE,
    }
}
