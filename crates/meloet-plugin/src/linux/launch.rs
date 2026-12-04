use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::launch::Handed;

/// A descriptor of this process.
pub(crate) type Handle = OwnedFd;

/// A stream socket of a pair.
pub(crate) type Channel = UnixStream;

impl AsFd for crate::launch::Channel {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

/// A copy of `fd` for the child's standard input, output or error.
pub(crate) fn hand(fd: BorrowedFd<'_>) -> io::Result<Stdio> {
    Ok(Stdio::from(fd.try_clone_to_owned()?))
}

pub(crate) fn hand_channel(channel: &Channel) -> io::Result<Stdio> {
    hand(channel.as_fd())
}

pub(crate) fn hand_file(file: &File) -> io::Result<Stdio> {
    hand(file.as_fd())
}

pub(crate) fn pair() -> io::Result<(Channel, Channel)> {
    UnixStream::pair()
}

pub(crate) fn set_read_timeout(channel: &Channel, timeout: Option<Duration>) -> io::Result<()> {
    channel.set_read_timeout(timeout)
}

pub(crate) fn set_write_timeout(channel: &Channel, timeout: Option<Duration>) -> io::Result<()> {
    channel.set_write_timeout(timeout)
}

#[inline]
pub(crate) fn read(channel: &mut Channel, buf: &mut [u8]) -> io::Result<usize> {
    channel.read(buf)
}

#[inline]
pub(crate) fn write(channel: &mut Channel, buf: &[u8]) -> io::Result<usize> {
    channel.write(buf)
}

#[inline]
pub(crate) fn flush(channel: &mut Channel) -> io::Result<()> {
    channel.flush()
}

pub(crate) fn read_now(channel: &Channel, buf: &mut [u8]) -> io::Result<usize> {
    // SAFETY: `buf` is writable for its whole length.
    let n = unsafe {
        libc::recv(
            channel.as_raw_fd(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            libc::MSG_DONTWAIT,
        )
    };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(n as usize)
}

pub(crate) fn write_now(channel: &Channel, buf: &[u8]) -> io::Result<usize> {
    // SAFETY: `buf` is readable for its whole length.
    let n = unsafe {
        libc::send(
            channel.as_raw_fd(),
            buf.as_ptr().cast(),
            buf.len(),
            libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
        )
    };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(n as usize)
}

pub(crate) fn channel_from(handle: Handle) -> Channel {
    UnixStream::from(handle)
}

pub(crate) fn file_from(handle: Handle) -> File {
    File::from(handle)
}

pub(crate) fn spawn(command: &mut Command) -> io::Result<Child> {
    command.spawn()
}

pub(crate) fn low_priority() {
    // SAFETY: a plain system call.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
}

pub(crate) fn wait_readable(channel: &Channel, timeout: Duration) -> bool {
    poll_in(channel.as_fd(), timeout)
}

pub(crate) fn wait_writable(channel: &Channel, timeout: Duration) -> bool {
    poll_for(channel.as_fd(), libc::POLLOUT, timeout)
}

/// Waits until `fd` has something to read, or its other end closed. False when `timeout`
/// passed first.
fn poll_in(fd: BorrowedFd<'_>, timeout: Duration) -> bool {
    poll_for(fd, libc::POLLIN, timeout)
}

/// Waits until `fd` is ready for `events`, or its other end closed or broke. False when
/// `timeout` passed first.
fn poll_for(fd: BorrowedFd<'_>, events: libc::c_short, timeout: Duration) -> bool {
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events,
        revents: 0,
    };
    let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
    // SAFETY: one valid pollfd.
    unsafe { libc::poll(&mut poll, 1, ms) > 0 }
}

pub(crate) struct PidFd(OwnedFd);

impl PidFd {
    pub(crate) fn open(pid: u32) -> io::Result<PidFd> {
        // SAFETY: a plain system call; the descriptor it returns is ours alone. It is
        // close-on-exec by itself.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: just opened, owned by nothing else.
        Ok(PidFd(unsafe { OwnedFd::from_raw_fd(fd as RawFd) }))
    }

    pub(crate) fn exited(&self, timeout: Duration) -> bool {
        poll_in(self.0.as_fd(), timeout)
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        // SAFETY: a plain system call on a descriptor this owns.
        let done = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.0.as_raw_fd(),
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            )
        };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

pub(crate) fn take_stdio(log: bool) -> Handed {
    // SAFETY: plain descriptor calls; a failure leaves the descriptor as it was. The copies
    // are above 2, close-on-exec and owned by nothing else.
    unsafe {
        let take = |fd: RawFd| {
            let copy = libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3);
            (copy >= 0).then(|| crate::launch::Handle(OwnedFd::from_raw_fd(copy)))
        };
        let handed = Handed {
            input: take(0),
            output: take(1),
        };
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
        if null >= 0 {
            libc::dup2(null, 0);
        }
        let out = if log { 2 } else { null };
        if out >= 0 {
            libc::dup2(out, 1);
            libc::dup2(out, 2);
        }
        if null > 2 {
            libc::close(null);
        }
        handed
    }
}

pub(crate) fn is_socket(fd: &Handle) -> bool {
    // SAFETY: fstat fills the zeroed struct or fails.
    unsafe {
        let mut stat: libc::stat = std::mem::zeroed();
        libc::fstat(fd.as_raw_fd(), &mut stat) == 0 && stat.st_mode & libc::S_IFMT == libc::S_IFSOCK
    }
}

pub(crate) fn die_with_parent(parent: Option<u32>) {
    // SAFETY: plain calls.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        if parent.is_some_and(|pid| libc::getppid() as u32 != pid) {
            libc::_exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_low_priority_is_the_calling_threads_and_of_what_it_starts() {
        // SAFETY: a plain system call.
        let nice = || unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
        let before = nice();
        let lowered = std::thread::spawn(move || {
            crate::launch::low_priority();
            (nice(), std::thread::spawn(nice).join().unwrap())
        });
        assert_eq!(lowered.join().unwrap(), (19, 19));
        assert_eq!(nice(), before);
    }
}
