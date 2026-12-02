//! The keys the person set for operations in 「キーの一覧」
//! (`WorkspaceCommand::SetShortcut`, `WorkspaceCommand::ResetShortcuts`,
//! `WorkspaceView::shortcuts`).
//!
//! An operation is named by the command palette's id (`ui/src/components/palette/operations.ts`);
//! a key is written as the screen writes it (`"Mod+Shift+K"`). Rust keeps both as text and
//! does not read them: which ids there are and which keys are free is the screen's (the
//! default keys live in `ui/src/keys/keys.ts`). Rust only keeps one key to one id.

use serde::{Deserialize, Serialize};

/// At most this many keys are kept.
pub const SHORTCUTS_MAX: usize = 512;
/// The longest id and key, in bytes.
pub const SHORTCUT_ID_MAX: usize = 200;
pub const SHORTCUT_KEY_MAX: usize = 64;

/// A key the person set in place of an operation's default key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Shortcut {
    pub id: String,
    pub key: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Shortcut;
    use crate::{Command, WorkspaceCommand};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes() {
        both_ways(
            Shortcut {
                id: "menu.mixer".into(),
                key: "Shift+M".into(),
            },
            json!({"id": "menu.mixer", "key": "Shift+M"}),
        );
        both_ways(
            Command::Workspace(WorkspaceCommand::SetShortcut {
                id: "menu.importMidi".into(),
                key: Some("Mod+Shift+I".into()),
            }),
            json!({"type": "setShortcut", "id": "menu.importMidi", "key": "Mod+Shift+I"}),
        );
        both_ways(
            Command::Workspace(WorkspaceCommand::SetShortcut {
                id: "menu.mixer".into(),
                key: None,
            }),
            json!({"type": "setShortcut", "id": "menu.mixer", "key": null}),
        );
        both_ways(
            Command::Workspace(WorkspaceCommand::ResetShortcuts),
            json!({"type": "resetShortcuts"}),
        );
    }
}
