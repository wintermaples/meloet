//! What a folder of an export holds besides its rendered files, and what has the name of a
//! folder to be written (docs/architecture.md 27-35). The folder itself is written by
//! [`crate::export::outfolder`].

use std::fs;
use std::path::{Path, PathBuf};

/// A file of a folder that is not written by whoever writes the folder's big files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderFile {
    /// Made in memory: texts, MIDI files.
    Bytes { path: String, bytes: Vec<u8> },
    /// A copy of a file of the PC.
    Copy { path: String, from: PathBuf },
}

impl FolderFile {
    /// Its place in the folder, the parts split by `/`.
    pub fn path(&self) -> &str {
        match self {
            FolderFile::Bytes { path, .. } | FolderFile::Copy { path, .. } => path,
        }
    }

    /// What it takes on the disk. A copy whose file cannot be read counts 0 here; writing it
    /// fails.
    pub fn bytes(&self) -> u64 {
        match self {
            FolderFile::Bytes { bytes, .. } => bytes.len() as u64,
            FolderFile::Copy { from, .. } => fs::metadata(from).map_or(0, |m| m.len()),
        }
    }
}

/// What has the name of a folder to be written now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum There {
    Nothing,
    /// A folder with nothing in it: it is taken without asking.
    Empty,
    /// A folder with something in it: it is written into only when the person said so.
    Files,
    /// A file, or something else that is no folder: it cannot be written.
    NotAFolder,
}

/// What has the name `target` now. A link to a folder counts as the folder.
pub fn there(target: &Path) -> There {
    match fs::metadata(target) {
        Ok(m) if m.is_dir() => match fs::read_dir(target).map(|mut e| e.next().is_none()) {
            Ok(true) => There::Empty,
            _ => There::Files,
        },
        Ok(_) => There::NotAFolder,
        // A link that leads nowhere is something.
        Err(_) if fs::symlink_metadata(target).is_ok() => There::NotAFolder,
        Err(_) => There::Nothing,
    }
}
