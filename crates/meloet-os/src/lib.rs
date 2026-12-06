//! What meloet asks of the operating system that several crates share: the clock every
//! process agrees on, sleeping on a word of memory, writing a file whole, meloet's folders,
//! whether a process is still there, a real-time priority for a thread, the user this process
//! runs as, and the file of a local socket.
//!
//! The modules here are the same on every OS, but `com` (COM on a thread and the blocks COM
//! hands over), which only Windows has. The work is done in `linux/` or `windows/`, and
//! only the one of the OS being built is compiled. What an OS does not have yet answers
//! [`unsupported`] (`std::io::ErrorKind::Unsupported`); where a function has no error to
//! give, its documentation says what it answers instead.

#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("meloet-os is written for Linux and Windows only");

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

pub mod clock;
pub mod dirs;
pub mod fs;
pub mod futex;
pub mod process;
pub mod rt;
pub mod socket;
pub mod user;

#[cfg(windows)]
pub use windows::com;

/// The error of what this OS does not have (yet).
pub fn unsupported() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, "not supported on this OS")
}
