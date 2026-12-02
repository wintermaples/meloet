//! The knobs of a built-in sound in the song file (still version 7): track `"knobs":
//! {"brightness": 62.5, "attack": 50, "release": 50, "vibrato": 0}`, percent; a knob left
//! out is at its default, and so is one not understood. Left out when all are at their
//! defaults; a meloet of version 7 that does not know it skips it.

use meloet_model::{SoundKnob, SoundKnobs};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct KnobsFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brightness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vibrato: Option<f32>,
}

pub(super) fn knobs_file(knobs: &SoundKnobs) -> Option<KnobsFile> {
    let at = |knob: SoundKnob| Some(knobs.get(knob));
    (!knobs.is_default()).then(|| KnobsFile {
        brightness: at(SoundKnob::Brightness),
        attack: at(SoundKnob::Attack),
        release: at(SoundKnob::Release),
        vibrato: at(SoundKnob::Vibrato),
    })
}

/// A value out of 0..=100 is put at the nearer end.
pub(super) fn knobs_of(file: Option<KnobsFile>) -> SoundKnobs {
    let Some(f) = file else {
        return SoundKnobs::default();
    };
    [
        (SoundKnob::Brightness, f.brightness),
        (SoundKnob::Attack, f.attack),
        (SoundKnob::Release, f.release),
        (SoundKnob::Vibrato, f.vibrato),
    ]
    .into_iter()
    .fold(SoundKnobs::default(), |knobs, (knob, value)| {
        value.and_then(|v| knobs.with(knob, v)).unwrap_or(knobs)
    })
}
