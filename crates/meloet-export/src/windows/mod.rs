use std::fs::Metadata;

mod text;

pub(super) use text::info_text;

/// Not known here yet.
pub(super) fn disk(_: &Metadata) -> Option<u64> {
    None
}
