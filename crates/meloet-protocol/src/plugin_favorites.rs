//! Plugins kept with their settings as favorites. They belong to the PC
//! (`plugin-favorites.json` next to the settings), not to a song: keeping, renaming, moving
//! or removing one is no step, and each can be done while counting in and recording.

use serde::{Deserialize, Serialize};

use crate::{PluginFormat, PluginRole};

/// 「名前」 of 「設定ごとお気に入りに…」 and of 「名前を変える」: at most this many characters.
pub const PLUGIN_FAVORITE_NAME_MAX: usize = 40;
/// The name of a category: at most this many characters.
pub const PLUGIN_FAVORITE_CATEGORY_MAX: usize = 40;

/// `LibraryView::favorites`: what the shelf's 「お気に入り」 lists under the category headings,
/// before the starred rows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginFavoritesView {
    /// In the order they were made, each name once. A category with no favorite left is
    /// gone. 「カテゴリなし」 is not one of them.
    pub categories: Vec<String>,
    /// In the order they were kept.
    pub list: Vec<PluginFavoriteView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginFavoriteView {
    /// What commands name it by, while meloet runs.
    pub id: u32,
    pub name: String,
    /// `None`: 「カテゴリなし」.
    pub category: Option<String>,
    /// The list of the shelf it is in: an instrument slot keeps one of the instruments, an
    /// insert slot one of the effects.
    pub role: PluginRole,
    /// The exact key of the format it was kept from: the state is of that format.
    pub key: String,
    pub format: Option<PluginFormat>,
    /// The plugin's name and maker, as they were when it was kept.
    pub plugin: String,
    pub vendor: String,
    /// This PC has the plugin in that role: the row can be chosen. Otherwise the row is gray
    /// with 「このパソコンにありません」.
    pub there: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Command, InsertRef, PluginSlotRef, PluginsCommand, StatusMessage, StripRef};

    use super::*;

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
            Command::Plugins(PluginsCommand::KeepPluginFavorite {
                slot: PluginSlotRef::Insert {
                    insert: InsertRef {
                        strip: StripRef::Track { id: 2 },
                        slot: 1,
                    },
                },
                name: "ZamComp ・ 1".into(),
                category: Some("歌".into()),
            }),
            json!({
                "type": "keepPluginFavorite",
                "slot": {"kind": "insert", "insert": {"strip": {"kind": "track", "id": 2}, "slot": 1}},
                "name": "ZamComp ・ 1",
                "category": "歌",
            }),
        );
        both_ways(
            Command::Plugins(PluginsCommand::KeepPluginFavorite {
                slot: PluginSlotRef::Instrument { track: 3 },
                name: "Surge XT ・ 2".into(),
                category: None,
            }),
            json!({
                "type": "keepPluginFavorite",
                "slot": {"kind": "instrument", "track": 3},
                "name": "Surge XT ・ 2",
                "category": null,
            }),
        );
        both_ways(
            Command::Plugins(PluginsCommand::ShelfChooseFavorite { id: 4 }),
            json!({"type": "shelfChooseFavorite", "id": 4}),
        );
        both_ways(
            Command::Plugins(PluginsCommand::RenamePluginFavorite {
                id: 4,
                name: "太いベース".into(),
            }),
            json!({"type": "renamePluginFavorite", "id": 4, "name": "太いベース"}),
        );
        both_ways(
            Command::Plugins(PluginsCommand::SetPluginFavoriteCategory {
                id: 4,
                category: None,
            }),
            json!({"type": "setPluginFavoriteCategory", "id": 4, "category": null}),
        );
        both_ways(
            Command::Plugins(PluginsCommand::DeletePluginFavorite { id: 4 }),
            json!({"type": "deletePluginFavorite", "id": 4}),
        );
        both_ways(
            Command::Plugins(PluginsCommand::RenamePluginFavoriteCategory {
                from: "ベース".into(),
                to: "低い音".into(),
            }),
            json!({"type": "renamePluginFavoriteCategory", "from": "ベース", "to": "低い音"}),
        );
    }

    #[test]
    fn the_view_and_the_notice() {
        both_ways(
            PluginFavoritesView {
                categories: vec!["ベース".into()],
                list: vec![PluginFavoriteView {
                    id: 1,
                    name: "Surge XT ・ 1".into(),
                    category: Some("ベース".into()),
                    role: PluginRole::Instrument,
                    key: "vst3:0123".into(),
                    format: Some(PluginFormat::Vst3),
                    plugin: "Surge XT".into(),
                    vendor: "Surge Synth Team".into(),
                    there: false,
                }],
            },
            json!({
                "categories": ["ベース"],
                "list": [{
                    "id": 1,
                    "name": "Surge XT ・ 1",
                    "category": "ベース",
                    "role": "instrument",
                    "key": "vst3:0123",
                    "format": "vst3",
                    "plugin": "Surge XT",
                    "vendor": "Surge Synth Team",
                    "there": false,
                }],
            }),
        );
        both_ways(
            StatusMessage::PluginFavoriteKept {
                name: "Surge XT ・ 1".into(),
            },
            json!({"id": "pluginFavoriteKept", "name": "Surge XT ・ 1"}),
        );
    }

    /// Writes `ui/src/bridge/generated/pluginFavorites.ts`: the numbers of plugin favorites.
    #[test]
    fn export_plugin_favorite_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("pluginFavorites.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** Plugins kept with their settings: the most characters of a name and of a category. */\n\
                 export const PLUGIN_FAVORITE_NAME_MAX = {PLUGIN_FAVORITE_NAME_MAX};\n\
                 export const PLUGIN_FAVORITE_CATEGORY_MAX = {PLUGIN_FAVORITE_CATEGORY_MAX};\n",
            ),
        )
        .unwrap();
    }
}
