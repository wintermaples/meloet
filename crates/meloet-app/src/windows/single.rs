//! The lock is a byte-range lock (`LockFileEx`) on `app.lock`: it goes with the handle, so with
//! the process, as an `flock` does. The socket is a named pipe,
//! `\\.\pipe\meloet-app-<SID>-<hash of the socket's path>`: this user owns it and is the only one
//! let in, no other PC may open it, and its first instance must be the first of its name. An empty
//! file at the socket's path says that the first one listens; `First::end` takes it away. Who
//! connects is told by the client's token; a later meloet talks only to a pipe this user owns,
//! and lets the first one bring its window to the front.
//!
//! A pipe has no backlog: several instances wait at a time, so that later meloets started
//! together (songs opened at once) each find one while the first is still starting. One write is
//! one message: the later meloet's whole hand-over, then the first one's answer.

use std::cell::Cell;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_LOCK_VIOLATION,
    ERROR_MORE_DATA, ERROR_OPERATION_ABORTED, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED,
    ERROR_SHARING_VIOLATION, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::{RevertToSelf, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_READ, FILE_SHARE_WRITE, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY,
    LockFileEx, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, ImpersonateNamedPipeClient,
    PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, INFINITE, OpenThreadToken, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows_sys::core::BOOL;

/// Instances waiting for a client at a time.
const WAITING: usize = 8;
/// What each end of an instance holds: more than the longest hand-over the first one reads, so
/// that a later meloet's write is over before the first one reads it.
const BUFFER: u32 = 80 * 1024;
/// How long a pipe of the same name closed a moment ago may keep the name (its thread lets its
/// instances go once it sees the stop), and how long another program may keep the lock's file
/// open without sharing it (a scan).
const LET_GO: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_millis(10);

/// The pipe of a first meloet. A clone shares it.
pub struct Listener {
    pool: Arc<Pool>,
    /// The one `bind` made: dropped, it stops the pool, the `incoming` of its clones included.
    made: bool,
}

impl Listener {
    pub fn try_clone(&self) -> io::Result<Listener> {
        Ok(Listener {
            pool: self.pool.clone(),
            made: false,
        })
    }

    /// The connections, one at a time, until the listener `bind` made is dropped.
    pub fn incoming(&self) -> impl Iterator<Item = io::Result<Stream>> + '_ {
        std::iter::from_fn(|| self.pool.accept())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.made {
            // SAFETY: a live event of the pool.
            unsafe { SetEvent(self.pool.stop.as_raw_handle()) };
        }
    }
}

/// The instances that wait for a client.
struct Pool {
    name: String,
    /// Set when the listener `bind` made is dropped.
    stop: OwnedHandle,
    waiting: Mutex<Vec<Waiting>>,
}

impl Pool {
    /// The next client; `None` once stopped.
    fn accept(&self) -> Option<io::Result<Stream>> {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            // SAFETY: a live event; a wait of no time.
            if unsafe { WaitForSingleObject(self.stop.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
                return None;
            }
            let mut failed = None;
            while waiting.len() < WAITING {
                match Waiting::new(&self.name, false) {
                    Ok(one) => waiting.push(one),
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            // A client that came and went before it was listened for is let go of.
            waiting.retain_mut(|one| one.listen().is_ok());
            if waiting.is_empty() {
                return Some(Err(failed.unwrap_or_else(|| {
                    io::Error::other("no instance of the pipe could be made")
                })));
            }
            let events: Vec<HANDLE> = std::iter::once(self.stop.as_raw_handle())
                .chain(waiting.iter().map(Waiting::event))
                .collect();
            // SAFETY: live events, fewer than MAXIMUM_WAIT_OBJECTS (64).
            let woke = unsafe {
                WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, INFINITE)
            };
            match woke.wrapping_sub(WAIT_OBJECT_0) as usize {
                0 => return None,
                index if index < events.len() => {
                    if let Some(pipe) = waiting.swap_remove(index - 1).connected() {
                        return Some(Ok(Stream::of(pipe, true)));
                    }
                }
                _ => return Some(Err(io::Error::last_os_error())),
            }
        }
    }
}

/// An instance of the pipe, waiting for a client.
struct Waiting {
    /// `None` once handed on.
    pipe: Option<Pipe>,
    connect: Box<OVERLAPPED>,
    /// The thread that listens has asked for a client: a connect started on a thread that ends
    /// before a client comes would be called off with it.
    asked: bool,
    /// The connect is going on: it is called off before `connect` is freed.
    pending: bool,
}

// SAFETY: the OVERLAPPED is read and written only by the operation it is given to and by its
// owner, which waits for the operation's end before freeing it; its event is a handle.
unsafe impl Send for Waiting {}

impl Waiting {
    fn new(name: &str, first: bool) -> io::Result<Waiting> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let attributes = meloet_os::user::only_this_user()?;
        let open = PIPE_ACCESS_DUPLEX
            | FILE_FLAG_OVERLAPPED
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // SAFETY: `wide` is NUL-terminated; `attributes` points at a descriptor that lives as
        // long as the process.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                open,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a handle just made, owned by nothing else.
        let pipe = Pipe::of(unsafe { OwnedHandle::from_raw_handle(handle) })?;
        let connect = Box::new(OVERLAPPED {
            hEvent: pipe.done.as_raw_handle(),
            ..OVERLAPPED::default()
        });
        Ok(Waiting {
            pipe: Some(pipe),
            connect,
            asked: false,
            pending: false,
        })
    }

    /// Asks for a client, once; the event is set when one is there. A client may have come
    /// already: an instance takes one before it is asked.
    fn listen(&mut self) -> io::Result<()> {
        if self.asked {
            return Ok(());
        }
        let Some(pipe) = &self.pipe else {
            return Err(ErrorKind::NotConnected.into());
        };
        self.asked = true;
        // SAFETY: `connect` lives in a box that is freed only after the connect is over (`Drop`).
        if unsafe { ConnectNamedPipe(pipe.handle.as_raw_handle(), &mut *self.connect) } != 0 {
            // SAFETY: a live event.
            unsafe { SetEvent(pipe.done.as_raw_handle()) };
            return Ok(());
        }
        let e = io::Error::last_os_error();
        match code(&e) {
            Some(ERROR_IO_PENDING) => {
                self.pending = true;
                Ok(())
            }
            Some(ERROR_PIPE_CONNECTED) => {
                // SAFETY: a live event.
                unsafe { SetEvent(pipe.done.as_raw_handle()) };
                Ok(())
            }
            _ => Err(e),
        }
    }

    /// The pipe's event, which the connect sets.
    fn event(&self) -> HANDLE {
        self.connect.hEvent
    }

    /// The instance with its client, once its event is set; `None` when the client went.
    fn connected(mut self) -> Option<Pipe> {
        if self.pending {
            let pipe = self.pipe.as_ref()?;
            let mut moved = 0;
            // SAFETY: `connect` is the connect's own; no waiting.
            let over = unsafe {
                GetOverlappedResult(pipe.handle.as_raw_handle(), &*self.connect, &mut moved, 0)
            };
            if over == 0 && code(&io::Error::last_os_error()) == Some(ERROR_IO_INCOMPLETE) {
                return None;
            }
            self.pending = false;
            if over == 0 {
                return None;
            }
        }
        self.pipe.take()
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let (true, Some(pipe)) = (self.pending, &self.pipe) {
            let handle = pipe.handle.as_raw_handle();
            let mut moved = 0;
            // SAFETY: `connect` is the connect's own; this waits for its end before it is freed.
            unsafe {
                CancelIoEx(handle, &*self.connect);
                GetOverlappedResult(handle, &*self.connect, &mut moved, 1);
            }
        }
    }
}

/// One end of the pipe, opened for overlapped I/O, and the event its operations set when over.
struct Pipe {
    handle: OwnedHandle,
    done: OwnedHandle,
}

impl Pipe {
    fn of(handle: OwnedHandle) -> io::Result<Pipe> {
        // SAFETY: no name and no security attributes: a manual-reset event, not set.
        let done = unsafe { CreateEventW(null(), 1, 0, null()) };
        if done.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe {
            handle,
            // SAFETY: a handle just made, owned by nothing else.
            done: unsafe { OwnedHandle::from_raw_handle(done) },
        })
    }

    /// Starts an operation and waits for its end, no longer than `limit`: what it moved, and
    /// whether the message it read has more. When the time is up it is called off; what it did
    /// by then still counts.
    fn run(
        &self,
        limit: Option<Duration>,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> BOOL,
    ) -> io::Result<(usize, bool)> {
        let handle = self.handle.as_raw_handle();
        let mut overlapped = OVERLAPPED {
            hEvent: self.done.as_raw_handle(),
            ..OVERLAPPED::default()
        };
        if start(handle, &mut overlapped) == 0 {
            let e = io::Error::last_os_error();
            if !matches!(code(&e), Some(ERROR_IO_PENDING | ERROR_MORE_DATA)) {
                return Err(e);
            }
        }
        // SAFETY: a live event.
        let late = unsafe { WaitForSingleObject(self.done.as_raw_handle(), millis(limit)) }
            != WAIT_OBJECT_0;
        if late {
            // SAFETY: `overlapped` is the operation's own, alive until its end below.
            unsafe { CancelIoEx(handle, &overlapped) };
        }
        let mut moved = 0;
        // SAFETY: this waits for the operation's end, so `overlapped` and the operation's
        // buffer outlive it.
        if unsafe { GetOverlappedResult(handle, &overlapped, &mut moved, 1) } != 0 {
            return Ok((moved as usize, false));
        }
        let e = io::Error::last_os_error();
        match code(&e) {
            Some(ERROR_MORE_DATA) => Ok((moved as usize, true)),
            Some(ERROR_OPERATION_ABORTED) if late => Err(io::Error::new(
                ErrorKind::TimedOut,
                "the other meloet did not answer in time",
            )),
            _ => Err(e),
        }
    }
}

/// A connection: a later meloet's end in byte mode, the first one's in message mode.
pub struct Stream {
    pipe: Pipe,
    /// The first one's end: the one message it reads is the whole hand-over.
    messages: bool,
    message_read: bool,
    read_timeout: Cell<Option<Duration>>,
    write_timeout: Cell<Option<Duration>>,
}

impl Stream {
    fn of(pipe: Pipe, messages: bool) -> Stream {
        Stream {
            pipe,
            messages,
            message_read: false,
            read_timeout: Cell::new(None),
            write_timeout: Cell::new(None),
        }
    }

    pub fn set_read_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        self.read_timeout.set(checked(limit)?);
        Ok(())
    }

    pub fn set_write_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        self.write_timeout.set(checked(limit)?);
        Ok(())
    }

    /// The hand-over is one write, one message: the first one has read it whole without an end
    /// being said.
    pub fn shutdown(&self, _: Shutdown) -> io::Result<()> {
        Ok(())
    }
}

/// No time at all is refused, as std's sockets refuse it.
fn checked(limit: Option<Duration>) -> io::Result<Option<Duration>> {
    match limit {
        Some(time) if time.is_zero() => Err(io::Error::new(
            ErrorKind::InvalidInput,
            "a timeout of no time",
        )),
        limit => Ok(limit),
    }
}

fn millis(limit: Option<Duration>) -> u32 {
    limit.map_or(INFINITE, |time| {
        (time.as_millis()).clamp(1, u128::from(INFINITE - 1)) as u32
    })
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.message_read {
            return Ok(0);
        }
        let len = buf.len().min(u32::MAX as usize) as u32;
        // SAFETY: `buf` holds `len` writable bytes until the read is over (`run` waits for it).
        let read = self
            .pipe
            .run(self.read_timeout.get(), |pipe, overlapped| unsafe {
                ReadFile(pipe, buf.as_mut_ptr(), len, null_mut(), overlapped)
            });
        match read {
            Ok((moved, more)) => {
                self.message_read = self.messages && !more;
                Ok(moved)
            }
            // The other end closed, or cut the connection.
            Err(e) if matches!(code(&e), Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED)) => {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = buf.len().min(u32::MAX as usize) as u32;
        // SAFETY: `buf` holds `len` bytes until the write is over (`run` waits for it).
        let (moved, _) = self
            .pipe
            .run(self.write_timeout.get(), |pipe, overlapped| unsafe {
                WriteFile(pipe, buf.as_ptr(), len, null_mut(), overlapped)
            })?;
        Ok(moved)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn code(e: &io::Error) -> Option<u32> {
    e.raw_os_error().map(|code| code as u32)
}

/// `\\.\pipe\meloet-app-<SID>-<16 hex digits>`: the digits are FNV-1a of the socket's path as it
/// is given (both sides take it from the same folder), so that tests in other folders do not
/// meet.
fn pipe_name(socket: &Path) -> io::Result<String> {
    let user = meloet_os::user::sid_text()
        .ok_or_else(|| io::Error::other("the user of this process is unknown"))?;
    let hash = (socket.as_os_str().as_encoded_bytes().iter())
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    Ok(format!(r"\\.\pipe\meloet-app-{user}-{hash:016x}"))
}

/// `None`: another process holds it.
pub fn take_lock(path: &Path) -> io::Result<Option<File>> {
    let file = open_lock(path)?;
    let mut range = OVERLAPPED::default();
    // SAFETY: a live handle opened for synchronous I/O, so the call is over when it returns;
    // `range` (its start, 0) lives through it.
    let locked = unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut range,
        )
    };
    if locked != 0 {
        return Ok(Some(file));
    }
    let e = io::Error::last_os_error();
    match code(&e) {
        Some(ERROR_LOCK_VIOLATION) => Ok(None),
        _ => Err(e),
    }
}

/// The lock's file, which nobody may delete or rename while it is open; a link in its place is
/// opened itself, not followed.
fn open_lock(path: &Path) -> io::Result<File> {
    let until = Instant::now() + LET_GO;
    loop {
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path);
        match opened {
            Err(e) if code(&e) == Some(ERROR_SHARING_VIOLATION) && Instant::now() < until => {
                std::thread::sleep(AGAIN);
            }
            opened => return opened,
        }
    }
}

/// Makes the pipe's first instances and the file at `path` that says they are there. A name a
/// pipe of this meloet let go of a moment ago is waited for.
pub fn bind(path: &Path) -> io::Result<Listener> {
    let name = pipe_name(path)?;
    let until = Instant::now() + LET_GO;
    let first = loop {
        match Waiting::new(&name, true) {
            Ok(first) => break first,
            Err(e) if e.kind() == ErrorKind::PermissionDenied && Instant::now() < until => {
                std::thread::sleep(AGAIN);
            }
            Err(e) => return Err(e),
        }
    };
    let mut waiting = vec![first];
    while waiting.len() < WAITING {
        match Waiting::new(&name, false) {
            Ok(one) => waiting.push(one),
            Err(_) => break,
        }
    }
    // SAFETY: no name and no security attributes: a manual-reset event, not set.
    let stop = unsafe { CreateEventW(null(), 1, 0, null()) };
    if stop.is_null() {
        return Err(io::Error::last_os_error());
    }
    let pool = Pool {
        name,
        // SAFETY: a handle just made, owned by nothing else.
        stop: unsafe { OwnedHandle::from_raw_handle(stop) },
        waiting: Mutex::new(waiting),
    };
    OpenOptions::new().write(true).create_new(true).open(path)?;
    Ok(Listener {
        pool: Arc::new(pool),
        made: true,
    })
}

/// Opens the first one's pipe, when the file at `path` says that it listens and this user owns
/// the pipe; nothing is written to a pipe of another owner.
pub fn connect(path: &Path) -> io::Result<Stream> {
    fs::symlink_metadata(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_OVERLAPPED)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe_name(path)?)?;
    let pipe = OwnedHandle::from(file);
    let me = meloet_os::user::sid()
        .ok_or_else(|| io::Error::other("the user of this process is unknown"))?;
    if meloet_os::user::owner_of(pipe.as_handle())? != me {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "the pipe is not this user's",
        ));
    }
    let_to_front(&pipe);
    Ok(Stream::of(Pipe::of(pipe)?, false))
}

/// Lets the first one bring its window to the front: Windows lets the program the person just
/// started do it, and that program may hand it on. Without it the first one's window may only
/// flash in the taskbar.
fn let_to_front(pipe: &OwnedHandle) {
    let mut first = 0;
    // SAFETY: a live pipe handle; `first` is writable.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut first) } != 0 {
        // SAFETY: a plain call; it fails when this process may not bring a window forward itself.
        unsafe { AllowSetForegroundWindow(first) };
    }
}

/// The user on the other end: this user's number when the client's token is of this user (the
/// SIDs compared whole), else an error.
pub fn peer_uid(stream: &Stream) -> io::Result<u32> {
    let me = meloet_os::user::sid()
        .ok_or_else(|| io::Error::other("the user of this process is unknown"))?;
    match client_sid(&stream.pipe.handle)? == me {
        true => Ok(meloet_os::user::id()),
        false => Err(io::Error::new(ErrorKind::PermissionDenied, "another user")),
    }
}

/// The SID of the user who opened the client end. The thread acts as the client only to open
/// its token, at the level the client allowed (identification).
fn client_sid(pipe: &OwnedHandle) -> io::Result<Vec<u8>> {
    // SAFETY: a live pipe handle with a client connected.
    if unsafe { ImpersonateNamedPipeClient(pipe.as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut token = null_mut();
    // SAFETY: `token` is writable; the token is opened as this process, not as the client.
    let opened = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token) } != 0;
    let failed = io::Error::last_os_error();
    // SAFETY: a plain call.
    if unsafe { RevertToSelf() } == 0 {
        // Going on would run this thread as its client: the thread ends here.
        panic!(
            "meloet cannot stop acting as a later meloet: {}",
            io::Error::last_os_error()
        );
    }
    if !opened {
        return Err(failed);
    }
    // SAFETY: a handle just opened, owned by nothing else.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    meloet_os::user::token_sid(token.as_handle())
}

/// The path made whole, links not followed: `canonicalize` gives `\\?\C:\…` (`\\?\UNC\…` on a
/// share), not the path the PC's file window gives for the same song.
pub fn full_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A path from the bytes [`std::ffi::OsStr::as_encoded_bytes`] gave in a later meloet: WTF-8,
/// the UTF-8 of the path's UTF-16 in which a surrogate without its pair (NTFS takes any UTF-16)
/// has three bytes of its own. Read here, not by `OsStr::from_encoded_bytes_unchecked`, which
/// takes only bytes of this very build. `None` when they are not WTF-8.
pub fn path_of(bytes: Vec<u8>) -> Option<PathBuf> {
    let mut wide: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut rest = &bytes[..];
    loop {
        let valid = match std::str::from_utf8(rest) {
            Ok(text) => {
                wide.extend(text.encode_utf16());
                break;
            }
            Err(e) => e.valid_up_to(),
        };
        let (text, odd) = rest.split_at(valid);
        wide.extend(std::str::from_utf8(text).ok()?.encode_utf16());
        let unit = match *odd {
            [0xED, high @ 0xA0..=0xBF, low @ 0x80..=0xBF, ..] => {
                0xD000 | (u16::from(high & 0x3F) << 6) | u16::from(low & 0x3F)
            }
            _ => return None,
        };
        // A lead and a trail one after the other are one character of four bytes in WTF-8.
        let after_lead = wide.last().is_some_and(|u| (0xD800..0xDC00).contains(u));
        if unit >= 0xDC00 && after_lead {
            return None;
        }
        wide.push(unit);
        rest = &odd[3..];
    }
    Some(PathBuf::from(OsString::from_wide(&wide)))
}

/// Windows has no such token: a later meloet lets the first one come to the front instead
/// (`connect`).
pub fn activation_token() -> Option<String> {
    None
}
