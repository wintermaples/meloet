use std::io;
use std::path::Path;

/// A folder cannot be opened to be synced; NTFS keeps its renames in its own journal.
pub(crate) fn sync_dir(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Only the read-only mark would carry over; a new file keeps what any new file has.
pub(crate) fn keep_mode(_: &std::fs::File, _: &std::fs::Metadata) {}

pub(crate) fn free_bytes_at(_: &Path) -> io::Result<u64> {
    Err(crate::unsupported())
}

pub(crate) fn private_dir(_: &Path, _: u32) -> io::Result<bool> {
    Err(crate::unsupported())
}
