use std::fs::Metadata;
use std::io;
use std::path::Path;

pub(super) fn close_dir(_: &Path) -> io::Result<()> {
    Err(meloet_os::unsupported())
}

/// Not known here yet.
pub(super) fn disk(_: &Metadata) -> Option<u64> {
    None
}
