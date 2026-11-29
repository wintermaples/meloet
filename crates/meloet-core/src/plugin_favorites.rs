//! 「設定ごとお気に入りに…」 (round 13, P11): plugins kept with their whole state, which the
//! shelf's 「お気に入り」 lists under category headings. `plugin-favorites.json` next to the
//! settings: they belong to the PC, not to a song, and keeping, renaming, moving or removing
//! one, or renaming a category, is no step.
//!
//! The file: `{"version": 1, "categories": ["ベース"], "favorites": [{"name": "Surge XT ・ 1",
//! "category": "ベース", "role": "instrument", "key": "vst3:…", "plugin": "Surge XT",
//! "vendor": "Surge Synth Team", "path": "/usr/lib/vst3/Surge XT.vst3", "state": "<base64>"}]}`.
//! `category` is left out for 「カテゴリなし」, `path` when it is not known, `state` for a
//! plugin kept as it starts. Only the state is kept: the settings of a plugin instrument's
//! output sets belong to its track.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use meloet_model::PluginRef;
use meloet_plugin::PluginRole;
use meloet_protocol::{
    PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX, PluginFavoriteView,
    PluginFavoritesView, PluginRole as RoleView,
};
use serde::{Deserialize, Serialize};

use crate::added::format_of;
use crate::songfile::base64;

const FILE_NAME: &str = "plugin-favorites.json";
pub(crate) const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct PluginFavorite {
    pub id: u32,
    pub name: String,
    pub category: Option<String>,
    /// Of the slot it was kept from: the list of the shelf it is in.
    pub role: PluginRole,
    /// As it was kept: the exact key of one format, its name, maker and bundle, and the state.
    pub plugin: Arc<PluginRef>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PluginFavorites {
    /// In the order they were made; only the ones a favorite is in.
    categories: Vec<String>,
    /// In the order they were kept.
    list: Vec<PluginFavorite>,
    last_id: u32,
}

fn trimmed(text: &str, max: usize) -> Option<String> {
    let name: String = text.trim().chars().take(max).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A name as it is kept: without spaces at its ends, at most `PLUGIN_FAVORITE_NAME_MAX`
/// characters. `None` when nothing is left.
pub fn name_of(text: &str) -> Option<String> {
    trimmed(text, PLUGIN_FAVORITE_NAME_MAX)
}

/// The name of a category, as [`name_of`] with `PLUGIN_FAVORITE_CATEGORY_MAX`.
pub fn category_of(text: &str) -> Option<String> {
    trimmed(text, PLUGIN_FAVORITE_CATEGORY_MAX)
}

fn role_view(role: PluginRole) -> RoleView {
    match role {
        PluginRole::Instrument => RoleView::Instrument,
        PluginRole::Effect => RoleView::Effect,
    }
}

impl PluginFavorites {
    pub fn get(&self, id: u32) -> Option<&PluginFavorite> {
        self.list.iter().find(|f| f.id == id)
    }

    pub fn list(&self) -> &[PluginFavorite] {
        &self.list
    }

    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// Keeps a new one at the end, its category made when it is new. Returns its id.
    pub fn add(
        &mut self,
        name: String,
        category: Option<String>,
        role: PluginRole,
        plugin: Arc<PluginRef>,
    ) -> u32 {
        self.last_id += 1;
        let id = self.last_id;
        self.make(&category);
        self.list.push(PluginFavorite {
            id,
            name,
            category,
            role,
            plugin,
        });
        id
    }

    /// Whether it has another name now.
    pub fn rename(&mut self, id: u32, name: String) -> bool {
        match self.list.iter_mut().find(|f| f.id == id) {
            Some(f) if f.name != name => {
                f.name = name;
                true
            }
            _ => false,
        }
    }

    /// Whether it is in another category now. A category left with no favorite is gone.
    pub fn set_category(&mut self, id: u32, category: Option<String>) -> bool {
        let Some(at) = self.list.iter().position(|f| f.id == id) else {
            return false;
        };
        if self.list[at].category == category {
            return false;
        }
        self.make(&category);
        self.list[at].category = category;
        self.prune();
        true
    }

    /// Whether anything changed. A name another category has joins the two: the favorites
    /// of `from` go, in their order, after the ones of `to`. Nothing for a category that is
    /// not there or the name it has.
    pub fn rename_category(&mut self, from: &str, to: String) -> bool {
        let Some(at) = self.categories.iter().position(|c| c == from) else {
            return false;
        };
        if to == from {
            return false;
        }
        if self.categories.contains(&to) {
            self.categories.remove(at);
            let (moved, kept): (Vec<_>, Vec<_>) =
                (self.list.drain(..)).partition(|f| f.category.as_deref() == Some(from));
            self.list = kept;
            self.list.extend(moved.into_iter().map(|f| PluginFavorite {
                category: Some(to.clone()),
                ..f
            }));
        } else {
            for f in &mut self.list {
                if f.category.as_deref() == Some(from) {
                    f.category = Some(to.clone());
                }
            }
            self.categories[at] = to;
        }
        true
    }

    /// Whether there was one of that id.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.list.len();
        self.list.retain(|f| f.id != id);
        self.prune();
        self.list.len() != before
    }

    fn make(&mut self, category: &Option<String>) {
        if let Some(name) = category
            && !self.categories.contains(name)
        {
            self.categories.push(name.clone());
        }
    }

    fn prune(&mut self) {
        let list = &self.list;
        (self.categories).retain(|c| list.iter().any(|f| f.category.as_ref() == Some(c)));
    }

    /// `there`: whether this PC has the plugin of that key among the plugins of that role.
    pub fn view(&self, there: impl Fn(&str, PluginRole) -> bool) -> PluginFavoritesView {
        PluginFavoritesView {
            categories: self.categories.clone(),
            list: (self.list.iter())
                .map(|f| PluginFavoriteView {
                    id: f.id,
                    name: f.name.clone(),
                    category: f.category.clone(),
                    role: role_view(f.role),
                    key: f.plugin.key.to_string(),
                    format: format_of(&f.plugin.key),
                    plugin: f.plugin.name.to_string(),
                    vendor: f.plugin.vendor.to_string(),
                    there: there(&f.plugin.key, f.role),
                })
                .collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    favorites: Vec<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct FavoriteFile {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    role: PluginRole,
    key: String,
    #[serde(default)]
    plugin: String,
    #[serde(default)]
    vendor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    state: String,
}

/// A missing, unreadable or broken file, or one of another version, has no favorites. One
/// that is broken, has no name or no key, or a state that is not base64 is left out; the
/// categories are made in the order the file lists them, a category it does not list after
/// those.
pub fn load(dir: &Path) -> PluginFavorites {
    let Ok(text) = std::fs::read_to_string(dir.join(FILE_NAME)) else {
        return PluginFavorites::default();
    };
    (serde_json::from_str(&text).ok())
        .and_then(from_value)
        .unwrap_or_default()
}

/// The file's content, `version` among it, as [`load`] reads it. `None` when it is not an
/// object of this version.
pub(crate) fn from_value(value: serde_json::Value) -> Option<PluginFavorites> {
    let disk = match serde_json::from_value::<OnDisk>(value) {
        Ok(disk) if disk.version == VERSION => disk,
        _ => return None,
    };
    let mut favorites = PluginFavorites::default();
    for name in disk.categories.iter().filter_map(|c| category_of(c)) {
        favorites.make(&Some(name));
    }
    for one in disk.favorites {
        let Ok(file) = serde_json::from_value::<FavoriteFile>(one) else {
            continue;
        };
        let (Some(name), false) = (name_of(&file.name), file.key.is_empty()) else {
            continue;
        };
        let Some(state) = base64::decode(&file.state) else {
            continue;
        };
        let plugin = PluginRef::new(&file.key, &file.plugin, &file.vendor, &file.path)
            .with_state(state.into());
        let category = file.category.as_deref().and_then(category_of);
        favorites.add(name, category, file.role, Arc::new(plugin));
    }
    favorites.prune();
    Some(favorites)
}

/// As the settings are written: a whole temporary file, synced, renamed over the old one,
/// and the folder synced.
pub fn save(dir: &Path, favorites: &PluginFavorites) -> std::io::Result<()> {
    let mut text =
        serde_json::to_string_pretty(&to_value(favorites)?).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::create_dir_all(dir)?;
    let temporary = dir.join(format!("{FILE_NAME}.tmp"));
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, dir.join(FILE_NAME))?;
    crate::songfile::sync_dir(dir)
}

/// The file's content, `version` among it.
pub(crate) fn to_value(favorites: &PluginFavorites) -> std::io::Result<serde_json::Value> {
    let list = (favorites.list.iter())
        .map(|f| {
            let file = FavoriteFile {
                name: f.name.clone(),
                category: f.category.clone(),
                role: f.role,
                key: f.plugin.key.to_string(),
                plugin: f.plugin.name.to_string(),
                vendor: f.plugin.vendor.to_string(),
                path: f.plugin.path.to_string(),
                state: base64::encode(&f.plugin.state),
            };
            serde_json::to_value(file).map_err(std::io::Error::other)
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    let disk = OnDisk {
        version: VERSION,
        categories: favorites.categories.clone(),
        favorites: list,
    };
    serde_json::to_value(disk).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests;
