//! A channel as one end of a named pipe: bytes both ways through one handle, which a child
//! gets as a standard handle (`super::launch`). Both ends are opened for overlapped reads and
//! writes, so that each can be waited for with a time limit.
//!
//! - A read never leaves more than a wait for the first byte under way (a read of no bytes,
//!   which ends when something arrived or the other end closed), then takes what is there.
//! - A write is given to the pipe from memory the channel owns, at most [`CHUNK`] at a
//!   time, and counts as sent at once, as with a socket's buffer; while the pipe has no room
//!   for all of it, it stays under way and the next write has no room. What was given is
//!   never taken back while the channel lives: a write that is cancelled says nothing of the
//!   bytes the other end already took, and they would be sent twice.
//!
//! One thread at a time uses a channel.
//!
//! A host process under Wine gets a Unix socket of meloet's instead of a pipe; its channel is
//! in `super::wine::channel`.

use std::cell::{Cell, RefCell};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    PeekNamedPipe,
};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

use super::security::{UNNAMED, only_this_user};
use super::wine::channel::Channel as WineChannel;
use super::{Tag, wait_ms, wide};

/// What the pipe holds each way without a reader.
const BUFFER: u32 = 64 * 1024;
/// The most one write gives the pipe.
const CHUNK: usize = BUFFER as usize;
/// How long a channel that is let go of waits for its last write to reach the pipe.
const LAST_WRITE: Duration = Duration::from_secs(1);

/// A write given to the pipe. Boxed: the pipe keeps pointers to both parts while the write is
/// under way, wherever the channel moves.
struct Out {
    op: OVERLAPPED,
    data: Vec<u8>,
    under_way: bool,
}

/// A read of no bytes, which is over when the first byte arrives or the other end closes. One
/// under way when this is dropped (a wait that unwinds) is called off and waited for, so the
/// pipe never writes to `op` once it is gone. Not moved while a read is under way: the pipe
/// holds a pointer to `op`.
struct FirstByte {
    pipe: HANDLE,
    op: OVERLAPPED,
    nothing: [u8; 1],
    under_way: bool,
}

impl FirstByte {
    fn new(pipe: HANDLE, over: HANDLE) -> FirstByte {
        // SAFETY: an all-zero OVERLAPPED is a valid one.
        let mut op: OVERLAPPED = unsafe { std::mem::zeroed() };
        op.hEvent = over;
        FirstByte {
            pipe,
            op,
            nothing: [0],
            under_way: false,
        }
    }

    /// Starts the read: true while it is under way, false when it is over already.
    fn start(&mut self) -> bool {
        // SAFETY: a read of no bytes into `nothing`; `op` and `nothing` stay where they are
        // until the read is over (`call_off`, `drop`).
        self.under_way = unsafe {
            ReadFile(
                self.pipe,
                self.nothing.as_mut_ptr(),
                0,
                null_mut(),
                &mut self.op,
            ) == 0
                && GetLastError() == ERROR_IO_PENDING
        };
        self.under_way
    }

    /// Calls the read off and waits for its end: whether something arrived (or the other end
    /// closed) before it was called off.
    fn call_off(&mut self) -> bool {
        self.under_way = false;
        let mut read = 0;
        // SAFETY: the read of `op` on this pipe; GetOverlappedResult waits until it is over.
        unsafe {
            CancelIoEx(self.pipe, &self.op);
            GetOverlappedResult(self.pipe, &self.op, &mut read, 1) != 0
                || GetLastError() != ERROR_OPERATION_ABORTED
        }
    }
}

impl Drop for FirstByte {
    fn drop(&mut self) {
        if self.under_way {
            self.call_off();
        }
    }
}

/// A channel of a host process: a named pipe, or under Wine meloet's socket.
pub(crate) enum Channel {
    Pipe(Pipe),
    Wine(WineChannel),
}

pub(crate) struct Pipe {
    pipe: OwnedHandle,
    /// Signalled when the read under way is over; until reset by hand.
    read_over: io::Result<OwnedHandle>,
    /// The same for the write.
    write_over: io::Result<OwnedHandle>,
    read_timeout: Cell<Option<Duration>>,
    write_timeout: Cell<Option<Duration>>,
    out: RefCell<Box<Out>>,
}

// SAFETY: the pointers in `Out` are to memory the channel owns and to its own event; nothing
// of it belongs to a thread.
unsafe impl Send for Pipe {}

/// A new event, reset by hand and not signalled.
pub(crate) fn event() -> io::Result<OwnedHandle> {
    // SAFETY: no name, default security, reset by hand, not signalled; the result is checked.
    let event = unsafe { CreateEventW(UNNAMED, 1, 0, null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}

fn again(kept: &io::Result<OwnedHandle>) -> io::Result<HANDLE> {
    match kept {
        Ok(event) => Ok(event.as_raw_handle()),
        Err(e) => Err(io::Error::from(e.kind())),
    }
}

/// How long is left until `until`; `None` is for ever.
fn left(until: Option<Instant>) -> Option<Duration> {
    until.map(|until| until.saturating_duration_since(Instant::now()))
}

impl Pipe {
    fn new(pipe: OwnedHandle) -> Pipe {
        Pipe {
            pipe,
            read_over: event(),
            write_over: event(),
            read_timeout: Cell::new(None),
            write_timeout: Cell::new(None),
            out: RefCell::new(Box::new(Out {
                // SAFETY: an all-zero OVERLAPPED is a valid one.
                op: unsafe { std::mem::zeroed() },
                data: Vec::with_capacity(CHUNK),
                under_way: false,
            })),
        }
    }

    fn handle(&self) -> HANDLE {
        self.pipe.as_raw_handle()
    }

    /// The bytes that can be read now; an error once the other end closed and all was read.
    fn arrived(&self) -> io::Result<u32> {
        let mut arrived = 0;
        // SAFETY: only the count is asked for, into a live u32.
        let asked = unsafe {
            PeekNamedPipe(
                self.handle(),
                null_mut(),
                0,
                null_mut(),
                &mut arrived,
                null_mut(),
            )
        };
        if asked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(arrived)
    }

    /// Waits for the write under way, `limit` at most (`None`: for ever). True when none is
    /// under way any more; an error when it failed, and then what it held is lost.
    fn settle(&self, out: &mut Out, limit: Option<Duration>) -> io::Result<bool> {
        if !out.under_way {
            return Ok(true);
        }
        let over = again(&self.write_over)?;
        let ms = limit.map_or(INFINITE, wait_ms);
        // SAFETY: a live event.
        if unsafe { WaitForSingleObject(over, ms) } != WAIT_OBJECT_0 {
            return Ok(false);
        }
        out.under_way = false;
        let mut written = 0;
        // SAFETY: the write of `out.op` on this pipe is over; `written` is a live u32.
        if unsafe { GetOverlappedResult(self.handle(), &out.op, &mut written, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if (written as usize) < out.data.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        Ok(true)
    }

    pub(crate) fn read_now(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let arrived = match self.arrived() {
            Ok(0) => return Err(io::ErrorKind::WouldBlock.into()),
            Ok(arrived) => arrived,
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => return Ok(0),
            Err(e) => return Err(e),
        };
        let take = (arrived as usize).min(buf.len()) as u32;
        // SAFETY: an all-zero OVERLAPPED is a valid one.
        let mut op: OVERLAPPED = unsafe { std::mem::zeroed() };
        op.hEvent = again(&self.read_over)?;
        let mut read = 0;
        // SAFETY: `buf` is writable for `take` bytes. `op` and `buf` live until the read is
        // over: it is over when ReadFile says so, or else when GetOverlappedResult, which
        // waits for it, returns.
        unsafe {
            if ReadFile(self.handle(), buf.as_mut_ptr(), take, null_mut(), &mut op) == 0 {
                match GetLastError() {
                    ERROR_IO_PENDING => {}
                    ERROR_BROKEN_PIPE => return Ok(0),
                    code => return Err(io::Error::from_raw_os_error(code as i32)),
                }
            }
            if GetOverlappedResult(self.handle(), &op, &mut read, 1) == 0 {
                return match GetLastError() {
                    ERROR_BROKEN_PIPE => Ok(0),
                    code => Err(io::Error::from_raw_os_error(code as i32)),
                };
            }
        }
        Ok(read as usize)
    }

    /// `limit`: `None` waits for ever.
    fn readable(&self, limit: Option<Duration>) -> bool {
        if limit.is_some_and(|limit| limit.is_zero()) {
            // Closed or broken counts: the read that follows says so.
            return !matches!(self.arrived(), Ok(0));
        }
        self.readable_by(|over| {
            // SAFETY: a live event.
            unsafe { WaitForSingleObject(over, limit.map_or(INFINITE, wait_ms)) };
        })
    }

    /// Whether something arrived (or the other end closed) by the time `wait` returns.
    /// `wait` is given the event that is signalled when something arrives, to wait on it
    /// with whatever else it waits for; it is not called when something is there already.
    fn readable_by(&self, wait: impl FnOnce(HANDLE)) -> bool {
        if !matches!(self.arrived(), Ok(0)) {
            return true;
        }
        let Ok(over) = again(&self.read_over) else {
            return true;
        };
        let mut read = FirstByte::new(self.handle(), over);
        if !read.start() {
            return true;
        }
        wait(over);
        // SAFETY: a live event. Whatever `wait` did, it is looked at here.
        if unsafe { WaitForSingleObject(over, 0) } == WAIT_OBJECT_0 {
            read.under_way = false;
            return true;
        }
        read.call_off()
    }

    pub(crate) fn write_now(&self, buf: &[u8]) -> io::Result<usize> {
        let mut out = self.out.borrow_mut();
        if !self.settle(&mut out, Some(Duration::ZERO))? {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if buf.is_empty() {
            return Ok(0);
        }
        let give = buf.len().min(CHUNK);
        out.data.clear();
        out.data.extend_from_slice(&buf[..give]);
        // SAFETY: an all-zero OVERLAPPED is a valid one.
        out.op = unsafe { std::mem::zeroed() };
        out.op.hEvent = again(&self.write_over)?;
        let out = &mut **out;
        // SAFETY: `out.data` holds `give` bytes. `out` is boxed and neither freed nor changed
        // while the write is under way: `settle` and `drop` see to its end first.
        unsafe {
            if WriteFile(
                self.handle(),
                out.data.as_ptr(),
                give as u32,
                null_mut(),
                &mut out.op,
            ) == 0
            {
                match GetLastError() {
                    ERROR_IO_PENDING => out.under_way = true,
                    code => return Err(io::Error::from_raw_os_error(code as i32)),
                }
            }
        }
        Ok(give)
    }

    fn writable(&self, limit: Option<Duration>) -> bool {
        if !self.out.borrow().under_way {
            return true;
        }
        let Ok(over) = again(&self.write_over) else {
            return true;
        };
        // SAFETY: a live event.
        unsafe { WaitForSingleObject(over, limit.map_or(INFINITE, wait_ms)) == WAIT_OBJECT_0 }
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let until = self.read_timeout.get().map(|limit| Instant::now() + limit);
        loop {
            match self.read_now(buf) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                read => return read,
            }
            if !self.readable(left(until)) {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }

    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let until = (self.write_timeout.get()).map(|limit| Instant::now() + limit);
        loop {
            match self.write_now(buf) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                written => return written,
            }
            if !self.writable(left(until)) {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }

    /// Waits until what was written is in the pipe, the write's time limit at most.
    fn flush(&mut self) -> io::Result<()> {
        let limit = self.write_timeout.get();
        match self.settle(self.out.borrow_mut().as_mut(), limit)? {
            true => Ok(()),
            false => Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let out = self.out.get_mut();
        if !out.under_way {
            return;
        }
        let waited = again(&self.write_over).is_ok_and(|over| {
            // SAFETY: a live event.
            unsafe { WaitForSingleObject(over, wait_ms(LAST_WRITE)) == WAIT_OBJECT_0 }
        });
        if !waited {
            let mut written = 0;
            // SAFETY: the write of `out.op` on this pipe; after the cancel GetOverlappedResult
            // waits until it is over, and only then `out` is freed.
            unsafe {
                CancelIoEx(self.pipe.as_raw_handle(), &out.op);
                GetOverlappedResult(self.pipe.as_raw_handle(), &out.op, &mut written, 1);
            }
        }
    }
}

/// Both ends of a new pipe that only this user opens, and nobody after its second end.
pub(crate) fn pair() -> io::Result<(Channel, Channel)> {
    let name = wide(&format!(r"\\.\pipe\{}", Tag::new().text()));
    let security = only_this_user()?;
    // SAFETY: `security` and the NUL-terminated `name` live through the call.
    let first = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            BUFFER,
            BUFFER,
            0,
            &security,
        )
    };
    if first == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    let first = unsafe { OwnedHandle::from_raw_handle(first) };
    // SAFETY: `name` lives through the call; no child inherits the handle.
    let second = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            UNNAMED,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        )
    };
    if second == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    let second = unsafe { OwnedHandle::from_raw_handle(second) };
    Ok((
        Channel::Pipe(Pipe::new(first)),
        Channel::Pipe(Pipe::new(second)),
    ))
}

pub(crate) fn channel_from(pipe: OwnedHandle) -> Channel {
    Channel::Pipe(Pipe::new(pipe))
}

/// The channel of a host process under Wine, made of its standard input.
pub(crate) fn wine_channel_from(stdin: OwnedHandle) -> Channel {
    Channel::Wine(WineChannel::from_stdin(stdin))
}

/// Only a pipe is handed to a child.
pub(crate) fn copy_of(channel: &Channel) -> io::Result<OwnedHandle> {
    match channel {
        Channel::Pipe(pipe) => pipe.pipe.try_clone(),
        Channel::Wine(_) => Err(io::ErrorKind::Unsupported.into()),
    }
}

pub(crate) fn set_read_timeout(channel: &Channel, timeout: Option<Duration>) -> io::Result<()> {
    match channel {
        Channel::Pipe(pipe) => pipe.read_timeout.set(timeout),
        Channel::Wine(wine) => wine.set_read_timeout(timeout),
    }
    Ok(())
}

pub(crate) fn set_write_timeout(channel: &Channel, timeout: Option<Duration>) -> io::Result<()> {
    match channel {
        Channel::Pipe(pipe) => pipe.write_timeout.set(timeout),
        Channel::Wine(wine) => wine.set_write_timeout(timeout),
    }
    Ok(())
}

pub(crate) fn read(channel: &mut Channel, buf: &mut [u8]) -> io::Result<usize> {
    match channel {
        Channel::Pipe(pipe) => pipe.read(buf),
        Channel::Wine(wine) => wine.read(buf),
    }
}

pub(crate) fn write(channel: &mut Channel, buf: &[u8]) -> io::Result<usize> {
    match channel {
        Channel::Pipe(pipe) => pipe.write(buf),
        Channel::Wine(wine) => wine.write(buf),
    }
}

pub(crate) fn flush(channel: &mut Channel) -> io::Result<()> {
    match channel {
        Channel::Pipe(pipe) => pipe.flush(),
        Channel::Wine(wine) => wine.flush(),
    }
}

pub(crate) fn read_now(channel: &Channel, buf: &mut [u8]) -> io::Result<usize> {
    match channel {
        Channel::Pipe(pipe) => pipe.read_now(buf),
        Channel::Wine(wine) => wine.read_now(buf),
    }
}

pub(crate) fn write_now(channel: &Channel, buf: &[u8]) -> io::Result<usize> {
    match channel {
        Channel::Pipe(pipe) => pipe.write_now(buf),
        Channel::Wine(wine) => wine.write_now(buf),
    }
}

pub(crate) fn wait_readable(channel: &Channel, timeout: Duration) -> bool {
    match channel {
        Channel::Pipe(pipe) => pipe.readable(Some(timeout)),
        Channel::Wine(wine) => wine.readable(Some(timeout)),
    }
}

pub(crate) fn wait_readable_with(channel: &Channel, wait: impl FnOnce(HANDLE)) -> bool {
    match channel {
        Channel::Pipe(pipe) => pipe.readable_by(wait),
        Channel::Wine(wine) => wine.readable_by(wait),
    }
}

pub(crate) fn wait_writable(channel: &Channel, timeout: Duration) -> bool {
    match channel {
        Channel::Pipe(pipe) => pipe.writable(Some(timeout)),
        Channel::Wine(wine) => wine.writable(Some(timeout)),
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    /// A wait that unwinds leaves no read under way, which would write to a stack that is gone.
    #[test]
    fn a_wait_that_panics_leaves_no_read_under_way() {
        let (ours, theirs) = pair().unwrap();
        let mut given = None;
        let unwound = catch_unwind(AssertUnwindSafe(|| {
            wait_readable_with(&ours, |over| {
                given = Some(over);
                panic!("a wait that panics");
            })
        }));
        assert!(unwound.is_err());
        let over = given.expect("the wait was called");
        // Nothing arrived: the event is set only by the read's end, which its cancel brings.
        // SAFETY: the channel's own event, alive with it.
        if unsafe { WaitForSingleObject(over, 0) } != WAIT_OBJECT_0 {
            // Either end let go of would end the read, and it would write to the stack.
            std::mem::forget((ours, theirs));
            panic!("the read is still under way");
        }
        // The channel reads as before.
        assert_eq!(write_now(&theirs, b"x").unwrap(), 1);
        assert!(wait_readable(&ours, Duration::from_secs(10)));
        assert_eq!(read_now(&ours, &mut [0; 4]).unwrap(), 1);
    }
}
