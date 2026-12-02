use std::fs::Metadata;

/// Not known here yet.
pub(super) fn disk(_: &Metadata) -> Option<u64> {
    None
}
