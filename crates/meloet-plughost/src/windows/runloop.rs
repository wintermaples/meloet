//! Not supported yet: VST3 gives a run loop to plugins on Linux only. What a plugin registers
//! here is refused.

use vst3::Steinberg::Linux::{FileDescriptor, IEventHandler, ITimerHandler, TimerInterval};
use vst3::Steinberg::{kNotImplemented, tresult};

/// # Safety
/// None needed: nothing is read.
pub unsafe fn watch(_: *mut IEventHandler, _: FileDescriptor) -> tresult {
    kNotImplemented
}

pub fn unwatch(_: *mut IEventHandler) -> tresult {
    kNotImplemented
}

/// # Safety
/// None needed: nothing is read.
pub unsafe fn start_timer(_: *mut ITimerHandler, _: TimerInterval) -> tresult {
    kNotImplemented
}

pub fn stop_timer(_: *mut ITimerHandler) -> tresult {
    kNotImplemented
}
