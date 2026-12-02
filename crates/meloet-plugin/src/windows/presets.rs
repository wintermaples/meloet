use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::presets::PresetDirs;

/// A new file to write, made as the OS makes files. An error when anything is at `path`.
pub(crate) fn create_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Not known here yet: no folders.
pub(crate) fn preset_dirs() -> PresetDirs {
    PresetDirs::default()
}

/// Not known here yet.
pub(crate) fn surge() -> Option<(PathBuf, PathBuf)> {
    None
}
