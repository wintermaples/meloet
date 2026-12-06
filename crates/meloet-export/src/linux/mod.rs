use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

/// The disk a file is on.
pub(super) fn disk(meta: &Metadata) -> Option<u64> {
    Some(meta.dev())
}

/// A text of a wav's RIFF INFO list: UTF-8.
pub(super) fn info_text(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}
