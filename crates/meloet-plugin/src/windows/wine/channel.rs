//! The control channel of a host process under Wine (`crate::wine`): meloet's Unix socket,
//! which Wine hands this process as its standard input and shows as a file of its own. Such a
//! file has no overlapped reads and nothing to peek with, which the channel of a named pipe
//! (`super::super::channel`) needs, so two threads of the channel read and write it with
//! blocking calls, and the thread that uses the channel only meets their two rings:
//!
//! - The reader puts what arrives into the inbox, as much as there is room for, and an event
//!   is set while the inbox holds something or the reading is over: the other end closed, or
//!   a read failed. A second after that it ends this process: meloet is gone, or it let this
//!   process go, and a main thread stuck inside a plugin must not keep the process alive. (On
//!   Linux a host process ends with the thread that started it; nothing of the kind reaches
//!   through Wine.)
//! - The writer sends what the outbox holds. A write counts as sent once it is in the outbox,
//!   as with a socket's buffer; one that finds no room there waits for it. [`Channel::flush`]
//!   waits until the writer has handed everything to the socket.
//!
//! Wine reads and writes such a file with the plain `read` and `write` of Linux and no lock
//! between the two threads (`NtReadFile` and `NtWriteFile` of Wine 11.0). Windows itself
//! makes a read keep a write waiting on one file opened for synchronous use, so the reader and
//! the writer are given a handle each, and the tests use two pipes.
//!
//! One thread at a time uses a channel.

use std::cell::Cell;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    DuplicateHandle, ERROR_BROKEN_PIPE, ERROR_HANDLE_EOF, ERROR_INVALID_HANDLE, GetLastError,
    HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_WRITE, ReadFile, WriteFile};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, ResetEvent, SetEvent};

/// What each ring holds.
const RING: usize = 64 * 1024;
/// How long the process lives on once the reading is over.
const AFTER_CLOSE: Duration = Duration::from_secs(1);
/// How long a channel that is let go of waits for the writer to send what is left.
const LAST_WRITE: Duration = Duration::from_secs(1);

/// Bytes in order, in memory made once.
struct Ring {
    bytes: Box<[u8]>,
    start: usize,
    len: usize,
}

impl Ring {
    fn new(size: usize) -> Ring {
        Ring {
            bytes: vec![0; size].into_boxed_slice(),
            start: 0,
            len: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn room(&self) -> usize {
        self.bytes.len() - self.len
    }

    /// Takes in as much of `from` as there is room for; how much.
    fn put(&mut self, from: &[u8]) -> usize {
        let n = from.len().min(self.room());
        if n == 0 {
            return 0;
        }
        let size = self.bytes.len();
        let end = (self.start + self.len) % size;
        let first = n.min(size - end);
        self.bytes[end..end + first].copy_from_slice(&from[..first]);
        self.bytes[..n - first].copy_from_slice(&from[first..n]);
        self.len += n;
        n
    }

    /// Moves the oldest bytes into `to`, as many as fit; how many.
    fn take(&mut self, to: &mut [u8]) -> usize {
        let n = to.len().min(self.len);
        if n == 0 {
            return 0;
        }
        let size = self.bytes.len();
        let first = n.min(size - self.start);
        to[..first].copy_from_slice(&self.bytes[self.start..self.start + first]);
        to[first..n].copy_from_slice(&self.bytes[..n - first]);
        self.start = (self.start + n) % size;
        self.len -= n;
        n
    }

    fn clear(&mut self) {
        self.start = 0;
        self.len = 0;
    }
}

/// A read or a write that failed.
#[derive(Clone, Copy, Debug)]
enum Broke {
    Os(u32),
    /// A write that took none of the bytes, which only a socket that went wrong does.
    WroteNothing,
}

impl Broke {
    fn last() -> Broke {
        // SAFETY: a plain call.
        Broke::Os(unsafe { GetLastError() })
    }

    fn error(self) -> io::Error {
        match self {
            Broke::Os(code) => io::Error::from_raw_os_error(code as i32),
            Broke::WroteNothing => io::ErrorKind::WriteZero.into(),
        }
    }
}

/// How the reading ended.
#[derive(Clone, Copy, Debug)]
enum Over {
    /// The other end closed.
    Closed,
    Failed(Broke),
}

struct State {
    /// What arrived and was not read yet.
    inbox: Ring,
    /// `None` while the reader reads.
    over: Option<Over>,
    /// What was written and is not sent yet.
    outbox: Ring,
    /// The writer is sending what it took from the outbox.
    sending: bool,
    /// Nothing is sent any more.
    write_failed: Option<Broke>,
    /// The channel was let go of: its threads end once they are done.
    let_go: bool,
    writer_ended: bool,
}

impl State {
    fn new() -> State {
        State {
            inbox: Ring::new(RING),
            over: None,
            outbox: Ring::new(RING),
            sending: false,
            write_failed: None,
            let_go: false,
            writer_ended: false,
        }
    }

    /// Something to read, or the news that there will be nothing more.
    fn has_something(&self) -> bool {
        !self.inbox.is_empty() || self.over.is_some()
    }

    fn has_room(&self) -> bool {
        self.outbox.room() > 0 || self.write_failed.is_some()
    }

    fn all_sent(&self) -> bool {
        (self.outbox.is_empty() && !self.sending) || self.write_failed.is_some()
    }
}

struct Shared {
    state: Mutex<State>,
    /// Told of every change of the state.
    changed: Condvar,
    /// Set while the state [has something](State::has_something); only changed with the lock
    /// held, so it never says otherwise. `None` for a channel that broke before it began.
    readable: Option<OwnedHandle>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// After a change of `state`, with the lock still held.
    fn tell(&self, state: &State) {
        if let Some(event) = &self.readable {
            // SAFETY: a live event of this channel.
            unsafe {
                match state.has_something() {
                    true => SetEvent(event.as_raw_handle()),
                    false => ResetEvent(event.as_raw_handle()),
                }
            };
        }
        self.changed.notify_all();
    }

    /// Waits while `wait` says so, `limit` at most (`None`: for ever).
    fn wait_while<'a>(
        &self,
        state: MutexGuard<'a, State>,
        limit: Option<Duration>,
        wait: impl FnMut(&mut State) -> bool,
    ) -> MutexGuard<'a, State> {
        match limit {
            None => (self.changed.wait_while(state, wait)).unwrap_or_else(|e| e.into_inner()),
            Some(limit) => match self.changed.wait_timeout_while(state, limit, wait) {
                Ok((state, _)) => state,
                Err(e) => e.into_inner().0,
            },
        }
    }

    /// The reader's thread.
    fn read_from(&self, file: OwnedHandle, ends_process: bool) {
        let mut chunk = vec![0u8; RING];
        let over = loop {
            let room = {
                let state =
                    self.wait_while(self.lock(), None, |s| s.inbox.room() == 0 && !s.let_go);
                if state.let_go {
                    return;
                }
                state.inbox.room().min(chunk.len())
            };
            let mut read = 0u32;
            // SAFETY: `chunk` is writable for `room` bytes, at most RING; no OVERLAPPED, so
            // the read is over when the call returns.
            let done = unsafe {
                ReadFile(
                    file.as_raw_handle(),
                    chunk.as_mut_ptr(),
                    room as u32,
                    &mut read,
                    null_mut(),
                )
            };
            if done == 0 {
                break match Broke::last() {
                    Broke::Os(ERROR_BROKEN_PIPE | ERROR_HANDLE_EOF) => Over::Closed,
                    broke => Over::Failed(broke),
                };
            }
            if read == 0 {
                break Over::Closed;
            }
            let mut state = self.lock();
            // All of it fits: only this thread fills the inbox.
            state.inbox.put(&chunk[..read as usize]);
            self.tell(&state);
        };
        let mut state = self.lock();
        state.over = Some(over);
        self.tell(&state);
        drop(state);
        if ends_process {
            std::thread::sleep(AFTER_CLOSE);
            eprintln!("meloet-plughost: the control channel is over ({over:?}); the process ends");
            super::super::launch::end_now();
        }
    }

    /// The writer's thread.
    fn write_to(&self, file: OwnedHandle) {
        let mut chunk = vec![0u8; RING];
        let mut state = self.lock();
        loop {
            state = self.wait_while(state, None, |s| s.outbox.is_empty() && !s.let_go);
            if state.outbox.is_empty() {
                break;
            }
            let n = state.outbox.take(&mut chunk);
            state.sending = true;
            self.tell(&state);
            drop(state);
            let sent = send(&file, &chunk[..n]);
            state = self.lock();
            state.sending = false;
            if let Err(broke) = sent {
                state.write_failed = Some(broke);
                state.outbox.clear();
                break;
            }
            self.tell(&state);
        }
        state.writer_ended = true;
        self.tell(&state);
    }
}

/// Writes all of `bytes`, waiting as long as that takes.
fn send(file: &OwnedHandle, mut bytes: &[u8]) -> Result<(), Broke> {
    while !bytes.is_empty() {
        let mut written = 0u32;
        let give = bytes.len().min(u32::MAX as usize) as u32;
        // SAFETY: `bytes` is readable for `give` bytes; no OVERLAPPED, so the write is over
        // when the call returns.
        if unsafe {
            WriteFile(
                file.as_raw_handle(),
                bytes.as_ptr(),
                give,
                &mut written,
                null_mut(),
            )
        } == 0
        {
            return Err(Broke::last());
        }
        if written == 0 {
            return Err(Broke::WroteNothing);
        }
        bytes = &bytes[written as usize..];
    }
    Ok(())
}

/// A copy of `file` that may be written to.
fn writable_copy(file: &OwnedHandle) -> io::Result<OwnedHandle> {
    let mut copy: HANDLE = null_mut();
    // SAFETY: a live handle of this process copied within it; `copy` is written by the call.
    // No child inherits the copy.
    let made = unsafe {
        let process = GetCurrentProcess();
        DuplicateHandle(
            process,
            file.as_raw_handle(),
            process,
            &mut copy,
            FILE_GENERIC_WRITE,
            0,
            0,
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(copy) })
}

/// How long is left until `until`; `None` is for ever.
fn left(until: Option<Instant>) -> Option<Duration> {
    until.map(|until| until.saturating_duration_since(Instant::now()))
}

fn deadline(limit: Option<Duration>) -> Option<Instant> {
    limit.and_then(|limit| Instant::now().checked_add(limit))
}

pub(crate) struct Channel {
    shared: Arc<Shared>,
    read_timeout: Cell<Option<Duration>>,
    write_timeout: Cell<Option<Duration>>,
}

impl Channel {
    /// The channel of the standard input `stdin` that Wine handed over. Wine gives it only
    /// the right to read; the writer's copy asks for the right to write, which Wine grants on
    /// a file it made of a descriptor, as such a file has no security of its own
    /// (`duplicate_handle` and `check_object_access` of wineserver 11.0). A channel that
    /// cannot be made fails every read and write with why.
    pub(crate) fn from_stdin(stdin: OwnedHandle) -> Channel {
        let made = writable_copy(&stdin).and_then(|write| Channel::new(stdin, write, true));
        made.unwrap_or_else(|e| {
            eprintln!("meloet-plughost: the control channel under Wine: {e}");
            Channel::broken(&e)
        })
    }

    /// Reads `read` and writes `write`, each with a thread of its own. `ends_process`: the
    /// process ends [`AFTER_CLOSE`] after the reading is over.
    fn new(read: OwnedHandle, write: OwnedHandle, ends_process: bool) -> io::Result<Channel> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new()),
            changed: Condvar::new(),
            readable: Some(super::super::channel::event()?),
        });
        let writer = shared.clone();
        std::thread::Builder::new()
            .name("control-write".into())
            .spawn(move || writer.write_to(write))?;
        let reader = shared.clone();
        let channel = Channel {
            shared,
            read_timeout: Cell::new(None),
            write_timeout: Cell::new(None),
        };
        // If this fails, the channel is let go of on the way out, and the writer ends.
        std::thread::Builder::new()
            .name("control-read".into())
            .spawn(move || reader.read_from(read, ends_process))?;
        Ok(channel)
    }

    fn broken(error: &io::Error) -> Channel {
        let broke = Broke::Os(
            error
                .raw_os_error()
                .map_or(ERROR_INVALID_HANDLE, |c| c as u32),
        );
        let mut state = State::new();
        state.over = Some(Over::Failed(broke));
        state.write_failed = Some(broke);
        state.writer_ended = true;
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
            readable: super::super::channel::event().ok(),
        });
        shared.tell(&shared.lock());
        Channel {
            shared,
            read_timeout: Cell::new(None),
            write_timeout: Cell::new(None),
        }
    }

    pub(crate) fn set_read_timeout(&self, timeout: Option<Duration>) {
        self.read_timeout.set(timeout);
    }

    pub(crate) fn set_write_timeout(&self, timeout: Option<Duration>) {
        self.write_timeout.set(timeout);
    }

    pub(crate) fn read_now(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut state = self.shared.lock();
        let taken = state.inbox.take(buf);
        if taken > 0 {
            self.shared.tell(&state);
            return Ok(taken);
        }
        match state.over {
            None => Err(io::ErrorKind::WouldBlock.into()),
            Some(Over::Closed) => Ok(0),
            Some(Over::Failed(broke)) => Err(broke.error()),
        }
    }

    pub(crate) fn write_now(&self, buf: &[u8]) -> io::Result<usize> {
        let mut state = self.shared.lock();
        if let Some(broke) = state.write_failed {
            return Err(broke.error());
        }
        if buf.is_empty() {
            return Ok(0);
        }
        let put = state.outbox.put(buf);
        if put == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.shared.tell(&state);
        Ok(put)
    }

    pub(crate) fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let until = deadline(self.read_timeout.get());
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

    pub(crate) fn write(&self, buf: &[u8]) -> io::Result<usize> {
        let until = deadline(self.write_timeout.get());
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

    /// Waits until all that was written is handed to the socket, the write's time limit at
    /// most.
    pub(crate) fn flush(&self) -> io::Result<()> {
        let limit = self.write_timeout.get();
        let state = self
            .shared
            .wait_while(self.shared.lock(), limit, |s| !s.all_sent());
        match state.write_failed {
            Some(broke) => Err(broke.error()),
            None if state.all_sent() => Ok(()),
            None => Err(io::ErrorKind::TimedOut.into()),
        }
    }

    /// `limit`: `None` waits for ever.
    pub(crate) fn readable(&self, limit: Option<Duration>) -> bool {
        let state = self.shared.lock();
        (self.shared.wait_while(state, limit, |s| !s.has_something())).has_something()
    }

    /// Whether something arrived (or the reading is over) by the time `wait` returns. `wait`
    /// is given the event that is set while that is so, to wait on it with whatever else it
    /// waits for; it is not called when something is there already.
    pub(crate) fn readable_by(&self, wait: impl FnOnce(HANDLE)) -> bool {
        let event = {
            let state = self.shared.lock();
            match &self.shared.readable {
                Some(event) if !state.has_something() => event.as_raw_handle(),
                _ => return true,
            }
        };
        wait(event);
        self.shared.lock().has_something()
    }

    /// Whether there is room for more (or nothing can be sent any more). `limit`: `None`
    /// waits for ever.
    pub(crate) fn writable(&self, limit: Option<Duration>) -> bool {
        let state = self.shared.lock();
        (self.shared.wait_while(state, limit, |s| !s.has_room())).has_room()
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.let_go = true;
        self.shared.tell(&state);
        // The threads end by themselves once their call returns; a writer that cannot send
        // what is left is not waited for longer than this.
        drop(
            self.shared
                .wait_while(state, Some(LAST_WRITE), |s| !s.writer_ended),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null;
    use std::thread;

    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    /// The read end and the write end of a new anonymous pipe.
    fn pipe() -> (OwnedHandle, OwnedHandle) {
        let (mut read, mut write) = (null_mut(), null_mut());
        // SAFETY: two writable handles; no child inherits them; the default size.
        assert_ne!(unsafe { CreatePipe(&mut read, &mut write, null(), 0) }, 0);
        // SAFETY: new handles nobody else owns.
        unsafe {
            (
                OwnedHandle::from_raw_handle(read),
                OwnedHandle::from_raw_handle(write),
            )
        }
    }

    /// A channel, the end the test writes to it through and the end the test reads what it
    /// wrote from.
    fn channel() -> (Channel, OwnedHandle, OwnedHandle) {
        let (ours_in, to_it) = pipe();
        let (from_it, ours_out) = pipe();
        (
            Channel::new(ours_in, ours_out, false).unwrap(),
            to_it,
            from_it,
        )
    }

    /// Exactly `len` bytes from `file`.
    fn get(file: &OwnedHandle, len: usize) -> Vec<u8> {
        let mut got = vec![0u8; len];
        let mut at = 0;
        while at < len {
            let mut read = 0u32;
            // SAFETY: `got` is writable from `at` for the rest of its length.
            let done = unsafe {
                ReadFile(
                    file.as_raw_handle(),
                    got[at..].as_mut_ptr(),
                    (len - at) as u32,
                    &mut read,
                    null_mut(),
                )
            };
            assert!(done != 0 && read > 0, "the pipe closed after {at} bytes");
            at += read as usize;
        }
        got
    }

    fn pattern(len: usize, seed: usize) -> Vec<u8> {
        (0..len).map(|i| ((i * 7 + seed) % 251) as u8).collect()
    }

    #[test]
    fn a_ring_wraps_around() {
        let mut ring = Ring::new(8);
        assert_eq!(ring.put(b"abcdef"), 6);
        let mut out = [0u8; 4];
        assert_eq!(ring.take(&mut out), 4);
        assert_eq!(&out, b"abcd");
        assert_eq!(ring.put(b"ghijklm"), 6);
        assert_eq!(ring.room(), 0);
        assert_eq!(ring.put(b"n"), 0);
        let mut all = [0u8; 16];
        assert_eq!(ring.take(&mut all), 8);
        assert_eq!(&all[..8], b"efghijkl");
        assert!(ring.is_empty());
        assert_eq!(ring.take(&mut all), 0);
        assert_eq!(ring.put(b"op"), 2);
        assert_eq!(ring.take(&mut all), 2);
        assert_eq!(&all[..2], b"op");
    }

    /// More than both rings and the pipes hold, each way: the reader waits for room in the
    /// inbox, and a write for room in the outbox.
    #[test]
    fn bytes_go_both_ways_in_order() {
        let (channel, to_it, from_it) = channel();
        channel.set_read_timeout(Some(LONG));
        channel.set_write_timeout(Some(LONG));
        let incoming = pattern(300 * 1024, 1);
        let sent = incoming.clone();
        let sender = thread::spawn(move || {
            send(&to_it, &sent).unwrap();
            to_it
        });
        // The inbox fills up while nothing is read.
        thread::sleep(Duration::from_millis(200));
        let mut got = vec![0u8; incoming.len()];
        let mut at = 0;
        while at < got.len() {
            let read = channel.read(&mut got[at..]).unwrap();
            assert!(read > 0, "closed after {at} bytes");
            at += read;
        }
        assert!(got == incoming, "the bytes that came in differ");
        let to_it = sender.join().unwrap();

        let outgoing = pattern(200 * 1024, 2);
        let len = outgoing.len();
        let taker = thread::spawn(move || get(&from_it, len));
        let mut at = 0;
        while at < outgoing.len() {
            at += channel.write(&outgoing[at..]).unwrap();
        }
        channel.flush().unwrap();
        assert!(
            taker.join().unwrap() == outgoing,
            "the bytes that went out differ"
        );
        drop((channel, to_it));
    }

    #[test]
    fn a_read_now_takes_what_is_there_and_a_closed_end_reads_as_nothing() {
        let (channel, to_it, _from_it) = channel();
        let mut buf = [0u8; 8];
        let nothing = channel.read_now(&mut buf).unwrap_err();
        assert_eq!(nothing.kind(), io::ErrorKind::WouldBlock);
        assert!(!channel.readable(Some(Duration::from_millis(50))));

        send(&to_it, b"abc").unwrap();
        assert!(channel.readable(Some(LONG)));
        assert_eq!(channel.read_now(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..3], b"abc");

        // What came before the end closed is read first.
        send(&to_it, b"xy").unwrap();
        drop(to_it);
        let shared = channel.shared.clone();
        let state = shared.wait_while(shared.lock(), Some(LONG), |s| s.over.is_none());
        assert!(matches!(state.over, Some(Over::Closed)), "{:?}", state.over);
        drop(state);
        assert!(channel.readable(Some(Duration::ZERO)));
        assert_eq!(channel.read_now(&mut buf).unwrap(), 2);
        assert_eq!(&buf[..2], b"xy");
        assert_eq!(channel.read_now(&mut buf).unwrap(), 0);
        assert_eq!(channel.read_now(&mut buf).unwrap(), 0);
    }

    #[test]
    fn the_event_is_set_while_there_is_something_to_read() {
        let (channel, to_it, _from_it) = channel();
        let mut called = false;
        let arrived = channel.readable_by(|event| {
            called = true;
            // SAFETY: the channel's live event.
            assert_eq!(unsafe { WaitForSingleObject(event, 0) }, WAIT_TIMEOUT);
        });
        assert!(called);
        assert!(!arrived);

        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            send(&to_it, b"x").unwrap();
            to_it
        });
        let arrived = channel.readable_by(|event| {
            // SAFETY: the channel's live event.
            assert_eq!(unsafe { WaitForSingleObject(event, 10_000) }, WAIT_OBJECT_0);
        });
        assert!(arrived);
        let to_it = sender.join().unwrap();
        assert!(channel.readable_by(|_| panic!("called with something there")));

        assert_eq!(channel.read_now(&mut [0u8; 4]).unwrap(), 1);
        channel.readable_by(|event| {
            // SAFETY: the channel's live event.
            assert_eq!(unsafe { WaitForSingleObject(event, 0) }, WAIT_TIMEOUT);
        });

        // A closed end sets it for good.
        drop(to_it);
        channel.readable_by(|event| {
            // SAFETY: the channel's live event.
            assert_eq!(unsafe { WaitForSingleObject(event, 10_000) }, WAIT_OBJECT_0);
        });
        assert_eq!(channel.read_now(&mut [0u8; 4]).unwrap(), 0);
        assert!(channel.readable_by(|_| panic!("called once the end closed")));
    }

    #[test]
    fn a_read_waits_no_longer_than_its_timeout() {
        let (channel, _to_it, _from_it) = channel();
        channel.set_read_timeout(Some(Duration::from_millis(100)));
        let began = Instant::now();
        let failed = channel.read(&mut [0u8; 4]).unwrap_err();
        assert_eq!(failed.kind(), io::ErrorKind::TimedOut);
        let after = began.elapsed();
        assert!(after >= Duration::from_millis(100), "{after:?}");
        assert!(after < Duration::from_secs(5), "{after:?}");
    }

    /// What was written before the time ran out still goes, once the other end takes it.
    #[test]
    fn a_write_the_other_end_takes_nothing_of_fails_after_the_write_timeout() {
        let (channel, _to_it, from_it) = channel();
        channel.set_write_timeout(Some(Duration::from_millis(200)));
        let data = pattern(1 << 20, 3);
        let began = Instant::now();
        let mut written = 0;
        let failed = loop {
            match channel.write(&data[written..]) {
                Ok(n) => written += n,
                Err(e) => break e,
            }
            assert!(written < data.len(), "everything fitted");
        };
        assert_eq!(failed.kind(), io::ErrorKind::TimedOut);
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "{:?}",
            began.elapsed()
        );
        assert!(written > 0);

        assert!(
            get(&from_it, written) == data[..written],
            "what was written differs"
        );
        channel.set_write_timeout(Some(LONG));
        channel.flush().unwrap();
    }

    #[test]
    fn a_full_channel_takes_nothing_now_and_says_when_it_has_room() {
        let (channel, _to_it, from_it) = channel();
        let chunk = vec![5u8; 16 * 1024];
        let mut sent = 0;
        // Until the writer is stuck on the full pipe and the outbox is full behind it.
        loop {
            let mut more = false;
            loop {
                match channel.write_now(&chunk) {
                    Ok(n) => {
                        sent += n;
                        more = true;
                    }
                    Err(e) => {
                        assert_eq!(e.kind(), io::ErrorKind::WouldBlock);
                        break;
                    }
                }
            }
            if !more {
                break;
            }
            assert!(sent < 1 << 24, "the channel never filled");
            thread::sleep(Duration::from_millis(100));
        }
        assert!(!channel.writable(Some(Duration::from_millis(50))));

        assert_eq!(get(&from_it, sent).len(), sent);
        assert!(channel.writable(Some(Duration::ZERO)));
        channel.set_write_timeout(Some(LONG));
        channel.flush().unwrap();
        assert_eq!(channel.write_now(&chunk).unwrap(), chunk.len());
        assert_eq!(get(&from_it, chunk.len()), chunk);
        channel.flush().unwrap();

        // A closed other end is room of a kind: the writes after fail at once.
        drop(from_it);
        assert_eq!(channel.write_now(b"x").unwrap(), 1);
        assert!(channel.flush().is_err());
        assert!(channel.writable(Some(Duration::ZERO)));
        assert!(channel.write_now(b"x").is_err());
    }

    #[test]
    fn what_was_written_goes_out_when_the_channel_is_let_go() {
        let (channel, _to_it, from_it) = channel();
        assert_eq!(channel.write_now(b"last words").unwrap(), 10);
        drop(channel);
        assert_eq!(get(&from_it, 10), b"last words");
    }

    #[test]
    fn a_channel_that_could_not_be_made_fails_both_ways() {
        let channel = Channel::broken(&io::Error::from_raw_os_error(5));
        let read = channel.read_now(&mut [0u8; 4]).unwrap_err();
        assert_eq!(read.raw_os_error(), Some(5));
        assert_eq!(channel.write_now(b"x").unwrap_err().raw_os_error(), Some(5));
        assert!(channel.readable(Some(Duration::ZERO)));
        assert!(channel.readable_by(|_| panic!("called on a broken channel")));
        let event = channel.shared.readable.as_ref().unwrap().as_raw_handle();
        // SAFETY: the channel's live event.
        assert_eq!(unsafe { WaitForSingleObject(event, 0) }, WAIT_OBJECT_0);
        assert!(channel.writable(Some(Duration::ZERO)));
        assert!(channel.flush().is_err());
    }
}
