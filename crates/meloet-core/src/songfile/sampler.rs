//! Round 14 E4 in the song file (still version 7): a track's instrument
//! `{"kind": "sampler", "id": 41, "name": "ドラム", "audio": 12, "first": 0, "frames": 96000,
//! "keys": {"start": 0, "end": 96000, "loop": [12000, 36000], "root": 60, "attack": 2,
//! "decay": 300, "sustain": 100, "release": 300}}`, or with
//! `"slices": {"by": "onsets", "cuts": [0, 12000]}` in place of `keys`. `audio` is the id of a
//! file of the audio table; `loop` is left out when there is none. A meloet from before this
//! takes the track for the sine wave.
//!
//! One that does not read as a sound that can be played (no such file in the table, a piece
//! or values that do not fit) is the sine wave too.

use std::collections::HashMap;
use std::sync::Arc;

use meloet_model::{
    AudioSource, KeysForm, SamplerForm, SamplerId, SamplerRef, SliceBy, SlicesForm,
};
use serde::{Deserialize, Serialize};

use super::{Fields, kept_fields, kept_of, take_number, take_text, text};

pub(super) const KIND_SAMPLER: &str = "sampler";

#[derive(Serialize, Deserialize)]
struct KeysFile {
    start: u64,
    end: u64,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    looped: Option<[u64; 2]>,
    root: u8,
    attack: u32,
    decay: u32,
    sustain: u8,
    release: u32,
}

#[derive(Serialize, Deserialize)]
struct SlicesFile {
    by: String,
    cuts: Vec<u64>,
}

const BY_ONSETS: &str = "onsets";
const BY_BEATS: &str = "beats";

pub(super) fn sampler_fields(s: &SamplerRef) -> Fields {
    let mut fields = kept_fields(&s.kept);
    fields.insert("id".into(), s.id.0.into());
    fields.insert("name".into(), text(&s.name));
    fields.insert("audio".into(), s.audio.id.0.into());
    fields.insert("first".into(), s.first_frame.into());
    fields.insert("frames".into(), s.frames.into());
    let (name, form) = match &s.form {
        SamplerForm::Keys(k) => (
            "keys",
            serde_json::to_value(KeysFile {
                start: k.start,
                end: k.end,
                looped: k.looped.map(|(a, b)| [a, b]),
                root: k.root,
                attack: k.attack_ms,
                decay: k.decay_ms,
                sustain: k.sustain,
                release: k.release_ms,
            }),
        ),
        SamplerForm::Slices(c) => (
            "slices",
            serde_json::to_value(SlicesFile {
                by: match c.by {
                    SliceBy::Onsets => BY_ONSETS,
                    SliceBy::Beats => BY_BEATS,
                }
                .to_owned(),
                cuts: c.cuts.to_vec(),
            }),
        ),
    };
    fields.insert(name.into(), form.expect("numbers serialize"));
    fields
}

/// `None` for one that cannot be played.
pub(super) fn sampler_of(
    mut fields: Fields,
    audio: &HashMap<u32, Arc<AudioSource>>,
) -> Option<SamplerRef> {
    let id = take_number::<u32>(&mut fields, "id")?;
    let name = take_text(&mut fields, "name").unwrap_or_default();
    let source = audio
        .get(&take_number::<u32>(&mut fields, "audio")?)?
        .clone();
    let first_frame = take_number::<u64>(&mut fields, "first")?;
    let frames = take_number::<u64>(&mut fields, "frames")?;
    let form = match (fields.remove("keys"), fields.remove("slices")) {
        (Some(keys), None) => {
            let k: KeysFile = serde_json::from_value(keys).ok()?;
            SamplerForm::Keys(KeysForm {
                start: k.start,
                end: k.end,
                looped: k.looped.map(|[a, b]| (a, b)),
                root: k.root,
                attack_ms: k.attack,
                decay_ms: k.decay,
                sustain: k.sustain,
                release_ms: k.release,
            })
        }
        (None, Some(slices)) => {
            let c: SlicesFile = serde_json::from_value(slices).ok()?;
            SamplerForm::Slices(SlicesForm {
                by: match c.by.as_str() {
                    BY_ONSETS => SliceBy::Onsets,
                    BY_BEATS => SliceBy::Beats,
                    _ => return None,
                },
                cuts: c.cuts.into(),
            })
        }
        _ => return None,
    };
    let sound = SamplerRef {
        id: SamplerId(id),
        name: name.into(),
        audio: source,
        first_frame,
        frames,
        form,
        kept: kept_of(fields),
    };
    sound.is_valid().then_some(sound)
}

#[cfg(test)]
#[path = "sampler_tests.rs"]
mod tests;
