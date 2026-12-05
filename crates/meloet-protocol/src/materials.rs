//! The materials of the shelf (「素材」), the loops and one-shots in folders the
//! person added (docs/architecture.md 27-13). The folders and the stars are settings of the
//! PC, not of the song. A trial sounds at the song's tempo, its pitch kept; placing one puts
//! an audio clip that follows the song's tempo when the material has a tempo of its own.
//!
//! The list is its own section (`AppState::materials`), so that choosing a row, which
//! changes the shelf, does not send it again. What is chosen and how it sounds is
//! `ShelfView::material`.

use serde::{Deserialize, Serialize};

/// The most materials listed, over all the folders; the files after them are not.
pub const MATERIALS_MAX: u32 = 5_000;

/// The most folders the shelf takes.
pub const MATERIAL_FOLDERS_MAX: u32 = 32;

/// The longest part of a file a trial plays, in seconds of the file.
pub const MATERIAL_TRIAL_MAX_S: u32 = 30;

/// `AppState::materials`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialsView {
    /// The folders, in the order they were added.
    pub folders: Vec<MaterialFolderView>,
    /// The materials found, folder by folder in that order, each folder's in the order of
    /// their places in it.
    pub items: Vec<MaterialView>,
    /// The folders are being looked through: `items` holds what was found so far.
    pub scanning: bool,
    /// More than `MATERIALS_MAX` files were found: the rest are not listed.
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialFolderView {
    /// What `ShelfCommand::RemoveMaterialFolder` and `MaterialView::folder` name.
    pub id: u32,
    /// The folder as shown, the home folder written as "~".
    pub shown_path: String,
    /// The folder is not there, or cannot be read.
    pub missing: bool,
}

/// A material: an audio file (`AUDIO_EXTENSIONS`) in a folder or under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialView {
    /// What the commands name. The same file keeps its id while meloet runs.
    pub id: u32,
    /// `MaterialFolderView::id`.
    pub folder: u32,
    /// The place inside the folder: the folders under it and the file's name, with "/".
    pub path: String,
    /// How long it sounds, in ms. `None` while it is not known (an mp3 that does not say,
    /// until it is tried).
    pub length_ms: Option<u32>,
    /// The tempo it was played at, in hundredths of a quarter note a minute: from its name
    /// (「120bpm」), or from the spacing of its onsets once it was tried (`tempo_guessed`).
    /// `None`: a one-shot, or a loop whose tempo is not known; it sounds at its own speed.
    pub tempo_centi: Option<u32>,
    pub tempo_guessed: bool,
    /// The key in its name (「Am」, 「F#」).
    pub key: Option<MaterialKey>,
    /// The star of the shelf (`ShelfCommand::ToggleMaterialStar`).
    pub star: bool,
    /// Its bytes are not on this PC (a OneDrive file "online only" on Windows): it was listed
    /// without being opened, so `length_ms` is `None` and the key and the tempo are its
    /// name's. Trying or placing it makes Windows fetch it (`StatusMessage::MaterialOnlineOnly`).
    #[serde(default)]
    pub online_only: bool,
}

/// A key read from a name (shown as meloet names notes, 「A#m」 for 「Bbm」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialKey {
    /// 0 is C, 11 is B.
    pub root: u8,
    pub minor: bool,
}

/// `ShelfView::material`: the material chosen, and its trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialPickView {
    /// `MaterialView::id`.
    pub material: u32,
    pub state: MaterialTrial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MaterialTrial {
    /// Being read and brought to the song's tempo.
    Loading,
    /// It sounds, or waits for the next beat of the song that plays.
    Playing,
    /// It played to its end, or was stopped.
    Stopped,
    /// The file does not read.
    Unreadable,
}

/// Where `ShelfCommand::PlaceMaterial` puts the clip: on the vocal track `track` (`None`: a new
/// vocal track) from `tick`, as a drop of an audio file does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MaterialPlace {
    pub track: Option<u32>,
    pub tick: u64,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, ShelfCommand, StatusMessage};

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
            Command::Shelf(ShelfCommand::AddMaterialFolder),
            json!({"type": "addMaterialFolder"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::RemoveMaterialFolder { folder: 2 }),
            json!({"type": "removeMaterialFolder", "folder": 2}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::RescanMaterials),
            json!({"type": "rescanMaterials"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::SelectMaterial { material: Some(7) }),
            json!({"type": "selectMaterial", "material": 7}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::SelectMaterial { material: None }),
            json!({"type": "selectMaterial", "material": null}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::StopMaterial),
            json!({"type": "stopMaterial"}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::PlaceMaterial {
                material: 7,
                at: Some(MaterialPlace {
                    track: None,
                    tick: 7_680,
                }),
            }),
            json!({"type": "placeMaterial", "material": 7, "at": {"track": null, "tick": 7680}}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::PlaceMaterial {
                material: 7,
                at: None,
            }),
            json!({"type": "placeMaterial", "material": 7, "at": null}),
        );
        both_ways(
            Command::Shelf(ShelfCommand::ToggleMaterialStar { material: 3 }),
            json!({"type": "toggleMaterialStar", "material": 3}),
        );
        both_ways(
            StatusMessage::MaterialUnreadable {
                file: "kick.wav".into(),
            },
            json!({"id": "materialUnreadable", "file": "kick.wav"}),
        );
        both_ways(
            StatusMessage::TooManyMaterialFolders { max: 32 },
            json!({"id": "tooManyMaterialFolders", "max": 32}),
        );
        both_ways(
            StatusMessage::MaterialOnlineOnly,
            json!({"id": "materialOnlineOnly"}),
        );
    }

    /// Writes `ui/src/bridge/generated/materials.ts`: the numbers of the materials.
    #[test]
    fn export_material_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("materials.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The materials of the shelf: the most listed, the most folders, the longest trial in seconds. */\n\
                 export const MATERIALS_MAX = {MATERIALS_MAX};\n\
                 export const MATERIAL_FOLDERS_MAX = {MATERIAL_FOLDERS_MAX};\n\
                 export const MATERIAL_TRIAL_MAX_S = {MATERIAL_TRIAL_MAX_S};\n",
            ),
        )
        .unwrap();
    }

    #[test]
    fn the_views() {
        both_ways(
            MaterialsView {
                folders: vec![MaterialFolderView {
                    id: 1,
                    shown_path: "~/音の素材/ドラム".into(),
                    missing: false,
                }],
                items: vec![MaterialView {
                    id: 4,
                    folder: 1,
                    path: "ループ/kickloop_120bpm.wav".into(),
                    length_ms: Some(4_000),
                    tempo_centi: Some(12_000),
                    tempo_guessed: false,
                    key: Some(MaterialKey {
                        root: 9,
                        minor: true,
                    }),
                    star: true,
                    online_only: false,
                }],
                scanning: true,
                cut: false,
            },
            json!({
                "folders": [{"id": 1, "shownPath": "~/音の素材/ドラム", "missing": false}],
                "items": [{
                    "id": 4, "folder": 1, "path": "ループ/kickloop_120bpm.wav", "lengthMs": 4000,
                    "tempoCenti": 12000, "tempoGuessed": false,
                    "key": {"root": 9, "minor": true}, "star": true, "onlineOnly": false,
                }],
                "scanning": true, "cut": false,
            }),
        );
        let online_only = MaterialView {
            id: 5,
            folder: 1,
            path: "pad_Am_90bpm.wav".into(),
            length_ms: None,
            tempo_centi: Some(9_000),
            tempo_guessed: false,
            key: Some(MaterialKey {
                root: 9,
                minor: true,
            }),
            star: false,
            online_only: true,
        };
        both_ways(
            online_only.clone(),
            json!({
                "id": 5, "folder": 1, "path": "pad_Am_90bpm.wav", "lengthMs": null,
                "tempoCenti": 9000, "tempoGuessed": false,
                "key": {"root": 9, "minor": true}, "star": false, "onlineOnly": true,
            }),
        );
        // A row written before `onlineOnly` was there reads as a file on this PC.
        let older: MaterialView = serde_json::from_value(json!({
            "id": 5, "folder": 1, "path": "pad_Am_90bpm.wav", "lengthMs": null,
            "tempoCenti": 9000, "tempoGuessed": false,
            "key": {"root": 9, "minor": true}, "star": false,
        }))
        .unwrap();
        assert_eq!(
            older,
            MaterialView {
                online_only: false,
                ..online_only
            }
        );
        both_ways(
            MaterialPickView {
                material: 4,
                state: MaterialTrial::Playing,
            },
            json!({"material": 4, "state": "playing"}),
        );
        for (state, name) in [
            (MaterialTrial::Loading, "loading"),
            (MaterialTrial::Stopped, "stopped"),
            (MaterialTrial::Unreadable, "unreadable"),
        ] {
            both_ways(state, json!(name));
        }
    }
}
