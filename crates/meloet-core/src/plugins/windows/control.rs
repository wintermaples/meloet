//! Not written for Windows yet: no child is started, so there is no socket to it.

use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use meloet_plugin::PluginFormat;
use meloet_plugin::ipc::Mapping;

/// A socket to a child; none is made here.
pub(crate) struct Control(Infallible);

impl Control {
    pub(crate) fn set_read_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        match self.0 {}
    }
}

impl Read for Control {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        match self.0 {}
    }
}

impl Write for Control {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match self.0 {}
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0 {}
    }
}

pub(crate) fn pair() -> io::Result<(Control, Control)> {
    Err(meloet_os::unsupported())
}

pub(crate) fn readable(control: &Control, _: Duration) -> bool {
    match control.0 {}
}

pub(crate) fn host_command(
    _: &Path,
    theirs: &Control,
    _: &Mapping,
    _: Option<&File>,
    _: bool,
) -> io::Result<Command> {
    match theirs.0 {}
}

pub(crate) fn scan_command(
    _: &Path,
    _: PluginFormat,
    _: &Path,
    _: &[String],
    theirs: &Control,
) -> io::Result<Command> {
    match theirs.0 {}
}

/// No signals here.
pub(crate) fn killed(_: &ExitStatus) -> bool {
    false
}
