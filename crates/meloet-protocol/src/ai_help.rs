//! The AI help record (「AI の手伝いの記録」, spec 3;
//! docs/architecture.md 27-40). The song keeps who made what: every note, and the clips,
//! lyric lines, automation lanes, effects and single values of the mixer, the sounds and the
//! tempo. A change that comes through the AI link is marked as its; a change by the person at
//! the screen or the keyboard to what the AI link made is marked as both's, and the other way
//! round. The marks are in the song file and come back with undo.
//!
//! - A note's mark is the third byte after its key in the take binary (`TakeNote::made`,
//!   one of the `MADE_*`); the piano roll draws a small mark on the notes that are not
//!   `MADE_PERSON` while 「ピアノロールに印を出す」 is on (kept by the screen).
//! - `AppState::ai_help.record` is the record counted, while its box is open
//!   (`AiCommand::OpenAiRecord`, `CloseAiRecord`); `text` is the note on the use of AI.
//! - `AppState::ai_help.note_on_export`: 「AI の使い方の申告も書く」 of the export dialog
//!   (`AiCommand::SetAiNoteOnExport`). While on, every export of the dialog that ends well
//!   also writes `text` as a file beside what it wrote: 「曲名（AI の使い方）.txt」 beside
//!   one file, 「AI の使い方.txt」 in the folder of several. Kept while meloet runs.
//!
//! None of the commands is a step.

use serde::{Deserialize, Serialize};

use crate::EffectKind;

/// `TakeNote::made`: played or written by the person.
pub const MADE_PERSON: u8 = 0;
/// Written by the AI link, and as it left it.
pub const MADE_AI: u8 = 1;
/// Written by the AI link, then changed by the person.
pub const MADE_AI_EDITED: u8 = 2;
/// Made by the person, then changed by the AI link.
pub const MADE_PERSON_AI_EDITED: u8 = 3;

/// How many of something each made. The four add up to all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiCounts {
    pub person: u32,
    pub ai: u32,
    pub ai_edited: u32,
    pub person_ai_edited: u32,
}

/// A track's row of the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiRecordTrack {
    /// `TrackView::id`.
    pub track: u32,
    /// A vocal track: it has no notes, and its row tells of its clips.
    pub vocal: bool,
    /// The notes that show and sound: those of each clip's shown take that start inside the
    /// clip.
    pub notes: AiCounts,
    pub clips: AiCounts,
    /// The automation lanes.
    pub lanes: AiCounts,
}

/// What a group of single values is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AiValueKind {
    /// Faders.
    Volume,
    Pan,
    Send,
    /// The values of an effect that comes with meloet.
    Effect {
        effect: EffectKind,
    },
    /// The sounds of tracks.
    Instrument,
    Tempo,
    Meter,
}

/// The single values of one kind the AI link set: how many are as it left them, and how many
/// the person changed afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiValueGroup {
    pub kind: AiValueKind,
    pub ai: u32,
    pub ai_edited: u32,
}

/// `AiHelpView::record`: the record of the song as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiRecordView {
    /// In the order of the tracks.
    pub tracks: Vec<AiRecordTrack>,
    /// The notes of all tracks.
    pub notes: AiCounts,
    /// The clips of the vocal tracks.
    pub vocal_clips: AiCounts,
    /// The lyric lines.
    pub lyrics: AiCounts,
    /// The automation lanes, the master's too.
    pub lanes: AiCounts,
    /// The effects in the insert slots.
    pub effects: AiCounts,
    /// Only kinds with a value the AI link set.
    pub values: Vec<AiValueGroup>,
    /// The note on the use of AI, in the language of the screen, lines parted by "\n": what
    /// `AiHelpView::note_on_export` writes beside an export.
    pub text: String,
}

/// `AppState::ai_help`. Not part of the song.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiHelpView {
    /// 「AI の手伝いの記録」 while its box is open.
    pub record: Option<AiRecordView>,
    /// 「AI の使い方の申告も書く」.
    pub note_on_export: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AiCommand, Command};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + for<'de> serde::Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes() {
        both_ways(
            Command::Ai(AiCommand::OpenAiRecord),
            json!({"type": "openAiRecord"}),
        );
        both_ways(
            Command::Ai(AiCommand::CloseAiRecord),
            json!({"type": "closeAiRecord"}),
        );
        both_ways(
            Command::Ai(AiCommand::SetAiNoteOnExport { on: true }),
            json!({"type": "setAiNoteOnExport", "on": true}),
        );
        let counts = AiCounts {
            person: 60,
            ai: 24,
            ai_edited: 12,
            person_ai_edited: 0,
        };
        both_ways(
            AiRecordView {
                tracks: vec![AiRecordTrack {
                    track: 3,
                    vocal: false,
                    notes: counts,
                    clips: AiCounts::default(),
                    lanes: AiCounts::default(),
                }],
                notes: counts,
                values: vec![
                    AiValueGroup {
                        kind: AiValueKind::Effect {
                            effect: EffectKind::Compressor,
                        },
                        ai: 2,
                        ai_edited: 0,
                    },
                    AiValueGroup {
                        kind: AiValueKind::Send,
                        ai: 1,
                        ai_edited: 1,
                    },
                ],
                text: "a\nb".into(),
                ..AiRecordView::default()
            },
            json!({
                "tracks": [{
                    "track": 3,
                    "vocal": false,
                    "notes": {"person": 60, "ai": 24, "aiEdited": 12, "personAiEdited": 0},
                    "clips": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                    "lanes": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                }],
                "notes": {"person": 60, "ai": 24, "aiEdited": 12, "personAiEdited": 0},
                "vocalClips": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                "lyrics": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                "lanes": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                "effects": {"person": 0, "ai": 0, "aiEdited": 0, "personAiEdited": 0},
                "values": [
                    {"kind": {"kind": "effect", "effect": "compressor"}, "ai": 2, "aiEdited": 0},
                    {"kind": {"kind": "send"}, "ai": 1, "aiEdited": 1},
                ],
                "text": "a\nb",
            }),
        );
    }

    #[test]
    fn a_notes_mark_is_a_spare_byte_of_the_take_binary() {
        use crate::{TAKE_HEADER_LEN, TakeNote, TakeNotes};
        let take = TakeNotes {
            id: 7,
            length: 1920,
            notes: vec![
                TakeNote {
                    start: 0,
                    length: 240,
                    key: 60,
                    velocity: 100,
                    from: None,
                    made: MADE_PERSON,
                },
                TakeNote {
                    start: 480,
                    length: 240,
                    key: 64,
                    velocity: 90,
                    from: None,
                    made: MADE_AI_EDITED,
                },
            ],
            ..TakeNotes::default()
        };
        let bytes = take.encode();
        assert_eq!(bytes[TAKE_HEADER_LEN + 10], 0);
        assert_eq!(bytes[TAKE_HEADER_LEN + 16 + 10], MADE_AI_EDITED);
        assert_eq!(bytes[TAKE_HEADER_LEN + 16 + 11], 0);
        assert_eq!(TakeNotes::decode(&bytes).unwrap(), take);
    }

    /// Writes `ui/src/bridge/generated/r14n7.ts`: the marks of a note.
    #[test]
    fn export_made_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14n7.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** Who made a note (`TakeNotes.mades`): the person; the AI link; the AI link, then changed by the person; the person, then changed by the AI link. */\n\
                 export const MADE_PERSON = {MADE_PERSON};\n\
                 export const MADE_AI = {MADE_AI};\n\
                 export const MADE_AI_EDITED = {MADE_AI_EDITED};\n\
                 export const MADE_PERSON_AI_EDITED = {MADE_PERSON_AI_EDITED};\n",
            ),
        )
        .unwrap();
    }
}
