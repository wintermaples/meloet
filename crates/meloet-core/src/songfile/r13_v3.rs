//! Round 13 V3 in the song file (still version 7), each left out at its default:
//!
//! - vocal track `"voice": {"preset": "clear", "strength": 60}`: 「声の音」 and 「強さ」 in
//!   percent. Left out for 「なし」.
//! - insert `"voice": true`: a voice preset put the insert there (`Insert::voice`).
//!
//! A preset this meloet does not know, or a `voice` on a keys track, reads as 「なし」 (the
//! marked inserts stay, and the next preset chosen replaces them); a strength that is missing
//! or not understood reads as 60, one past 100 as 100.

use meloet_model::voice::{STRENGTH_DEFAULT, STRENGTH_MAX, VoiceChoice, VoicePreset};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct VoiceFile {
    preset: String,
    #[serde(default, deserialize_with = "super::or_default")]
    strength: Option<u64>,
}

pub(super) fn voice_file(voice: Option<VoiceChoice>) -> Option<VoiceFile> {
    voice.map(|c| VoiceFile {
        preset: c.preset.name().to_owned(),
        strength: Some(u64::from(c.strength)),
    })
}

pub(super) fn voice_of(file: Option<VoiceFile>, vocal: bool) -> Option<VoiceChoice> {
    let file = file.filter(|_| vocal)?;
    Some(VoiceChoice {
        preset: VoicePreset::from_name(&file.preset)?,
        strength: file
            .strength
            .map_or(STRENGTH_DEFAULT, |s| s.min(u64::from(STRENGTH_MAX)) as u8),
    })
}
