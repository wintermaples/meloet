//! Macros made from the history (docs/architecture.md 27-29): steps picked in
//! the history band, kept under a name on the PC (`macros.json` next to the settings), and
//! done again to what is selected then. Core keeps, beside each step an intent of the screen
//! made, that intent; a macro is the list of them without the ids they named. Keeping and
//! deleting one is no step; running one is one step.

use serde::{Deserialize, Serialize};

/// The name of a macro: at most this many characters.
pub const MACRO_NAME_MAX: usize = 40;

/// How many steps a macro holds at most.
pub const MACRO_STEPS_MAX: usize = 32;

/// Why a step of the history cannot be part of a macro (`HistoryRow::no_macro`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MacroNo {
    /// Core has no intent for it: it was recorded, made by the AI link, by a plugin's
    /// window, by a macro, by work that ended later (a file read, a sound baked), or before
    /// the song was opened.
    NoRecord,
    /// Its intent names a place or a thing of this song (a tick, a marker, a pasted
    /// clipboard), so it cannot be done to another selection.
    OnlyHere,
}

/// What a macro is done to, which has to be there when it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MacroOn {
    /// The selected notes of the take the piano roll shows.
    Notes,
    /// The selected clips.
    Clips,
    /// The selected track (also its strip of the mixer).
    Track,
}

/// `LibraryView::macros`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MacrosView {
    /// In the order they were kept. No two have the same name.
    pub list: Vec<MacroView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MacroView {
    /// Commands name it by this.
    pub name: String,
    /// How many steps it holds.
    pub steps: u32,
    /// What it is done to, each once, in the order of `MacroOn`. Empty: nothing needs to be
    /// selected.
    pub needs: Vec<MacroOn>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, HistoryRow, SongCommand, StatusMessage, StepName, StepWhat};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Song(SongCommand::KeepMacro {
                steps: vec![12, 14],
                name: "上に重ねて弱く".into(),
            }),
            json!({"type": "keepMacro", "steps": [12, 14], "name": "上に重ねて弱く"}),
        );
        both_ways(
            Command::Song(SongCommand::RunMacro {
                name: "上に重ねて弱く".into(),
            }),
            json!({"type": "runMacro", "name": "上に重ねて弱く"}),
        );
        both_ways(
            Command::Song(SongCommand::DeleteMacro { name: "a".into() }),
            json!({"type": "deleteMacro", "name": "a"}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            MacrosView {
                list: vec![MacroView {
                    name: "歌の下ごしらえ".into(),
                    steps: 3,
                    needs: vec![MacroOn::Track],
                }],
            },
            json!({"list": [{"name": "歌の下ごしらえ", "steps": 3, "needs": ["track"]}]}),
        );
        both_ways(MacroOn::Notes, json!("notes"));
        both_ways(MacroOn::Clips, json!("clips"));
    }

    #[test]
    fn a_row_says_why_it_cannot_be_part_of_a_macro_only_when_it_cannot() {
        let row = HistoryRow {
            index: 2,
            step: 7,
            name: StepName::Record,
            what: StepWhat::None,
            place: None,
            no_macro: Some(MacroNo::NoRecord),
        };
        both_ways(
            row.clone(),
            json!({"index": 2, "step": 7, "name": {"kind": "record"}, "what": {"kind": "none"},
                   "place": null, "noMacro": "noRecord"}),
        );
        let usable = HistoryRow {
            no_macro: None,
            ..row
        };
        let json = json!({"index": 2, "step": 7, "name": {"kind": "record"},
                          "what": {"kind": "none"}, "place": null});
        both_ways(usable, json);
        both_ways(MacroNo::OnlyHere, json!("onlyHere"));
    }

    #[test]
    fn the_notices_and_the_step_name() {
        both_ways(
            StatusMessage::MacroKept {
                name: "a".into(),
                steps: 2,
            },
            json!({"id": "macroKept", "name": "a", "steps": 2}),
        );
        both_ways(
            StatusMessage::MacroNotKept { reason: None },
            json!({"id": "macroNotKept", "reason": null}),
        );
        both_ways(
            StatusMessage::MacroNotKept {
                reason: Some(MacroNo::OnlyHere),
            },
            json!({"id": "macroNotKept", "reason": "onlyHere"}),
        );
        both_ways(
            StatusMessage::MacroNameTaken { name: "a".into() },
            json!({"id": "macroNameTaken", "name": "a"}),
        );
        both_ways(
            StatusMessage::MacroRan {
                name: "a".into(),
                steps: 3,
                done: 2,
            },
            json!({"id": "macroRan", "name": "a", "steps": 3, "done": 2}),
        );
        both_ways(
            StatusMessage::MacroNeeds {
                name: "a".into(),
                on: MacroOn::Notes,
            },
            json!({"id": "macroNeeds", "name": "a", "on": "notes"}),
        );
        both_ways(
            StatusMessage::MacroStopped {
                name: "a".into(),
                at: 2,
                steps: 3,
            },
            json!({"id": "macroStopped", "name": "a", "at": 2, "steps": 3}),
        );
        both_ways(
            StepName::RunMacro {
                name: "a".into(),
                count: 3,
            },
            json!({"kind": "runMacro", "name": "a", "count": 3}),
        );
        let all = StepName::every_kind();
        assert!(all.iter().any(|n| matches!(n, StepName::RunMacro { .. })));
        both_ways(
            StatusMessage::MacroDidNothing {
                name: "a".into(),
                steps: 3,
            },
            json!({"id": "macroDidNothing", "name": "a", "steps": 3}),
        );
    }

    /// Writes `ui/src/bridge/generated/macros.ts`: the numbers of macros.
    #[test]
    fn export_macro_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("macros.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** Macros: the most characters of a name. */\n\
                 export const MACRO_NAME_MAX = {MACRO_NAME_MAX};\n\n\
                 /** Macros: the most steps of one. */\n\
                 export const MACRO_STEPS_MAX = {MACRO_STEPS_MAX};\n",
            ),
        )
        .unwrap();
    }
}
