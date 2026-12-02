use std::path::PathBuf;

use crate::presets::PresetDirs;

/// Not known here yet: no folders.
pub(crate) fn preset_dirs() -> PresetDirs {
    PresetDirs::default()
}

/// Not known here yet.
pub(crate) fn surge() -> Option<(PathBuf, PathBuf)> {
    None
}
