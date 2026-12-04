//! The lock is an `flock`: the kernel lets it go with the process, so a socket left by a meloet
//! that was killed is no question. The socket is a Unix socket; who connects is told by
//! `SO_PEERCRED`.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

pub type Listener = UnixListener;
pub type Stream = UnixStream;

/// `None`: another process holds it.
pub fn take_lock(path: &Path) -> io::Result<Option<File>> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    // SAFETY: the descriptor is open for as long as `file` lives.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    let e = io::Error::last_os_error();
    if e.kind() == ErrorKind::WouldBlock {
        Ok(None)
    } else {
        Err(e)
    }
}

/// Binds `path`. The umask is not touched (it is the whole process's): the socket is narrowed
/// to 0600 right after it is made, and until then the 0700 folder keeps everyone else out.
pub fn bind(path: &Path) -> io::Result<Listener> {
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub fn connect(path: &Path) -> io::Result<Stream> {
    UnixStream::connect(path)
}

/// The user on the other end.
pub fn peer_uid(stream: &Stream) -> io::Result<u32> {
    // SAFETY: `ucred` is plain data; getsockopt writes at most `len` bytes into it.
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let done = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if done == 0 {
        Ok(cred.uid)
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The first meloet runs somewhere else: the path is made whole here.
pub fn full_path(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// A path from the bytes [`std::ffi::OsStr::as_encoded_bytes`] gave.
pub fn path_of(bytes: Vec<u8>) -> Option<PathBuf> {
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

/// The token the desktop gave for bringing a window to the front: Wayland's xdg-activation
/// (`XDG_ACTIVATION_TOKEN`), else X11's startup notification (`DESKTOP_STARTUP_ID`).
pub fn activation_token() -> Option<String> {
    token_in(|name| std::env::var_os(name))
}

/// An empty value, or one that is not text, is none.
fn token_in(var: impl Fn(&str) -> Option<OsString>) -> Option<String> {
    ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .into_iter()
        .find_map(|name| var(name)?.into_string().ok().filter(|t| !t.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_of(wayland: Option<&[u8]>, x11: Option<&[u8]>) -> Option<String> {
        token_in(|name| {
            let value = match name {
                "XDG_ACTIVATION_TOKEN" => wayland,
                "DESKTOP_STARTUP_ID" => x11,
                _ => None,
            };
            value.map(|v| OsString::from_vec(v.to_vec()))
        })
    }

    #[test]
    fn the_activation_token_is_the_first_one_set() {
        let some = |t: &str| Some(t.to_owned());
        assert_eq!(token_of(Some(b"w"), Some(b"x")), some("w"));
        assert_eq!(token_of(None, Some(b"x")), some("x"), "X11");
        assert_eq!(token_of(Some(b""), Some(b"x")), some("x"), "empty");
        assert_eq!(token_of(Some(b"\xff"), Some(b"x")), some("x"), "not text");
        assert_eq!(token_of(Some(b""), Some(b"")), None);
        assert_eq!(token_of(None, None), None, "unset");
    }
}
