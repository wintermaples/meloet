//! Sounds made of the song's own audio (「音を切って鍵盤で鳴らす」;
//! docs/architecture.md 27-12).
//!
//! A sound is a piece of an audio file of the song (a vocal clip's, or a file brought in for
//! it) played on every key at the pitch of the key (`SamplerFormView::Keys`), or cut into
//! slices, one on each key from `FIRST_SLICE_KEY` up (`SamplerFormView::Slices`), which the
//! drum piano roll shows as its rows (`TrackView::drum_keys`, top row first). It is the
//! instrument of a keys track (`SoundView::Sampler`), and the shelf lists the song's sounds
//! (`ShelfView::samplers`). Frames are of the file at its own rate, from the piece's start.

use serde::{Deserialize, Serialize};

/// The most slices a sound has (`meloet_model::sampler::MAX_SLICES`).
pub const MAX_SLICES: u32 = 64;
/// The key of the first slice (C1); the others go up from it.
pub const FIRST_SLICE_KEY: u8 = 36;
/// The most of a file a sound is made of, in seconds; the rest is left out.
pub const SAMPLER_MAX_SECONDS: u32 = 60;
/// The longest attack, decay and release, in ms.
pub const MAX_ENVELOPE_MS: u32 = 10_000;

/// How a sound is laid out: what 「音色にする ▸」 and 「並べ方」 choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SamplerLayout {
    /// 「鍵盤に並べる」: one sound on every key, its pitch following the key.
    Keys,
    /// 「音の頭で切る」: a slice at each onset.
    Onsets,
    /// 「拍で切る」: a slice at each beat of the audio's tempo (the tempo its onsets
    /// suggest, of "twice as fast" and "half as fast" the one nearer the song's tempo).
    /// Where the onsets keep no beat, the cuts are at the onsets
    /// (`StatusMessage::SamplerNoBeat`).
    Beats,
}

/// The values of a sound on every key, as `ShelfCommand::SetSamplerKeys` takes them back. Values
/// that do not fit are brought inside the piece (the start before the end, the loop between
/// them, each at least 64 frames).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SamplerKeysView {
    /// 「はじめ」 and 「おわり」: what a key plays.
    pub start: u64,
    pub end: u64,
    /// 「ループ」: `[start, end]` played over and over while the key is held, or none.
    pub looped: Option<[u64; 2]>,
    /// 「もとの高さ」: the key that plays the sound at its own pitch.
    pub root: u8,
    pub attack_ms: u32,
    /// From the top to the sustain level.
    pub decay_ms: u32,
    /// The level held while the key is down, 0 to 100 percent.
    pub sustain: u8,
    /// From the sustain level to silence.
    pub release_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SamplerFormView {
    Keys(SamplerKeysView),
    /// `by` is `onsets` or `beats`. Slice i plays `cuts[i]` to `cuts[i + 1]` (the last one to
    /// the end of the piece) whole, on key `FIRST_SLICE_KEY + i`, at its own pitch.
    Slices {
        by: SamplerLayout,
        cuts: Vec<u64>,
    },
}

/// A sound of the song's audio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SamplerView {
    /// The sound's id: tracks with the same id play one sound, and a change of it changes
    /// every one of them (`SoundRef::Sampler`).
    pub id: u32,
    /// The clip's or the file's name.
    pub name: String,
    /// The file's id in the audio table (`AudioClipView::audio`, `MissingAudioView`).
    pub audio: u32,
    /// The piece's length and the file's rate and channels: 「1.52 秒」 and the times of the
    /// panel are worked out from them.
    pub frames: u64,
    pub sample_rate: u32,
    pub channels: u8,
    pub form: SamplerFormView,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, ShelfCommand, SoundName, SoundRef, SoundView, StatusMessage, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    fn keys() -> SamplerKeysView {
        SamplerKeysView {
            start: 0,
            end: 48_000,
            looped: Some([12_000, 36_000]),
            root: 60,
            attack_ms: 2,
            decay_ms: 300,
            sustain: 80,
            release_ms: 300,
        }
    }

    #[test]
    fn the_views() {
        both_ways(
            SamplerView {
                id: 41,
                name: "ドラム".into(),
                audio: 12,
                frames: 96_000,
                sample_rate: 48_000,
                channels: 2,
                form: SamplerFormView::Slices {
                    by: SamplerLayout::Onsets,
                    cuts: vec![0, 12_000, 24_000],
                },
            },
            json!({"id": 41, "name": "ドラム", "audio": 12, "frames": 96000,
                   "sampleRate": 48000, "channels": 2,
                   "form": {"kind": "slices", "by": "onsets", "cuts": [0, 12000, 24000]}}),
        );
        both_ways(
            SamplerFormView::Keys(keys()),
            json!({"kind": "keys", "start": 0, "end": 48000, "looped": [12000, 36000],
                   "root": 60, "attackMs": 2, "decayMs": 300, "sustain": 80,
                   "releaseMs": 300}),
        );
        both_ways(
            SoundView::Sampler(SamplerView {
                id: 41,
                name: "声".into(),
                audio: 12,
                frames: 100,
                sample_rate: 44_100,
                channels: 1,
                form: SamplerFormView::Keys(SamplerKeysView {
                    looped: None,
                    ..keys()
                }),
            }),
            json!({"kind": "sampler", "id": 41, "name": "声", "audio": 12, "frames": 100,
                   "sampleRate": 44100, "channels": 1,
                   "form": {"kind": "keys", "start": 0, "end": 48000, "looped": null,
                            "root": 60, "attackMs": 2, "decayMs": 300, "sustain": 80,
                            "releaseMs": 300}}),
        );
        both_ways(
            SoundRef::Sampler { id: 41 },
            json!({"kind": "sampler", "id": 41}),
        );
        both_ways(
            SoundName::Sampler { name: "声".into() },
            json!({"kind": "sampler", "name": "声"}),
        );
        both_ways(SamplerLayout::Beats, json!("beats"));
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Shelf(ShelfCommand::MakeSampler {
                clip: 31,
                layout: SamplerLayout::Onsets,
            }),
            json!({"type": "makeSampler", "clip": 31, "layout": "onsets"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::MakeSamplerFromFile {
                layout: SamplerLayout::Keys,
            }),
            json!({"type": "makeSamplerFromFile", "layout": "keys"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::SetSamplerLayout {
                track: 3,
                layout: SamplerLayout::Beats,
            }),
            json!({"type": "setSamplerLayout", "track": 3, "layout": "beats"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::SetSamplerKeys {
                track: 3,
                keys: keys(),
            }),
            json!({"type": "setSamplerKeys", "track": 3, "keys": {"start": 0, "end": 48000,
                   "looped": [12000, 36000], "root": 60, "attackMs": 2, "decayMs": 300,
                   "sustain": 80, "releaseMs": 300}}),
        );
        both_ways(
            StatusMessage::SamplerUnreadable {
                name: "ドラム".into(),
            },
            json!({"id": "samplerUnreadable", "name": "ドラム"}),
        );
        both_ways(StatusMessage::SamplerNoBeat, json!({"id": "samplerNoBeat"}));
    }

    /// Writes `ui/src/bridge/generated/sampler.ts`: the numbers of E4.
    #[test]
    fn export_sampler_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("sampler.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** Sounds of the song's audio: the key of the first slice, the most slices, the most \
                 seconds of a file, the longest envelope time in ms. */\n\
                 export const FIRST_SLICE_KEY = {FIRST_SLICE_KEY};\n\
                 export const MAX_SLICES = {MAX_SLICES};\n\
                 export const SAMPLER_MAX_SECONDS = {SAMPLER_MAX_SECONDS};\n\
                 export const MAX_ENVELOPE_MS = {MAX_ENVELOPE_MS};\n",
            ),
        )
        .unwrap();
    }

    #[test]
    fn the_steps_and_the_numbers() {
        for (name, kind) in [
            (StepName::MakeSampler, "makeSampler"),
            (StepName::SetSampler, "setSampler"),
        ] {
            both_ways(name.clone(), json!({ "kind": kind }));
            assert!(StepName::every_kind().contains(&name));
        }
        use meloet_model::sampler as m;
        assert_eq!(MAX_SLICES as usize, m::MAX_SLICES);
        assert_eq!(FIRST_SLICE_KEY, m::FIRST_SLICE_KEY);
        assert_eq!(u64::from(SAMPLER_MAX_SECONDS), m::SAMPLER_MAX_SECONDS);
        assert_eq!(MAX_ENVELOPE_MS, m::MAX_ENVELOPE_MS);
    }
}
