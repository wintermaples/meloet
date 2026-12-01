//! 「設定を書き出す…」 and 「設定を読み込む…」 of the settings window (round 13, user:2026-11-29):
//! the PC's settings in a file the person keeps where they like, to take them to another PC.
//!
//! The file: `{"meloet": "settings", "version": 1, "settings": {…}, "pluginFavorites": {…},
//! "presets": {…}, "templates": {…}}`. Each of the four is what `settings.json`,
//! `plugin-favorites.json`, `presets.json` and `templates.json` (round 14 F3) hold, without
//! their `version`. `settings` leaves out what names a device of
//! this PC (the output and the input chosen, and the latencies measured with them, and the
//! threads that render the tracks) and the sound pack's fetch. A field this meloet does not know (one a newer meloet wrote) is not
//! read; a part the file does not have leaves that part as it is.

use std::io::Write;
use std::path::Path;

use serde_json::{Map, Value};

use crate::macros::Macros;
use crate::plugin_favorites::PluginFavorites;
use crate::presets::UserPresets;
use crate::settings::Settings;
use crate::templates::Templates;

/// The ending of the file: any JSON reader, editor or mail takes it as it is.
pub const EXTENSION: &str = "json";
/// The name the save window starts with.
pub const FILE_NAME: &str = "meloet-settings.json";
const MARK: &str = "settings";
const VERSION: u32 = 1;

/// The fields of `settings.json` that are not written: they name a device of this PC, or
/// are the sound pack's fetch.
const LEFT_OUT: [&str; 7] = [
    "version",
    "output",
    "output_name",
    "input",
    "measured_latency_2",
    "pack_fetch",
    "render_threads",
];

/// What a settings file holds, each part when the file has it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SettingsFile {
    /// Only the fields that are written count; the others are their defaults.
    pub settings: Option<Settings>,
    pub plugin_favorites: Option<PluginFavorites>,
    pub presets: Option<UserPresets>,
    // round 14 F3
    pub templates: Option<Templates>,
    // round 14 F5
    pub macros: Option<Macros>,
}

fn without_version(value: Value) -> Value {
    match value {
        Value::Object(mut fields) => {
            fields.remove("version");
            Value::Object(fields)
        }
        other => other,
    }
}

fn with_version(value: Value, version: u32) -> Option<Value> {
    match value {
        Value::Object(mut fields) => {
            fields.insert("version".into(), version.into());
            Some(Value::Object(fields))
        }
        _ => None,
    }
}

pub fn to_text(
    settings: &Settings,
    favorites: &PluginFavorites,
    presets: &UserPresets,
    templates: &Templates,
    macros: &Macros,
) -> std::io::Result<String> {
    let mut fields = crate::settings::to_map(settings).map_err(std::io::Error::other)?;
    for key in LEFT_OUT {
        fields.remove(key);
    }
    let mut file = Map::new();
    file.insert("meloet".into(), MARK.into());
    file.insert("version".into(), VERSION.into());
    file.insert("settings".into(), Value::Object(fields));
    let favorites = crate::plugin_favorites::to_value(favorites)?;
    file.insert("pluginFavorites".into(), without_version(favorites));
    let presets = crate::presets::to_value(presets)?;
    file.insert("presets".into(), without_version(presets));
    let templates = crate::templates::to_value(templates)?;
    file.insert("templates".into(), without_version(templates));
    let macros = crate::macros::to_value(macros)?;
    file.insert("macros".into(), without_version(macros));
    let mut text = serde_json::to_string_pretty(&Value::Object(file))?;
    text.push('\n');
    Ok(text)
}

/// `None` when the text is not a meloet settings file. A part that is there and does not
/// read makes the whole file unreadable, so that nothing is half taken in.
pub fn from_text(text: &str) -> Option<SettingsFile> {
    let Ok(Value::Object(mut file)) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    if file.get("meloet").and_then(Value::as_str) != Some(MARK) {
        return None;
    }
    file.get("version")
        .and_then(Value::as_u64)
        .filter(|&v| v >= 1)?;
    let settings = match file.remove("settings") {
        None => None,
        Some(Value::Object(mut fields)) => {
            for key in LEFT_OUT {
                fields.remove(key);
            }
            fields.insert("version".into(), crate::settings::VERSION.into());
            Some(crate::settings::from_map(fields)?)
        }
        Some(_) => return None,
    };
    let plugin_favorites = match file.remove("pluginFavorites") {
        None => None,
        Some(part) => {
            let part = with_version(part, crate::plugin_favorites::VERSION)?;
            Some(crate::plugin_favorites::from_value(part)?)
        }
    };
    let presets = match file.remove("presets") {
        None => None,
        Some(part) => {
            let part = with_version(part, crate::presets::VERSION)?;
            Some(crate::presets::from_value(part)?)
        }
    };
    let templates = match file.remove("templates") {
        None => None,
        Some(part) => {
            let part = with_version(part, crate::templates::VERSION)?;
            Some(crate::templates::from_value(part)?)
        }
    };
    let macros = match file.remove("macros") {
        None => None,
        Some(part) => {
            let part = with_version(part, crate::macros::VERSION)?;
            Some(crate::macros::from_value(part)?)
        }
    };
    Some(SettingsFile {
        settings,
        plugin_favorites,
        presets,
        templates,
        macros,
    })
}

/// `None` when the file cannot be read or is not a meloet settings file.
pub fn read(path: &Path) -> Option<SettingsFile> {
    from_text(&std::fs::read_to_string(path).ok()?)
}

/// As the settings are written: a whole temporary file next to it, synced, renamed over
/// what is there, and the folder synced.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::Error::other("not a file's place"));
    };
    let mut temporary = name.to_owned();
    temporary.push(".tmp");
    let temporary = dir.join(temporary);
    let written = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written?;
    crate::songfile::sync_dir(dir)
}

#[cfg(test)]
pub(crate) mod tests;
