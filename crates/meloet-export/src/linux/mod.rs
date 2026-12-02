use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

/// The disk a file is on.
pub(super) fn disk(meta: &Metadata) -> Option<u64> {
    Some(meta.dev())
}
