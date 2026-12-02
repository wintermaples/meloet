//! Not written for Windows yet: the link opens no socket here.

use std::io;
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub(crate) enum Socket {}

pub(crate) fn bind(_: &Path) -> io::Result<Socket> {
    Err(meloet_os::unsupported())
}

pub(crate) fn connect(_: &Path) -> io::Result<()> {
    Err(meloet_os::unsupported())
}

/// A connection; none is made here.
pub(crate) enum Stream {}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match *self {}
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        match *self {}
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match *self {}
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        match *self {}
    }
}

pub(crate) enum Listener {}

impl Listener {
    pub(crate) fn new(socket: Socket) -> io::Result<Listener> {
        match socket {}
    }

    pub(crate) async fn accept(&self) -> io::Result<(Stream, io::Result<u32>)> {
        match *self {}
    }
}
