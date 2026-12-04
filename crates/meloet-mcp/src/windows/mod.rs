//! meloet's port is the named pipe `\\.\pipe\meloet-ai-<SID>` of the user this bridge runs as
//! (docs/architecture.md 24-12). The bridge talks only to a pipe this user owns, and lets meloet
//! tell who it is but not act as it. Its two threads read and write at the same time: a pipe
//! opened for plain I/O does one operation at a time, so it is opened for overlapped I/O and
//! each operation is waited for by the thread that started it.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY,
    ERROR_PIPE_NOT_CONNECTED, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, OWNER_SECURITY_INFORMATION, PSID, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_OVERLAPPED, ReadFile, SECURITY_IDENTIFICATION, WriteFile,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcessToken};
use windows_sys::core::BOOL;

use crate::place::{Place, var};

/// How long a pipe whose instances are all taken is tried again: meloet makes the next one as
/// soon as one is taken.
const BUSY: Duration = Duration::from_secs(2);

/// The start of every pipe's name.
const PIPES: &str = r"\\.\pipe\";

/// A connection to meloet. A clone shares the pipe and waits on an event of its own.
pub struct Stream {
    pipe: Arc<OwnedHandle>,
    /// Set when an operation this clone started is over.
    done: OwnedHandle,
}

impl Stream {
    pub fn try_clone(&self) -> io::Result<Stream> {
        Ok(Stream {
            pipe: self.pipe.clone(),
            done: event()?,
        })
    }

    /// Starts an operation on the pipe and waits until it is over: the bytes it moved.
    fn wait(&self, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> BOOL) -> io::Result<usize> {
        let pipe = self.pipe.as_raw_handle();
        let mut overlapped = OVERLAPPED {
            hEvent: self.done.as_raw_handle(),
            ..OVERLAPPED::default()
        };
        if start(pipe, &mut overlapped) == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(e);
            }
        }
        let mut moved = 0;
        // SAFETY: `overlapped` and the operation's buffer outlive the operation: this waits
        // for its end.
        if unsafe { GetOverlappedResult(pipe, &overlapped, &mut moved, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(moved as usize)
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        loop {
            // SAFETY: `buf` holds `len` writable bytes until the read is over.
            let read = self.wait(|pipe, overlapped| unsafe {
                ReadFile(pipe, buf.as_mut_ptr(), len, null_mut(), overlapped)
            });
            return match read {
                // meloet wrote nothing: not the end.
                Ok(0) if len > 0 => continue,
                // meloet closed its end, or cut the connection.
                Err(e)
                    if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32)
                        || e.raw_os_error() == Some(ERROR_PIPE_NOT_CONNECTED as i32) =>
                {
                    Ok(0)
                }
                read => read,
            };
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = buf.len().min(u32::MAX as usize) as u32;
        // SAFETY: `buf` holds `len` bytes until the write is over.
        self.wait(|pipe, overlapped| unsafe {
            WriteFile(pipe, buf.as_ptr(), len, null_mut(), overlapped)
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A manual-reset event, not set.
fn event() -> io::Result<OwnedHandle> {
    // SAFETY: no name and no security attributes; the handle is owned from here on.
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just made, owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}

/// Opens the pipe at `path` when this user owns it; nothing is written to a pipe of another
/// owner.
pub fn connect(path: &Path) -> io::Result<Stream> {
    let until = Instant::now() + BUSY;
    let pipe = loop {
        let opened = (OpenOptions::new().read(true).write(true))
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(path);
        match opened {
            Ok(file) => break OwnedHandle::from(file),
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "{e} (the pipe lets only the user who runs meloet in: meloet runs as \
                         another user, or this bridge runs with fewer rights, in an app \
                         container or at a low integrity level)"
                    ),
                ));
            }
            Err(e) => return Err(e),
        }
    };
    let me = this_user()?;
    let owner = owner_of(&pipe)?;
    if owner != me {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "the pipe is not this user's: its owner is {}",
                sid_text(&owner).unwrap_or_else(|e| format!("not readable ({e})"))
            ),
        ));
    }
    Ok(Stream {
        pipe: Arc::new(pipe),
        done: event()?,
    })
}

/// The SID of the user this process runs as.
fn this_user() -> io::Result<Vec<u8>> {
    let mut token = null_mut();
    // SAFETY: the pseudo handle of this process needs no closing; `token` is writable.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned by nothing else.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut len = 0u32;
    // SAFETY: a size query: no buffer, `len` is writable. It fails, saying the size.
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut len) };
    // u64s: TOKEN_USER holds a pointer, so the buffer is aligned for one.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buffer` holds at least `len` writable bytes.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            len,
            &mut len,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID is inside the buffer.
    unsafe { sid_bytes((*(buffer.as_ptr() as *const TOKEN_USER)).User.Sid) }
}

/// The owner of what `handle` is open on.
fn owner_of(handle: &OwnedHandle) -> io::Result<Vec<u8>> {
    let mut owner: PSID = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: a live handle opened with read rights, which hold the right to read its owner;
    // the descriptor is freed below.
    let failed = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if failed != 0 {
        return Err(io::Error::from_raw_os_error(failed as i32));
    }
    // SAFETY: on success `owner` points into `descriptor`, freed once after it is read.
    unsafe {
        let bytes = sid_bytes(owner);
        LocalFree(descriptor);
        bytes
    }
}

/// The bytes of the SID at `sid`.
///
/// # Safety
///
/// `sid` is null or points at a SID that stays alive during the call.
unsafe fn sid_bytes(sid: PSID) -> io::Result<Vec<u8>> {
    // SAFETY: IsValidSid reads only what the SID's own head says it holds, as long as
    // GetLengthSid says.
    unsafe {
        if sid.is_null() || IsValidSid(sid) == 0 {
            return Err(io::Error::other("no valid SID"));
        }
        Ok(std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize).to_vec())
    }
}

/// `S-1-5-21-…` of a whole SID.
fn sid_text(sid: &[u8]) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: `sid` is a whole SID (from `sid_bytes`); `text` is writable and freed below.
    if unsafe { ConvertSidToStringSidW(sid.as_ptr() as PSID, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `text` is a NUL-terminated wide string, read before it is freed once.
    unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let made = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(made)
    }
}

/// Who this bridge runs as, for the report.
pub fn who() -> String {
    match this_user().and_then(|sid| sid_text(&sid)) {
        Ok(sid) => format!("user={sid}"),
        Err(_) => "user=(unknown)".to_owned(),
    }
}

/// What is at a pipe's path that could not be connected to, from the list of pipes: opening
/// it to look would connect to it.
pub fn seen(path: &Path) -> String {
    let Some(name) = path.file_name() else {
        return "the path names no pipe".to_owned();
    };
    let there = |p: io::Result<std::fs::DirEntry>| {
        p.is_ok_and(|p| p.file_name().eq_ignore_ascii_case(name))
    };
    match std::fs::read_dir(PIPES).map(|mut pipes| pipes.any(there)) {
        Ok(true) => "a pipe of that name is there".to_owned(),
        Ok(false) => "no pipe of that name is there".to_owned(),
        Err(e) => format!("the pipes could not be listed ({:?}: {e})", e.kind()),
    }
}

/// Why [`places`] has none.
pub const NO_PLACE: &str = "the user this bridge runs as could not be read";

/// The pipe `MELOET_AI_PIPE` names (only a name under `\\.\pipe\` is taken), else this user's.
pub fn places() -> Vec<Place> {
    let named = var("MELOET_AI_PIPE")
        .filter(|n| (n.get(..PIPES.len())).is_some_and(|p| p.eq_ignore_ascii_case(PIPES)));
    if let Some(named) = named {
        return vec![Place {
            path: PathBuf::from(named),
            from: "MELOET_AI_PIPE",
        }];
    }
    let users = this_user().and_then(|sid| sid_text(&sid));
    (users.ok().into_iter())
        .map(|sid| Place {
            path: PathBuf::from(format!("{PIPES}meloet-ai-{sid}")),
            from: "the user's SID",
        })
        .collect()
}

/// The variables the report names: those always shown, and those shown only when set.
pub fn report_vars() -> (&'static [&'static str], &'static [&'static str]) {
    (&["USERNAME", "USERPROFILE", "PATH"], &["MELOET_AI_PIPE"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pipe_is_named_after_this_user() {
        let pipe = places().remove(0);
        let sid = (pipe.path.to_str().unwrap())
            .strip_prefix(r"\\.\pipe\meloet-ai-S-1-")
            .unwrap();
        assert!(
            sid.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
            "{sid}"
        );
        assert!(who().starts_with("user=S-1-"), "{}", who());
    }

    #[test]
    fn a_pipe_that_is_not_there_is_not_found() {
        let path = PathBuf::from(format!(r"{PIPES}k10ai-mcp-{}-none", std::process::id()));
        let e = connect(&path).err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::NotFound, "{e}");
        assert_eq!(seen(&path), "no pipe of that name is there");
    }
}
