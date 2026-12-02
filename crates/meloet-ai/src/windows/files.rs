use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

/// A new file to write, made as the OS makes files. An error when anything is at `path`.
pub(crate) fn create_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

pub(crate) fn create_private(_: &Path) -> io::Result<File> {
    Err(meloet_os::unsupported())
}

pub(crate) fn create_private_dir(_: &Path) -> io::Result<()> {
    Err(meloet_os::unsupported())
}

/// Not known here yet.
pub(crate) fn owner(_: &Metadata) -> Option<u32> {
    None
}

/// No local time here yet: names go by their count alone.
pub(crate) fn local_time() -> String {
    String::new()
}
