//! 「音程を寄せる」 of a vocal clip in the song file (still version 7): vocal clip `"shape":
//! {…, "tune": {"root": 9, "mode": "minor", "strength": 60}}`. Left out when there is none;
//! a tune not understood reads as none.

use meloet_model::{TUNE_STRENGTH_MAX, Tune};
use serde::{Deserialize, Serialize};

use super::{ScaleModeFile, scale_mode_file, scale_mode_of};

#[derive(Serialize, Deserialize)]
pub(super) struct TuneFile {
    root: u8,
    mode: ScaleModeFile,
    strength: u8,
}

pub(super) fn tune_file(tune: Option<Tune>) -> Option<TuneFile> {
    tune.map(|t| TuneFile {
        root: t.root,
        mode: scale_mode_file(t.mode),
        strength: t.strength,
    })
}

/// `None` (strength 0) for a tune out of range.
pub(super) fn tune_of(file: Option<&TuneFile>) -> Option<Tune> {
    let f = file?;
    let tune = Tune {
        root: f.root,
        mode: scale_mode_of(&f.mode),
        strength: f.strength.min(TUNE_STRENGTH_MAX),
    };
    tune.is_valid().then_some(tune)
}
