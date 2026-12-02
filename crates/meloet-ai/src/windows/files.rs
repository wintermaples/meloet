use std::fs::{File, Metadata};
use std::io;
use std::path::Path;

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
