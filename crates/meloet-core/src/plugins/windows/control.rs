//! How a plugin host process ended. No signals here.

use std::process::ExitStatus;

pub(crate) fn killed(_: &ExitStatus) -> bool {
    false
}
