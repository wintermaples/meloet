//! Wine is for meloet on Linux only: nothing here starts a host process under it.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Command;

use meloet_plugin::ipc::{Geometry, IpcError, Mapping};
use meloet_plugin::launch::Channel;

use crate::plugins::wine::{Promotion, WineOptions};

pub(crate) fn mapping(_: Geometry) -> Result<Mapping, IpcError> {
    Err(IpcError::Os(meloet_os::unsupported()))
}

pub(crate) fn host_command(
    _: &WineOptions,
    _: &[(OsString, OsString)],
    _: &Channel,
    _: &Mapping,
    _: Option<&File>,
    _: bool,
) -> io::Result<Command> {
    Err(meloet_os::unsupported())
}

pub(crate) fn scan_command(
    _: &WineOptions,
    _: &Path,
    _: &[String],
    _: &Channel,
) -> io::Result<Command> {
    Err(meloet_os::unsupported())
}

pub(crate) fn greeted(_: &Mapping) {}

pub(crate) fn promote(_: u32, _: &mut BTreeSet<i32>) -> Promotion {
    Promotion::default()
}

pub(crate) fn sweep_stale() -> io::Result<()> {
    Ok(())
}
