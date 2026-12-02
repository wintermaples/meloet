//! How a plugin host process ended.

use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

/// Whether the process was ended by SIGKILL.
pub(crate) fn killed(status: &ExitStatus) -> bool {
    const SIGKILL: i32 = 9;
    status.signal() == Some(SIGKILL)
}
