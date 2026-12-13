//! Startup commands are not run on Windows yet.

use std::io;
use std::process::Command;

use crate::plugins::WineOptions;

pub(super) const SUPPORTED: bool = false;

pub(super) fn command(_: &str, _: Option<&WineOptions>) -> io::Result<Command> {
    Err(meloet_os::unsupported())
}
