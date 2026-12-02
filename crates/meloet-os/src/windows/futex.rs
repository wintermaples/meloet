use std::sync::atomic::AtomicU32;

use crate::futex::Wait;

/// Not supported yet: returns at once, as a wake-up for nothing does. Callers look at the word
/// again, so they are right, but they do not sleep.
pub(crate) fn wait(_: &AtomicU32, _: u32, _: u64) -> Wait {
    Wait::Interrupted
}

pub(crate) fn wake(_: &AtomicU32, _: u32) -> usize {
    0
}
