use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use crate::Options;
use crate::port::OpenError;

pub(crate) const NO_PLACE: &str = "XDG_RUNTIME_DIR is not set";
pub(crate) const IN_USE: &str = "another meloet has the socket";

/// The socket's file, taken away when the port closes.
pub(crate) type Bound = meloet_os::socket::SocketFile;

/// Where the socket is (or would be).
pub(crate) fn place(options: &Options) -> Option<PathBuf> {
    (options.runtime_dir.as_ref()).map(|d| d.join(crate::DIR).join(crate::SOCKET))
}

/// Binds the socket of `options`.
pub(crate) async fn open(options: &Options) -> Result<(Socket, Bound), OpenError> {
    crate::port::open(options.runtime_dir.as_deref(), crate::port::my_uid())
}

/// A Unix socket bound and not blocking, before the link's runtime takes it.
pub(crate) struct Socket(UnixListener);

/// Binds `path`. The umask is not touched (it is the whole process's): the socket is narrowed
/// to 0600 right after it is made, and until then the 0700 folder keeps everyone else out.
pub(crate) fn bind(path: &Path) -> io::Result<Socket> {
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(Socket(listener))
}

/// Whether a socket at `path` answers.
pub(crate) fn connect(path: &Path) -> io::Result<()> {
    UnixStream::connect(path).map(drop)
}

pub(crate) type Stream = tokio::net::UnixStream;

/// The socket, in the link's runtime.
pub(crate) struct Listener(tokio::net::UnixListener);

impl Listener {
    /// Only inside the link's runtime.
    pub(crate) fn new(socket: Socket) -> io::Result<Listener> {
        tokio::net::UnixListener::from_std(socket.0).map(Listener)
    }

    /// The next connection, and the user on its other end.
    pub(crate) async fn accept(&self) -> io::Result<(Stream, io::Result<u32>)> {
        let (stream, _) = self.0.accept().await?;
        let uid = stream.peer_cred().map(|c| c.uid());
        Ok((stream, uid))
    }
}
