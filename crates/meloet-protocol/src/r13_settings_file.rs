//! The settings file (round 13, user:2026-11-29): `Command::ExportSettings`,
//! `Command::ImportSettings` and their notices.

use serde_json::json;

use crate::{Command, StatusMessage};

fn both_ways<T>(v: T, json: serde_json::Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(&v).unwrap(), json);
    assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
}

#[test]
fn the_commands_and_the_notices() {
    both_ways(Command::ExportSettings, json!({"type": "exportSettings"}));
    both_ways(Command::ImportSettings, json!({"type": "importSettings"}));
    both_ways(
        StatusMessage::SettingsExported,
        json!({"id": "settingsExported"}),
    );
    both_ways(
        StatusMessage::SettingsNotExported,
        json!({"id": "settingsNotExported"}),
    );
    both_ways(
        StatusMessage::SettingsImported,
        json!({"id": "settingsImported"}),
    );
    both_ways(
        StatusMessage::SettingsUnreadable,
        json!({"id": "settingsUnreadable"}),
    );
}
