//! The socket the core talks to a plugin host or a scanning child over (a pair of Unix
//! sockets; the child's end is its stdin or stdout), and how such a child ended.

use std::fs::File;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use meloet_plugin::PluginFormat;
use meloet_plugin::ipc::Mapping;
use meloet_plugin::launch;

pub(crate) type Control = UnixStream;

/// The core's end and the child's end.
pub(crate) fn pair() -> io::Result<(Control, Control)> {
    UnixStream::pair()
}

/// Waits until `control` has something to read, or its other end closed. False when
/// `timeout` passed first.
pub(crate) fn readable(control: &Control, timeout: Duration) -> bool {
    launch::wait_readable(control.as_fd(), timeout)
}

/// [`launch::host_command`] with the child's end of the socket.
pub(crate) fn host_command(
    exe: &Path,
    theirs: &Control,
    map: &Mapping,
    log: Option<&File>,
    offline: bool,
) -> io::Result<Command> {
    launch::host_command(exe, theirs.as_fd(), map.fd(), log.map(AsFd::as_fd), offline)
}

/// [`launch::scan_command`] with the child's end of the socket.
pub(crate) fn scan_command(
    exe: &Path,
    format: PluginFormat,
    bundle: &Path,
    skip: &[String],
    theirs: &Control,
) -> io::Result<Command> {
    launch::scan_command(exe, format, bundle, skip, theirs.as_fd(), None)
}

/// Whether the process was ended by SIGKILL.
pub(crate) fn killed(status: &ExitStatus) -> bool {
    const SIGKILL: i32 = 9;
    status.signal() == Some(SIGKILL)
}
