//! Grooves (spec 3; docs/architecture.md 27-23).
//!
//! The quantize panel's 「型」 (`PianoRollView::grooves`, `NotesCommand::SetGroove`) says what the
//! next `NotesCommand::Quantize` pulls the notes toward in place of the grid: a groove built into
//! meloet, one taken out of a clip and kept in the song (`NotesCommand::ExtractGroove`,
//! `NotesCommand::DeleteGroove`), or the sounds of the track marked 「ノリの親」
//! (`NotesCommand::SetGrooveParent`). A groove is in ticks per grid cell, so it means the same at
//! any tempo.

use serde::{Deserialize, Serialize};

/// A song keeps at most this many grooves.
pub const GROOVES_MAX: usize = 32;

/// What 「型」 is set to.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GrooveChoice {
    /// 「なし」: the grid and the swing.
    #[default]
    Grid,
    /// One of `GroovesView::builtin`.
    Builtin { id: String },
    /// One of `GroovesView::stored`, by `GrooveView::id`.
    Stored { id: u32 },
    /// The track marked 「ノリの親」: a note goes to the nearest sound of that track within
    /// half a step of the grid, else to the grid.
    Parent,
}

/// A groove kept in the song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GrooveView {
    pub id: u32,
    pub name: String,
}

/// The grooves as the quantize panel shows them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GroovesView {
    /// What the next `NotesCommand::Quantize` uses. A kept groove that is gone shows as `Grid`.
    pub choice: GrooveChoice,
    /// 「強さも寄せる」: with a built-in or a kept groove, the velocities go toward it too.
    pub velocity: bool,
    /// The ids of the built-in grooves, in the order of the list; the screen has their names.
    pub builtin: Vec<String>,
    /// In the order they were taken.
    pub stored: Vec<GrooveView>,
    /// `TrackView::id` of the track marked 「ノリの親」.
    pub parent: Option<u32>,
}

/// Why `NotesCommand::ExtractGroove` kept nothing (`StatusMessage::GrooveNotTaken`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum GrooveRefused {
    /// The clip has no note, or no sound was found in its audio.
    NoHits,
    /// The song keeps `GROOVES_MAX` already.
    Full,
    /// The clip's audio could not be read.
    Unreadable,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, NotesCommand, StatusMessage, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Notes(NotesCommand::SetGroove {
                choice: GrooveChoice::Builtin {
                    id: "swing16".into(),
                },
                velocity: true,
            }),
            json!({
                "type": "setGroove", "choice": {"kind": "builtin", "id": "swing16"},
                "velocity": true,
            }),
        );
        both_ways(
            Command::Notes(NotesCommand::SetGroove {
                choice: GrooveChoice::Parent,
                velocity: false,
            }),
            json!({"type": "setGroove", "choice": {"kind": "parent"}, "velocity": false}),
        );
        both_ways(
            Command::Notes(NotesCommand::ExtractGroove { clip: 7 }),
            json!({"type": "extractGroove", "clip": 7}),
        );
        both_ways(
            Command::Notes(NotesCommand::DeleteGroove { id: 31 }),
            json!({"type": "deleteGroove", "id": 31}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetGrooveParent { track: Some(2) }),
            json!({"type": "setGrooveParent", "track": 2}),
        );
        both_ways(
            Command::Notes(NotesCommand::SetGrooveParent { track: None }),
            json!({"type": "setGrooveParent", "track": null}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            GroovesView {
                choice: GrooveChoice::Stored { id: 31 },
                velocity: false,
                builtin: vec!["swing16".into()],
                stored: vec![GrooveView {
                    id: 31,
                    name: "ドラム".into(),
                }],
                parent: Some(2),
            },
            json!({
                "choice": {"kind": "stored", "id": 31}, "velocity": false,
                "builtin": ["swing16"], "stored": [{"id": 31, "name": "ドラム"}], "parent": 2,
            }),
        );
        both_ways(GrooveChoice::Grid, json!({"kind": "grid"}));
    }

    #[test]
    fn the_notices_and_the_step_names() {
        both_ways(
            StatusMessage::GrooveTaken {
                name: "ドラム".into(),
            },
            json!({"id": "grooveTaken", "name": "ドラム"}),
        );
        both_ways(
            StatusMessage::GrooveNotTaken {
                why: GrooveRefused::NoHits,
            },
            json!({"id": "grooveNotTaken", "why": "noHits"}),
        );
        both_ways(StepName::ExtractGroove, json!({"kind": "extractGroove"}));
        both_ways(StepName::DeleteGroove, json!({"kind": "deleteGroove"}));
        both_ways(
            StepName::SetGrooveParent { on: true },
            json!({"kind": "setGrooveParent", "on": true}),
        );
    }
}
