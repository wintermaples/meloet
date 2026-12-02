use std::io;
use std::path::Path;

/// No socket file can be known here yet.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileId {}

pub(crate) fn file_id(_: &Path) -> io::Result<FileId> {
    Err(crate::unsupported())
}
