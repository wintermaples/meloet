//! Starting `meloet-plughost`, and what that process does first.
//!
//! ```text
//! meloet-plughost host [--offline] --parent <pid> [--log]
//! meloet-plughost scan <vst3|lv2> <bundle> [--skip <id>]... --parent <pid> [--log]
//! meloet-plughost.exe host --wine --wine-memory <path> --wine-wakes <path> [--offline] [--log]
//! meloet-plughost.exe scan vst3 <bundle> --wine [--skip <id>]... [--log]
//! ```
//!
//! The process gets what it is handed as its standard ones: `host` the control socket as
//! standard input and the shared memory as standard output, `scan` the socket it writes to as
//! standard output, and both, with `--log`, the log as standard error. The first thing the
//! process does is to move them away and to put `/dev/null` (or the log) in their place
//! ([`take_stdio`]), because plugins print to the standard ones. A "socket" here is a Unix
//! socket on Linux and a named pipe of this user on Windows; the shared memory is a memfd or
//! a section.
//!
//! On Linux nothing here runs between fork and exec (no `pre_exec`), so that `Command::spawn` uses
//! `posix_spawn`, which shares meloet's memory with the child until the exec. A fork would
//! copy the page tables of all of meloet's memory and make every page of it copy-on-write,
//! also the ones the audio thread writes to. What had to happen in between is done by the
//! child itself: [`die_with_parent`], [`low_priority`]. On Windows the child gets no console
//! window and is put in a job that ends with meloet, and [`die_with_parent`] watches the
//! parent besides.
//!
//! A `scan` and a `host --offline` run at a low priority ([`low_priority`]).
//!
//! With [`WINE`] the process is the Windows program that meloet on Linux starts under Wine
//! (`crate::wine`), and ends with 2 when it does not run under Wine. It gets no `--parent`:
//! a process id of Linux means nothing to Windows. Its control socket still comes as standard
//! input, a Unix socket of meloet's that Wine shows as a file and that the process reads and
//! writes with threads of its own (`Channel::from_wine`, `is_wine_socket`); the process
//! ends a second after that socket closes, in place of [`die_with_parent`]. The shared memory
//! and the wakes are not handed over but opened by their Windows paths ([`WINE_MEMORY`],
//! [`WINE_WAKES`]), and standard output is not used.
//!
//! `host` answers [`crate::wire`] requests on the control socket and runs plugins in the
//! slots of the shared memory until the socket closes. `scan` writes frames of
//! [`crate::wire::ScanOutput`]: `Hello` first, then one plugin after another, passing over the
//! ids `--skip` names, and ends after `Done` or `Broken`.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use crate::ipc::Mapping;
use crate::key::PluginFormat;
use crate::os;

/// The argument of `host` that makes the process one for an export.
pub const OFFLINE: &str = "--offline";

/// The argument that says the process runs under Wine (`crate::wine`). Without Wine under it,
/// the process ends with 2.
pub const WINE: &str = "--wine";
/// With [`WINE`]: the Windows path of the shared memory (`Z:\proc\<pid>\fd\<n>`).
pub const WINE_MEMORY: &str = "--wine-memory";
/// With [`WINE`]: the Windows path of the folder of the wakes' FIFOs.
pub const WINE_WAKES: &str = "--wine-wakes";

/// What this process was handed by its parent ([`take_stdio`]): a file descriptor on Linux,
/// a handle on Windows.
pub struct Handle(pub(crate) os::launch::Handle);

/// A socket between meloet and a host process: the control socket, or the one a scan
/// writes to. Bytes each way, in order.
pub struct Channel(pub(crate) os::launch::Channel);

impl Channel {
    /// Both ends of a new channel.
    pub fn pair() -> io::Result<(Channel, Channel)> {
        let (a, b) = os::launch::pair()?;
        Ok((Channel(a), Channel(b)))
    }

    /// How long a read waits; `None` waits for ever.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        os::launch::set_read_timeout(&self.0, timeout)
    }

    /// How long a write waits for room while the other end takes nothing; `None` waits for
    /// ever. A write that runs out of time fails with what it wrote before still sent.
    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        os::launch::set_write_timeout(&self.0, timeout)
    }

    /// Takes what has arrived, without waiting: 0 when the other end closed, an error of the
    /// kind [`io::ErrorKind::WouldBlock`] when nothing has arrived.
    pub fn read_now(&self, buf: &mut [u8]) -> io::Result<usize> {
        os::launch::read_now(&self.0, buf)
    }

    /// Sends what fits now, without waiting: how many bytes, or an error of the kind
    /// [`io::ErrorKind::WouldBlock`] when nothing fits.
    pub fn write_now(&self, buf: &[u8]) -> io::Result<usize> {
        os::launch::write_now(&self.0, buf)
    }
}

impl Read for Channel {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        os::launch::read(&mut self.0, buf)
    }
}

impl Write for Channel {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        os::launch::write(&mut self.0, buf)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        os::launch::flush(&mut self.0)
    }
}

/// The control socket a host process was handed.
impl From<Handle> for Channel {
    fn from(handle: Handle) -> Channel {
        Channel(os::launch::channel_from(handle.0))
    }
}

impl Channel {
    /// The control socket a host process under Wine was handed as its standard input: a
    /// Unix socket of meloet's, which Wine shows as a file.
    #[cfg(windows)]
    pub fn from_wine(handle: Handle) -> Channel {
        Channel(os::launch::wine_channel_from(handle.0))
    }
}

/// The socket a scan was handed, written as a file.
impl From<Handle> for File {
    fn from(handle: Handle) -> File {
        os::launch::file_from(handle.0)
    }
}

fn base(exe: &Path, mode: &str) -> Command {
    let mut command = Command::new(exe);
    command
        .arg(mode)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn finish(mut command: Command, log: Option<&File>) -> io::Result<Command> {
    command.arg("--parent").arg(std::process::id().to_string());
    if let Some(log) = log {
        command.arg("--log").stderr(os::launch::hand_file(log)?);
    }
    Ok(command)
}

/// The command for a host process. Spawn it from a thread that lives as long as the child
/// may: the child asks to be killed when the thread that spawned it ends
/// ([`die_with_parent`]).
///
/// The command owns copies of `control`, `memory` and `log` for the child's standard input,
/// output and error: drop the command once the child is spawned, or a socket handed over
/// never reads as closed.
///
/// `log`: where the process's standard output and standard error go (what plugins print);
/// `None` is `/dev/null`.
///
/// `offline`: the process is for an export (docs/architecture.md 22-11). It is said here and
/// not over the socket, because the process's audio thread starts, and asks for its
/// priority, before the first message.
pub fn host_command(
    exe: &Path,
    control: &Channel,
    memory: &Mapping,
    log: Option<&File>,
    offline: bool,
) -> io::Result<Command> {
    let mut command = base(exe, "host");
    if offline {
        command.arg(OFFLINE);
    }
    command
        .stdin(os::launch::hand_channel(&control.0)?)
        .stdout(memory.hand()?);
    finish(command, log)
}

/// The command that scans one bundle and writes what it found to `out`. The plugins whose ids
/// are in `skip` are not read. The child runs at a low priority ([`low_priority`]).
pub fn scan_command(
    exe: &Path,
    format: PluginFormat,
    bundle: &Path,
    skip: &[String],
    out: &Channel,
    log: Option<&File>,
) -> io::Result<Command> {
    let mut command = base(exe, "scan");
    command.arg(format.prefix()).arg(bundle);
    for id in skip {
        command.arg("--skip").arg(id);
    }
    command.stdout(os::launch::hand_channel(&out.0)?);
    finish(command, log)
}

/// Starts `command`, one child at a time in all of meloet. Under LLDB (CodeLLDB 1.12.3 in
/// VS Code) meloet stayed stopped for good when the scan's threads started children at the
/// same moment; gdb and no debugger were fine. A start takes about a millisecond.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    os::launch::spawn(command)
}

/// In a scanning child, in a host process for an export, and on meloet's thread of an
/// export: be the least urgent of the ordinary ones (nice 19). A scan or an export must not
/// take the processor from the screen, or from a playing host process that got no real-time
/// priority, while a person plays. Not `SCHED_IDLE`: a scan's time limit and an export's
/// watch for a plugin that hangs are wall-clock time, and on a busy PC an idle-class thread
/// may get no time at all and be taken for a plugin that hangs. meloet's audio thread is
/// real-time and is ahead of any ordinary process either way.
///
/// On Linux the nice value is a thread's (setpriority(2), BUGS): this is for the calling
/// thread, and for the threads and processes it starts from now on. A process calls it before
/// it starts a thread. On Windows it is the calling thread's priority only (a low one
/// of its class), and nothing started later takes it over.
pub fn low_priority() {
    os::launch::low_priority()
}

/// Waits until `channel` has something to read, or its other end closed. False when
/// `timeout` passed first.
pub fn wait_readable(channel: &Channel, timeout: Duration) -> bool {
    os::launch::wait_readable(&channel.0, timeout)
}

/// Windows: waits as `wait` does, with what tells of something to read among what it waits
/// for. `wait` is given the handle of an event that is signalled when something arrives on
/// `channel` (or its other end closes) and returns when it likes; it is not called when
/// something is there already. Whether `channel` has something to read, or closed. For a
/// thread that also waits for its window messages.
#[cfg(windows)]
pub fn wait_readable_with(
    channel: &Channel,
    wait: impl FnOnce(std::os::windows::io::RawHandle),
) -> bool {
    os::launch::wait_readable_with(&channel.0, wait)
}

/// Waits until `channel` has room for more, or its other end closed. False when `timeout`
/// passed first.
pub fn wait_writable(channel: &Channel, timeout: Duration) -> bool {
    os::launch::wait_writable(&channel.0, timeout)
}

/// A handle on a child process that stays the same process whatever happens to its pid.
/// Open it before the child is waited for.
pub struct PidFd(os::launch::PidFd);

impl PidFd {
    pub fn open(pid: u32) -> io::Result<PidFd> {
        os::launch::PidFd::open(pid).map(PidFd)
    }

    /// Whether the process has ended, waiting up to `timeout` for it.
    pub fn exited(&self, timeout: Duration) -> bool {
        self.0.exited(timeout)
    }

    /// Ends the process at once (SIGKILL, `TerminateProcess`). An error when it is gone
    /// already.
    pub fn kill(&self) -> io::Result<()> {
        self.0.kill()
    }
}

/// What the parent handed over as standard input and standard output.
pub struct Handed {
    pub input: Option<Handle>,
    pub output: Option<Handle>,
}

/// In the child, first of all: takes what the parent handed over as the standard ones, and
/// puts `/dev/null` (`NUL`) in their place: standard input, and standard output and
/// standard error unless `log`, which sends both to what came as standard error. Whatever a
/// plugin prints ends up there and nowhere else.
pub fn take_stdio(log: bool) -> Handed {
    os::launch::take_stdio(log)
}

/// Whether `handle` is a socket.
pub fn is_socket(handle: &Handle) -> bool {
    os::launch::is_socket(&handle.0)
}

/// Under Wine ([`WINE`]): whether `handle` is a Unix socket, as Wine shows one. The standard
/// error (the log) is told what Wine said the handle is.
#[cfg(windows)]
pub fn is_wine_socket(handle: &Handle) -> bool {
    os::launch::is_wine_socket(&handle.0)
}

/// In the child: be killed when the thread that started this process ends (on Windows: when
/// the process `parent` ends), so no host process is left behind by a meloet that crashed.
/// Ends the process at once if the parent is already gone (it went before this call).
pub fn die_with_parent(parent: Option<u32>) {
    os::launch::die_with_parent(parent)
}
