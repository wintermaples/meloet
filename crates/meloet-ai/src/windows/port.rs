//! The port on Windows: the named pipe `\\.\pipe\meloet-ai-<SID>` (docs/architecture.md 24-12).
//! A pipe has no file and no folder: it goes with the last handle of this process. This user
//! owns it and is the only one let in, no other PC may open it, the first instance must be the
//! first of its name (a pipe another program made under the name is never served), the port
//! holds an instance of it until it closes (so every later instance joins this pipe), and the
//! token of whoever connects is asked for its user again.

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::ptr::null_mut;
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

/// How long a port closed a moment ago may keep its name: its connections let go of their
/// instances once their tasks have ended.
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
    name: PathBuf,
    security: SECURITY_ATTRIBUTES,
    first: NamedPipeServer,
}

/// The pipe has no file to take away.
pub(crate) struct Bound;

impl Bound {
    pub(crate) fn remove(&self) {}
}

/// Makes the first instance of the pipe of `options`.
pub(crate) async fn open(options: &Options) -> Result<(Socket, Bound), OpenError> {
    let name = options.pipe.clone().ok_or(OpenError::NoPlace)?;
    let security = meloet_os::user::only_this_user()?;
    let until = Instant::now() + LET_GO;
    let first = loop {
        match create(&name, security, true) {
            Ok(first) => break first,
            Err(e) if e.raw_os_error() != Some(ERROR_ACCESS_DENIED as i32) => {
                return Err(e.into());
            }
            Err(_) if Instant::now() >= until => return Err(OpenError::InUse),
            Err(_) => tokio::time::sleep(AGAIN).await,
        }
    };
    let socket = Socket {
        name,
        security,
        first,
    };
    Ok((socket, Bound))
}

/// An instance of the pipe: bytes both ways, no client of another PC. Every instance gets the
/// same settings; a pipe keeps the security of its first one. `security` is
/// [`meloet_os::user::only_this_user`]: this user owns the pipe and is the only one let in,
/// with every right. No mandatory label: the pipe is of the medium level, so a process of this
/// user at a lower level or in an app container cannot open it either.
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

/// The pipe, in the link's runtime.
pub(crate) struct Listener {
    name: PathBuf,
    security: SECURITY_ATTRIBUTES,
    /// The instance the next client connects to. The listener never lets go of its last
    /// instance: with none, the name would be free for another program's pipe, which the
    /// next instance, not the first of its name, would join.
    waiting: NamedPipeServer,
}

impl Listener {
    /// Only inside the link's runtime.
    pub(crate) fn new(socket: Socket) -> io::Result<Listener> {
        Ok(Listener {
            name: socket.name,
            security: socket.security,
            waiting: socket.first,
        })
    }

    /// The next connection, and the user on its other end: this user's number when the
    /// client's token is of this user (the SIDs compared whole), else an error. Nothing is lost
    /// when it is dropped while it waits. A connection is handed out only once the next
    /// instance waits; when that cannot be made, the client is cut off and its instance waits
    /// again from the next call (a client in between finds the pipe busy).
    pub(crate) async fn accept(&mut self) -> io::Result<(Stream, io::Result<u32>)> {
        if let Err(e) = self.waiting.connect().await {
            // The failed instance gives way to a new one, made while it is still there.
            match create(&self.name, self.security, false) {
                Ok(fresh) => self.waiting = fresh,
                Err(_) => {
                    let _ = self.waiting.disconnect();
                }
            }
            return Err(e);
        }
        let next = match create(&self.name, self.security, false) {
            Ok(next) => next,
            Err(e) => {
                let _ = self.waiting.disconnect();
                return Err(e);
            }
        };
        let connected = std::mem::replace(&mut self.waiting, next);
        let user =
            client_sid(&connected).and_then(|sid| match Some(&sid[..]) == meloet_os::user::sid() {
                true => Ok(meloet_os::user::id()),
                false => Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "another user ({})",
                        meloet_os::user::sid_text_of(&sid).unwrap_or_default()
                    ),
                )),
            });
        Ok((Stream(connected), user))
    }
}

/// A connection. Dropped, it is cut off at once: what the client has not read is lost, and a
/// write the client does not take cannot keep the pipe's name alive.
pub(crate) struct Stream(NamedPipeServer);

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.0.disconnect();
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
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
            let mut security = meloet_os::user::only_this_user().unwrap();
            // SAFETY: `security` points at a descriptor that lives as long as the process.
            let first = unsafe {
                (ServerOptions::new())
                    .first_pipe_instance(true)
                    .max_instances(1)
                    .create_with_security_attributes_raw(
                        &name,
                        (&mut security as *mut SECURITY_ATTRIBUTES).cast(),
                    )
            }
            .unwrap();
            let socket = Socket {
                name: name.clone(),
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
}
