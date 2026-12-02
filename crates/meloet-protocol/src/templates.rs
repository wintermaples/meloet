//! Templates (docs/architecture.md 27-24): a track, an effect chain or a whole
//! song kept under a name on the PC (`templates.json` next to the settings), to add again
//! later. They belong to the PC, not to a song: keeping or deleting one is no step. Adding a
//! track from one, or putting a chain into a strip, is one step; a new song from one is a new
//! song.

use serde::{Deserialize, Serialize};

use crate::StripRef;

/// The name of a template: at most this many characters.
pub const TEMPLATE_NAME_MAX: usize = 40;

/// What a template holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TemplateKind {
    /// A track as it is set up: its kind, sound, effects with their values, fader, pan,
    /// sends and color; no clips and no lanes.
    Track,
    /// The effects of a strip's inserts, in their order, with their values.
    Chain,
    /// The tracks (as `Track`), the folders, the returns, the master, the tempo, the meter and
    /// the markers; no clips, no lanes, no lyrics and no chords.
    Song,
}

/// What `TracksCommand::KeepTemplate` keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TemplateFrom {
    Track { track: u32 },
    Chain { strip: StripRef },
    Song,
}

/// `LibraryView::templates`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TemplatesView {
    /// In the order they were kept.
    pub list: Vec<TemplateView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    /// What commands name it by, while meloet runs.
    pub id: u32,
    pub name: String,
    pub kind: TemplateKind,
    /// Of a chain, how many effects it has (the free slots a strip needs to take it); 0 for
    /// the others.
    pub effects: u8,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, SongCommand, StatusMessage, StepName, TracksCommand};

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
            Command::Tracks(TracksCommand::KeepTemplate {
                from: TemplateFrom::Track { track: 3 },
                name: "いつもの歌".into(),
            }),
            json!({"type": "keepTemplate", "from": {"kind": "track", "track": 3},
                   "name": "いつもの歌"}),
        );
        both_ways(
            Command::Tracks(TracksCommand::KeepTemplate {
                from: TemplateFrom::Chain {
                    strip: StripRef::Track { id: 2 },
                },
                name: "歌の並び".into(),
            }),
            json!({"type": "keepTemplate",
                   "from": {"kind": "chain", "strip": {"kind": "track", "id": 2}},
                   "name": "歌の並び"}),
        );
        both_ways(
            Command::Tracks(TracksCommand::KeepTemplate {
                from: TemplateFrom::Song,
                name: "バンド".into(),
            }),
            json!({"type": "keepTemplate", "from": {"kind": "song"}, "name": "バンド"}),
        );
        both_ways(
            Command::Tracks(TracksCommand::AddTrackFromTemplate { id: 4 }),
            json!({"type": "addTrackFromTemplate", "id": 4}),
        );
        both_ways(
            Command::Tracks(TracksCommand::PutEffectChain {
                id: 4,
                strip: StripRef::Master,
            }),
            json!({"type": "putEffectChain", "id": 4, "strip": {"kind": "master"}}),
        );
        both_ways(
            Command::Song(SongCommand::NewSongFromTemplate { id: 5 }),
            json!({"type": "newSongFromTemplate", "id": 5}),
        );
        both_ways(
            Command::Tracks(TracksCommand::DeleteTemplate { id: 5 }),
            json!({"type": "deleteTemplate", "id": 5}),
        );
    }

    #[test]
    fn the_view_the_notices_and_the_steps() {
        both_ways(
            TemplatesView {
                list: vec![TemplateView {
                    id: 1,
                    name: "歌の並び".into(),
                    kind: TemplateKind::Chain,
                    effects: 3,
                }],
            },
            json!({"list": [{"id": 1, "name": "歌の並び", "kind": "chain", "effects": 3}]}),
        );
        both_ways(
            StatusMessage::TemplateKept {
                name: "バンド".into(),
            },
            json!({"id": "templateKept", "name": "バンド"}),
        );
        both_ways(
            StatusMessage::ChainDoesNotFit { effects: 3 },
            json!({"id": "chainDoesNotFit", "effects": 3}),
        );
        both_ways(
            StepName::AddTrackFromTemplate,
            json!({"kind": "addTrackFromTemplate"}),
        );
        both_ways(StepName::PutEffectChain, json!({"kind": "putEffectChain"}));
        let all = StepName::every_kind();
        assert!(all.contains(&StepName::AddTrackFromTemplate));
        assert!(all.contains(&StepName::PutEffectChain));
    }

    /// Writes `ui/src/bridge/generated/templates.ts`: the number of templates.
    #[test]
    fn export_template_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("templates.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** Templates: the most characters of a name. */\n\
                 export const TEMPLATE_NAME_MAX = {TEMPLATE_NAME_MAX};\n",
            ),
        )
        .unwrap();
    }
}
