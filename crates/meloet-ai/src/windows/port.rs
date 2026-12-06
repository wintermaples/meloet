//! The port on Windows: the named pipe `\\.\pipe\meloet-ai-<SID>` (docs/architecture.md 24-12).
//! A pipe has no file and no folder: it goes with the last handle of this process. This user
//! owns it and is the only one let in, no process at a lower integrity level and no other PC
//! may open it, the first instance must be the first of its name (a pipe another program made
//! under the name is never served), the port holds an instance of it until it closes (so every
//! later instance joins this pipe), a port opened while connections of one closed before still
//! hold the pipe joins it, and the token of whoever connects is asked for its user again.

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows_sys::Win32::Security::{RevertToSelf, SECURITY_ATTRIBUTES, TOKEN_QUERY};
use windows_sys::Win32::System::Pipes::ImpersonateNamedPipeClient;
use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

use crate::Options;
use crate::port::OpenError;

pub(crate) const NO_PLACE: &str = "no pipe name: the user of this process is unknown";
pub(crate) const IN_USE: &str = "another meloet, or another program, has the pipe's name";

/// How long a pipe this process does not hold may keep the name: one of a meloet that has just
/// ended, or an instance of this process let go of at that moment.
const LET_GO: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_millis(20);

/// `\\.\pipe\meloet-ai-<SID>` of the user this process runs as; `None` when it cannot be read.
pub(crate) fn pipe_of_this_user() -> Option<PathBuf> {
    let me = meloet_os::user::sid_text()?;
    Some(PathBuf::from(format!(r"\\.\pipe\meloet-ai-{me}")))
}

/// Where the port is (or would be).
pub(crate) fn place(options: &Options) -> Option<PathBuf> {
    options.pipe.clone()
}

/// The pipe's first instance, made inside the link's runtime (a pipe joins it when made).
pub(crate) struct Socket {
    port: Port,
    security: SECURITY_ATTRIBUTES,
    first: Instance,
}

/// The pipe has no file to take away.
pub(crate) struct Bound;

impl Bound {
    pub(crate) fn remove(&self) {}
}

/// Makes the first instance of the pipe of `options`.
pub(crate) async fn open(options: &Options) -> Result<(Socket, Bound), OpenError> {
    let name = options.pipe.clone().ok_or(OpenError::NoPlace)?;
    let security = meloet_os::user::only_this_user_not_lower()?;
    let until = Instant::now() + LET_GO;
    let (port, first) = loop {
        match first_instance(&name, |first| create(&name, security, first))? {
            First::Made(port, first) => break (port, first),
            First::Open => return Err(OpenError::InUse),
            First::Taken if Instant::now() >= until => return Err(OpenError::InUse),
            First::Taken => tokio::time::sleep(AGAIN).await,
        }
    };
    let socket = Socket {
        port,
        security,
        first,
    };
    Ok((socket, Bound))
}

/// An instance of the pipe: bytes both ways, no client of another PC. Every instance gets the
/// same settings; a pipe keeps the security of its first one. `security` is
/// [`meloet_os::user::only_this_user_not_lower`]: this user owns the pipe and is the only one
/// let in, with every right, and a process of this user at a lower integrity level than medium
/// (or in an app container, which is at low) is refused even an open that asks only to read,
/// which would hold one of the link's connections.
fn create(
    name: &Path,
    mut security: SECURITY_ATTRIBUTES,
    first: bool,
) -> io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options
        .pipe_mode(PipeMode::Byte)
        .reject_remote_clients(true)
        .first_pipe_instance(first);
    // SAFETY: `security` points at a descriptor that lives as long as the process.
    unsafe {
        options.create_with_security_attributes_raw(
            name,
            (&mut security as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

/// The pipes this process holds instances of, by name: whether a port of the name is open, and
/// how many instances are held. An instance is counted from just after it is made until just
/// before its handle closes, so while the lock is held, a name with instances counted is this
/// process's own pipe: a new instance made without the first-instance flag joins it.
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

struct Held {
    name: PathBuf,
    port: bool,
    instances: usize,
}

fn held() -> MutexGuard<'static, Vec<Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The entry of `name`, made when there is none.
fn entry<'a>(held: &'a mut Vec<Held>, name: &Path) -> &'a mut Held {
    let at = match held.iter().position(|h| h.name == name) {
        Some(at) => at,
        None => {
            held.push(Held {
                name: name.to_path_buf(),
                port: false,
                instances: 0,
            });
            held.len() - 1
        }
    };
    &mut held[at]
}

/// What [`first_instance`] made, or why it made nothing.
enum First {
    Made(Port, Instance),
    /// A port of the name is open in this process.
    Open,
    /// The name is another pipe's, which may be on its way out.
    Taken,
}

/// The first instance of a port of `name`, made by `make`, which is told whether the instance
/// must be the first of its name. It must, unless connections of a port of this process that
/// has closed still hold the pipe: the switch goes off while answers are on their way (rmcp
/// lets them finish for up to 2 s, longer when the client reads nothing), then on again.
fn first_instance(
    name: &Path,
    make: impl FnOnce(bool) -> io::Result<NamedPipeServer>,
) -> io::Result<First> {
    let mut held = held();
    let found = held.iter().find(|h| h.name == name);
    if found.is_some_and(|h| h.port) {
        return Ok(First::Open);
    }
    let first = !found.is_some_and(|h| h.instances > 0);
    let pipe = match make(first) {
        Ok(pipe) => pipe,
        Err(e) if first && e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            return Ok(First::Taken);
        }
        Err(e) => return Err(e),
    };
    let instance = Instance::counted(&mut held, name, pipe);
    entry(&mut held, name).port = true;
    Ok(First::Made(Port(name.to_path_buf()), instance))
}

/// A port of this process is open on the pipe of this name; dropped, it is closed.
struct Port(PathBuf);

impl Drop for Port {
    fn drop(&mut self) {
        let mut held = held();
        entry(&mut held, &self.0).port = false;
        held.retain(|h| h.port || h.instances > 0);
    }
}

/// An instance of a pipe this process made, counted in [`HELD`] while its handle is open.
struct Instance {
    name: PathBuf,
    pipe: NamedPipeServer,
}

impl Instance {
    /// Counts `pipe`, just made, as an instance of `name`.
    fn counted(held: &mut Vec<Held>, name: &Path, pipe: NamedPipeServer) -> Instance {
        entry(held, name).instances += 1;
        Instance {
            name: name.to_path_buf(),
            pipe,
        }
    }
}

impl Drop for Instance {
    /// No longer counted; the handle closes after this, as `pipe` drops.
    fn drop(&mut self) {
        let mut held = held();
        let entry = entry(&mut held, &self.name);
        entry.instances = entry.instances.saturating_sub(1);
        held.retain(|h| h.port || h.instances > 0);
    }
}

/// The pipe, in the link's runtime.
pub(crate) struct Listener {
    port: Port,
    security: SECURITY_ATTRIBUTES,
    /// The instance the next client connects to. The listener never lets go of its last
    /// instance: with none, the name would be free for another program's pipe, which the
    /// next instance, not the first of its name, would join.
    waiting: Instance,
}

impl Listener {
    /// Only inside the link's runtime.
    pub(crate) fn new(socket: Socket) -> io::Result<Listener> {
        Ok(Listener {
            port: socket.port,
            security: socket.security,
            waiting: socket.first,
        })
    }

    /// One more instance of the port's pipe, made while the port holds one.
    fn next(&self) -> io::Result<Instance> {
        let pipe = create(&self.port.0, self.security, false)?;
        Ok(Instance::counted(&mut held(), &self.port.0, pipe))
    }

    /// The next connection, and the user on its other end: this user's number when the
    /// client's token is of this user (the SIDs compared whole), else an error. Nothing is lost
    /// when it is dropped while it waits. A connection is handed out only once the next
    /// instance waits; when that cannot be made, the client is cut off and its instance waits
    /// again from the next call (a client in between finds the pipe busy).
    pub(crate) async fn accept(&mut self) -> io::Result<(Stream, io::Result<u32>)> {
        if let Err(e) = self.waiting.pipe.connect().await {
            // The failed instance gives way to a new one, made while it is still there.
            match self.next() {
                Ok(fresh) => self.waiting = fresh,
                Err(_) => {
                    let _ = self.waiting.pipe.disconnect();
                }
            }
            return Err(e);
        }
        let next = match self.next() {
            Ok(next) => next,
            Err(e) => {
                let _ = self.waiting.pipe.disconnect();
                return Err(e);
            }
        };
        let connected = std::mem::replace(&mut self.waiting, next);
        let user = client_sid(&connected.pipe).and_then(|sid| {
            match Some(&sid[..]) == meloet_os::user::sid() {
                true => Ok(meloet_os::user::id()),
                false => Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "another user ({})",
                        meloet_os::user::sid_text_of(&sid).unwrap_or_default()
                    ),
                )),
            }
        });
        Ok((Stream(connected), user))
    }
}

/// A connection. Dropped, it is cut off at once: what the client has not read is lost, and a
/// write the client does not take cannot keep the pipe's name alive.
pub(crate) struct Stream(Instance);

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.0.pipe.disconnect();
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0.pipe).poll_read(cx, buf)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0.pipe).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0.pipe).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0.pipe).poll_shutdown(cx)
    }
}

/// The SID of the user who opened the client end. The thread acts as the client only to open
/// its token, at the level the client allowed (identification is enough; an anonymous client
/// has no token to open).
fn client_sid(pipe: &NamedPipeServer) -> io::Result<Vec<u8>> {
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
        // Going on would run the link as its client: its thread ends here.
        panic!(
            "the AI link cannot stop acting as its client: {}",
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

/// The socket of `crate::port` is Linux's: these let it build here, where it is never called.
pub(crate) fn bind(_: &Path) -> io::Result<Socket> {
    Err(meloet_os::unsupported())
}

pub(crate) fn connect(_: &Path) -> io::Result<()> {
    Err(meloet_os::unsupported())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

    fn options(name: &str) -> Options {
        let mut options = Options::from_env();
        options.pipe = Some(PathBuf::from(format!(
            r"\\.\pipe\meloet-ai-test-{}-{name}",
            std::process::id()
        )));
        options
    }

    fn block_on<F: Future>(f: F) -> F::Output {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(f)
    }

    fn client(options: &Options) -> NamedPipeClient {
        ClientOptions::new()
            .open(options.pipe.as_ref().unwrap())
            .unwrap()
    }

    /// The port of `options` can be opened again at once.
    async fn reopens(options: &Options) {
        let started = Instant::now();
        let again = open(options).await;
        assert!(again.is_ok(), "{:?}", again.err());
        assert!(started.elapsed() < LET_GO, "{:?}", started.elapsed());
    }

    #[test]
    fn the_pipe_is_named_after_this_user() {
        let pipe = pipe_of_this_user().unwrap();
        let sid = (pipe.to_str().unwrap())
            .strip_prefix(r"\\.\pipe\meloet-ai-S-1-")
            .unwrap();
        assert!(
            sid.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
            "{sid}"
        );
        assert_eq!(Options::from_env().pipe, Some(pipe));
    }

    #[test]
    fn a_name_in_use_is_not_taken() {
        let options = options("in-use");
        block_on(async {
            let first = open(&options).await.unwrap();
            assert!(matches!(open(&options).await, Err(OpenError::InUse)));
            drop(first);
            reopens(&options).await;
            // A pipe another program made under the name, as this user: never served.
            let theirs = ServerOptions::new()
                .create(options.pipe.as_ref().unwrap())
                .unwrap();
            assert!(matches!(open(&options).await, Err(OpenError::InUse)));
            drop(theirs);
        });
    }

    /// A pipe of one instance at most: no next instance can be made. The connection is not
    /// handed out, so the port never holds no instance and its name stays its own.
    #[test]
    fn the_name_stays_the_ports_when_no_next_instance_can_be_made() {
        use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;

        let options = options("held");
        let name = options.pipe.clone().unwrap();
        block_on(async {
            let security = meloet_os::user::only_this_user_not_lower().unwrap();
            let one_at_most = |first| {
                let mut security = security;
                // SAFETY: `security` points at a descriptor that lives as long as the process.
                unsafe {
                    (ServerOptions::new())
                        .first_pipe_instance(first)
                        .max_instances(1)
                        .create_with_security_attributes_raw(
                            &name,
                            (&mut security as *mut SECURITY_ATTRIBUTES).cast(),
                        )
                }
            };
            let Ok(First::Made(port, first)) = first_instance(&name, one_at_most) else {
                panic!("no first instance");
            };
            let socket = Socket {
                port,
                security,
                first,
            };
            let mut listener = Listener::new(socket).unwrap();
            let mut refused = client(&options);
            assert!(listener.accept().await.is_err(), "handed out the last one");
            let mut rest = Vec::new();
            let read = tokio::time::timeout(LET_GO, refused.read_to_end(&mut rest)).await;
            assert!(read.is_ok(), "the client is still connected");
            assert!(rest.is_empty());
            drop(refused);
            // The pipe is still there: full (busy) for another instance.
            let theirs = ServerOptions::new().first_pipe_instance(true).create(&name);
            assert_eq!(
                theirs.err().and_then(|e| e.raw_os_error()),
                Some(ERROR_PIPE_BUSY as i32),
                "another program took the name"
            );
            // The same instance waits for the next client.
            let again = async {
                tokio::time::sleep(AGAIN).await;
                client(&options)
            };
            let (accepted, _again) = tokio::join!(listener.accept(), again);
            assert!(accepted.is_err());
        });
    }

    #[test]
    fn no_name_no_port() {
        let mut options = options("none");
        options.pipe = None;
        block_on(async {
            assert!(matches!(open(&options).await, Err(OpenError::NoPlace)));
        });
    }

    /// Much more than the pipe's buffers, both ways at once.
    #[test]
    fn a_connection_carries_much_both_ways() {
        let options = options("much");
        let sent: Vec<u8> = (0..3 << 20).map(|i: u32| (i % 251) as u8).collect();
        block_on(async {
            let (socket, _bound) = open(&options).await.unwrap();
            let mut listener = Listener::new(socket).unwrap();
            let serving = async {
                let (stream, user) = listener.accept().await.unwrap();
                assert_eq!(user.unwrap(), meloet_os::user::id());
                let (mut from, mut to) = tokio::io::split(stream);
                tokio::io::copy(&mut from, &mut to).await.unwrap()
            };
            let asking = async {
                let (mut from, mut to) = tokio::io::split(client(&options));
                let writing = async {
                    to.write_all(&sent).await.unwrap();
                    to
                };
                let reading = async {
                    let mut back = vec![0u8; sent.len()];
                    from.read_exact(&mut back).await.unwrap();
                    back
                };
                let (to, back) = tokio::join!(writing, reading);
                drop(from.unsplit(to));
                back
            };
            let (copied, back) = tokio::join!(serving, asking);
            assert_eq!(copied, sent.len() as u64);
            assert!(back == sent, "the bytes came back as they went");
            drop(listener);
            reopens(&options).await;
        });
    }

    #[test]
    fn a_port_closes_with_no_client() {
        let options = options("no-client");
        block_on(async {
            let (socket, _bound) = open(&options).await.unwrap();
            let mut listener = Listener::new(socket).unwrap();
            let waited = tokio::time::timeout(AGAIN, listener.accept()).await;
            assert!(waited.is_err(), "nobody connected");
            drop(listener);
            reopens(&options).await;
        });
    }

    /// A connection that is dropped ends at once for the client, even while an answer the
    /// client does not read is on its way.
    #[test]
    fn a_port_closes_with_a_client_that_reads_nothing() {
        let options = options("client");
        block_on(async {
            let (socket, _bound) = open(&options).await.unwrap();
            let mut listener = Listener::new(socket).unwrap();
            let mut client = client(&options);
            let (mut stream, _) = listener.accept().await.unwrap();
            // The pipe takes the whole write and has it on the way; the next one waits for it.
            let big = vec![b'x'; 1 << 20];
            stream.write_all(&big).await.unwrap();
            let stuck = tokio::time::timeout(Duration::from_millis(100), stream.write_all(b"y"));
            assert!(stuck.await.is_err(), "the client read the first write");
            drop(stream);
            drop(listener);
            let mut rest = Vec::new();
            let read = tokio::time::timeout(LET_GO, client.read_to_end(&mut rest)).await;
            assert!(read.is_ok(), "the client is still connected");
            assert!(rest.len() < big.len(), "{}", rest.len());
            reopens(&options).await;
        });
    }

    /// The switch goes off while a connection still has answers on their way (rmcp lets them
    /// finish for up to 2 s, longer when the client reads nothing), and on again: the port
    /// opens at once, joining the pipe the connection holds, and the name stays this
    /// process's pipe throughout.
    #[test]
    fn a_port_opens_again_at_once_while_a_connection_of_the_last_one_goes_on() {
        let options = options("again");
        let name = options.pipe.clone().unwrap();
        block_on(async {
            let (socket, _bound) = open(&options).await.unwrap();
            let mut listener = Listener::new(socket).unwrap();
            let mut old = client(&options);
            let (mut stream, _) = listener.accept().await.unwrap();
            drop(listener);
            reopens(&options).await;
            let (socket, _bound) = open(&options).await.unwrap();
            // A second port in this process is refused at once, as another meloet's would be.
            let started = Instant::now();
            assert!(matches!(open(&options).await, Err(OpenError::InUse)));
            assert!(started.elapsed() < LET_GO, "{:?}", started.elapsed());
            let mut listener = Listener::new(socket).unwrap();
            stream.write_all(b"old").await.unwrap();
            let mut got = [0; 3];
            old.read_exact(&mut got).await.unwrap();
            assert_eq!(&got, b"old");
            let _new = client(&options);
            let (fresh, user) = listener.accept().await.unwrap();
            assert_eq!(user.unwrap(), meloet_os::user::id());
            drop(stream);
            drop(old);
            let theirs = ServerOptions::new().first_pipe_instance(true).create(&name);
            assert_eq!(
                theirs.err().and_then(|e| e.raw_os_error()),
                Some(ERROR_ACCESS_DENIED as i32),
                "another program took the name"
            );
            drop(fresh);
            drop(listener);
            assert!(held().iter().all(|h| h.name != name), "still counted");
            reopens(&options).await;
        });
    }

    /// A copy of this process's token at the integrity level `level` (`0x2000` medium, `0x1000`
    /// low, `0` untrusted), to act with on a thread: a user may lower a copy of their own token.
    fn token_at(level: u32) -> OwnedHandle {
        use windows_sys::Win32::Security::{
            DuplicateTokenEx, SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation,
            TOKEN_ADJUST_DEFAULT, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_MANDATORY_LABEL,
            TokenImpersonation, TokenIntegrityLevel,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        /// `SE_GROUP_INTEGRITY`.
        const INTEGRITY: u32 = 0x20;

        let mut process = null_mut();
        // SAFETY: the pseudo handle of this process needs no closing; `process` is writable.
        let opened =
            unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE, &mut process) };
        assert_ne!(opened, 0, "{}", io::Error::last_os_error());
        // SAFETY: a handle just opened, owned by nothing else.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        let mut copy = null_mut();
        // SAFETY: a live token opened to be copied; `copy` is writable.
        let made = unsafe {
            DuplicateTokenEx(
                process.as_raw_handle(),
                TOKEN_QUERY | TOKEN_IMPERSONATE | TOKEN_ADJUST_DEFAULT,
                std::ptr::null(),
                SecurityImpersonation,
                TokenImpersonation,
                &mut copy,
            )
        };
        assert_ne!(made, 0, "{}", io::Error::last_os_error());
        // SAFETY: a handle just made, owned by nothing else.
        let copy = unsafe { OwnedHandle::from_raw_handle(copy) };
        let mut sid = [1, 1, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0];
        sid[8..].copy_from_slice(&level.to_le_bytes());
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: sid.as_mut_ptr().cast(),
                Attributes: INTEGRITY,
            },
        };
        // SAFETY: a live token opened to change its defaults; the label and its SID live
        // through the call.
        let set = unsafe {
            SetTokenInformation(
                copy.as_raw_handle(),
                TokenIntegrityLevel,
                (&label as *const TOKEN_MANDATORY_LABEL).cast(),
                (size_of::<TOKEN_MANDATORY_LABEL>() + sid.len()) as u32,
            )
        };
        assert_ne!(set, 0, "{}", io::Error::last_os_error());
        copy
    }

    /// Opens the client end of `pipe` asking for `access`, on a thread acting with `token`.
    fn open_as(token: &OwnedHandle, pipe: &Path, access: u32) -> io::Result<OwnedHandle> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING};
        use windows_sys::Win32::System::Threading::SetThreadToken;

        let token = token.try_clone().unwrap();
        let wide: Vec<u16> = pipe.as_os_str().encode_wide().chain([0]).collect();
        std::thread::spawn(move || {
            // SAFETY: a live impersonation token; this thread acts with it until it reverts.
            let acting = unsafe { SetThreadToken(std::ptr::null(), token.as_raw_handle()) };
            assert_ne!(acting, 0, "{}", io::Error::last_os_error());
            // SAFETY: `wide` is NUL-terminated; no security attributes, no template.
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    access,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                )
            };
            let failed = io::Error::last_os_error();
            // SAFETY: a plain call.
            assert_ne!(unsafe { RevertToSelf() }, 0);
            match handle == INVALID_HANDLE_VALUE {
                true => Err(failed),
                // SAFETY: a handle just opened, owned by nothing else.
                false => Ok(unsafe { OwnedHandle::from_raw_handle(handle) }),
            }
        })
        .join()
        .unwrap()
    }

    /// A process of this user at a lower integrity level (a sandboxed browser, an app
    /// container) cannot open the pipe at all: not to read only, nor asking for no right, which
    /// would hold one of the link's connections without a word. At medium, the level of the
    /// bridge an AI app starts, every one of these opens is let in.
    #[test]
    fn a_process_at_a_lower_level_cannot_open_the_pipe_at_all() {
        use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
        use windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;

        let options = options("level");
        let pipe = options.pipe.clone().unwrap();
        let opens = [
            GENERIC_READ | GENERIC_WRITE,
            GENERIC_READ,
            FILE_READ_ATTRIBUTES,
            0,
        ];
        block_on(async {
            let (socket, _bound) = open(&options).await.unwrap();
            let mut listener = Listener::new(socket).unwrap();
            for level in [0x1000, 0] {
                let token = token_at(level);
                for access in opens {
                    assert_eq!(
                        open_as(&token, &pipe, access)
                            .err()
                            .and_then(|e| e.raw_os_error()),
                        Some(ERROR_ACCESS_DENIED as i32),
                        "level {level:#x}, access {access:#x}"
                    );
                }
            }
            let waited = tokio::time::timeout(AGAIN, listener.accept()).await;
            assert!(waited.is_err(), "a lower level connected");
            let medium = token_at(0x2000);
            for access in opens {
                let opened = open_as(&medium, &pipe, access);
                assert!(opened.is_ok(), "access {access:#x}: {:?}", opened.err());
                let (_connected, _) = listener.accept().await.unwrap();
            }
        });
    }
}
