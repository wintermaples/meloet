use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// The device and the inode.
pub(crate) type FileId = (u64, u64);

pub(crate) fn file_id(path: &Path) -> io::Result<FileId> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}
