//! The port on Windows: the named pipe `\\.\pipe\meloet-ai-<SID>` (docs/architecture.md 24-12).
//! A pipe has no file and no folder: it goes with the last handle of this process. This user
//! owns it and is the only one let in, no other PC may open it, the first instance must be the
//! first of its name (a pipe another program made under the name is never served), and the
//! token of whoever connects is asked for its user again.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::ptr::null_mut;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, PSECURITY_DESCRIPTOR, PSID, RevertToSelf,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Pipes::ImpersonateNamedPipeClient;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, OpenProcessToken, OpenThreadToken,
};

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
    let me = User::of_this_process().ok()?;
    Some(PathBuf::from(format!(r"\\.\pipe\meloet-ai-{}", me.text)))
}

/// Where the port is (or would be).
pub(crate) fn place(options: &Options) -> Option<PathBuf> {
    options.pipe.clone()
}

/// The pipe's first instance, made inside the link's runtime (a pipe joins it when made).
pub(crate) struct Socket {
    name: PathBuf,
    me: User,
    security: Security,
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
    let me = User::of_this_process()?;
    let security = Security::of(&me.text)?;
    let until = Instant::now() + LET_GO;
    let first = loop {
        match create(&name, &security, true) {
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
        me,
        security,
        first,
    };
    Ok((socket, Bound))
}

/// An instance of the pipe: bytes both ways, no client of another PC. Every instance gets the
/// same settings; a pipe keeps the security of its first one.
fn create(name: &Path, security: &Security, first: bool) -> io::Result<NamedPipeServer> {
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0,
        bInheritHandle: 0,
    };
    let mut options = ServerOptions::new();
    options
        .pipe_mode(PipeMode::Byte)
        .reject_remote_clients(true)
        .first_pipe_instance(first);
    // SAFETY: `attributes` points at a live security descriptor; both live through the call.
    unsafe {
        options.create_with_security_attributes_raw(
            name,
            (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

/// The pipe, in the link's runtime.
pub(crate) struct Listener {
    name: PathBuf,
    me: User,
    security: Security,
    /// The instance the next client connects to; `None` when it could not be made.
    waiting: Option<NamedPipeServer>,
}

impl Listener {
    /// Only inside the link's runtime.
    pub(crate) fn new(socket: Socket) -> io::Result<Listener> {
        Ok(Listener {
            name: socket.name,
            me: socket.me,
            security: socket.security,
            waiting: Some(socket.first),
        })
    }

    /// The next connection, and the user on its other end: this user's number when the
    /// client's token is of this user (the SIDs compared whole), else an error. Nothing is lost
    /// when it is dropped while it waits.
    pub(crate) async fn accept(&mut self) -> io::Result<(Stream, io::Result<u32>)> {
        let waiting = match &self.waiting {
            Some(waiting) => waiting,
            None => self
                .waiting
                .insert(create(&self.name, &self.security, false)?),
        };
        if let Err(e) = waiting.connect().await {
            self.waiting = None;
            return Err(e);
        }
        let Some(connected) = self.waiting.take() else {
            return Err(io::ErrorKind::NotConnected.into());
        };
        // A client that comes now finds the next instance at once.
        self.waiting = create(&self.name, &self.security, false).ok();
        let user = client_sid(&connected).and_then(|sid| match sid == self.me.sid {
            true => Ok(meloet_os::user::id()),
            false => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("another user ({})", sid_text(&sid).unwrap_or_default()),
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
    token_user(&token)
}

/// A user: their SID, and its text (`S-1-5-21-…`).
struct User {
    sid: Vec<u8>,
    text: String,
}

impl User {
    fn of_this_process() -> io::Result<User> {
        let mut token = null_mut();
        // SAFETY: the pseudo handle of this process needs no closing; `token` is writable.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a handle just opened, owned by nothing else.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let sid = token_user(&token)?;
        let text = sid_text(&sid)?;
        Ok(User { sid, text })
    }
}

/// The SID of a token's user, as bytes.
fn token_user(token: &OwnedHandle) -> io::Result<Vec<u8>> {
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
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID is inside the buffer;
    // IsValidSid reads only what the SID's own head says it holds, as long as GetLengthSid says.
    unsafe {
        let sid = (*(buffer.as_ptr() as *const TOKEN_USER)).User.Sid;
        if sid.is_null() || IsValidSid(sid) == 0 {
            return Err(io::Error::other("the token has no valid user SID"));
        }
        Ok(std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize).to_vec())
    }
}

/// `S-1-5-21-…` of a whole SID.
fn sid_text(sid: &[u8]) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: `sid` is a whole SID (from `token_user`); `text` is writable and freed below.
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

/// The pipe's security: this user owns it and is the only one let in, with every right. No
/// mandatory label: the pipe is of the medium level, so a process of this user at a lower
/// level or in an app container cannot open it either.
struct Security(PSECURITY_DESCRIPTOR);

impl Security {
    fn of(user: &str) -> io::Result<Security> {
        let sddl: Vec<u16> = (format!("O:{user}D:P(A;;GA;;;{user})").encode_utf16())
            .chain([0])
            .collect();
        let mut descriptor = null_mut();
        // SAFETY: `sddl` is NUL-terminated; the descriptor made is freed when dropped.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Security(descriptor))
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: the descriptor was made by LocalAlloc and is freed once.
        unsafe { LocalFree(self.0) };
    }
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
