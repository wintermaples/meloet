//! Removing sounds added later (user; docs/architecture.md 27-26).
//!
//! An added file is a sound file meloet keeps a copy of in its own folder (an SF2 file, or an
//! SFZ file with its samples).
//! Removing one deletes that copy, never the file it was copied from, and takes it off the
//! shelf and the stars. It is the PC's library, not the song: no step, and a song that
//! uses it finds it missing, as a song from another PC does.

use serde::{Deserialize, Serialize};

/// An added file, as `ShelfCommand::RemoveAddedFile` and `UnaddView` name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AddedFileRef {
    /// `Sf2FileView::file`.
    Sf2 { file: String },
    /// `SfzView::file`.
    Sfz { file: String },
}

impl AddedFileRef {
    /// The name the shelf shows for it.
    pub fn name(&self) -> &str {
        match self {
            AddedFileRef::Sf2 { file } | AddedFileRef::Sfz { file } => file,
        }
    }
}

/// `ShelfView::unadd`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UnaddView {
    /// The added files whose 「（名前）を外す」 is disabled now: every one while counting in
    /// or recording and while files are being added; else the ones a sound is being read
    /// from.
    pub not_now: Vec<AddedFileRef>,
    /// The small dialog put up by `ShelfCommand::RemoveAddedFile` for a file the open song uses.
    pub ask: Option<UnaddAskView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UnaddAskView {
    pub file: AddedFileRef,
    /// The tracks of the open song that use it (`TrackView::id`), in the order of the
    /// tracks. Read anew with every view.
    pub tracks: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, ShelfCommand, StatusMessage};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands_the_view_and_the_message() {
        let file = AddedFileRef::Sf2 {
            file: "FluidR3_GM.sf2".into(),
        };
        let named = json!({"kind": "sf2", "file": "FluidR3_GM.sf2"});
        assert_eq!(file.name(), "FluidR3_GM.sf2");
        both_ways(file.clone(), named.clone());
        both_ways(
            Command::Shelf(ShelfCommand::RemoveAddedFile { file: file.clone() }),
            json!({"type": "removeAddedFile", "file": named}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile { file: file.clone() }),
            json!({"type": "confirmRemoveAddedFile", "file": named}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::CancelRemoveAddedFile),
            json!({"type": "cancelRemoveAddedFile"}),
        );
        both_ways(
            UnaddView {
                not_now: vec![file.clone()],
                ask: Some(UnaddAskView {
                    file,
                    tracks: vec![3, 5],
                }),
            },
            json!({"notNow": [named], "ask": {"file": named, "tracks": [3, 5]}}),
        );
        both_ways(
            StatusMessage::AddedFileRemoved {
                name: "FluidR3_GM.sf2".into(),
                tracks: 2,
            },
            json!({"id": "addedFileRemoved", "name": "FluidR3_GM.sf2", "tracks": 2}),
        );
        let sfz = AddedFileRef::Sfz {
            file: "Upright.sfz".into(),
        };
        assert_eq!(sfz.name(), "Upright.sfz");
        both_ways(sfz, json!({"kind": "sfz", "file": "Upright.sfz"}));
    }
}
