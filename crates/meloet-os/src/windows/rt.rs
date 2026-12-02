use std::io;

use crate::rt::{Ask, Tid};

/// No thread: nothing can be raised here yet.
pub(crate) fn thread_id() -> Tid {
    0
}

pub(crate) fn by_limit(_: Tid, _: Ask) -> io::Result<u32> {
    Err(crate::unsupported())
}

pub(crate) fn by_rtkit(_: Tid, _: Ask) -> io::Result<u32> {
    Err(crate::unsupported())
}

pub(crate) fn guard_rttime() -> bool {
    false
}

pub(crate) fn seat(_: Tid) -> bool {
    false
}

pub(crate) fn unseat(_: Tid) {}

pub(crate) fn is_seated(_: Tid) -> bool {
    false
}

pub(crate) fn drops() -> u64 {
    0
}
