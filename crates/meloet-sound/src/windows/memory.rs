use crate::memory::MallocCounts;

/// Nothing to hand back yet.
pub(crate) fn trim() {}

pub(crate) fn malloc_counts() -> Option<MallocCounts> {
    None
}

pub(crate) fn resident_bytes() -> Option<u64> {
    None
}
