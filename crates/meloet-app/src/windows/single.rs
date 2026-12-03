//! Not written for Windows yet: there is no lock, and no socket is made or reached.

use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Listener(Infallible);

impl Listener {
    pub fn try_clone(&self) -> io::Result<Listener> {
        match self.0 {}
    }

    pub fn incoming(&self) -> std::iter::Empty<io::Result<Stream>> {
        match self.0 {}
    }
}

pub struct Stream(Infallible);

impl Stream {
    pub fn set_read_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        match self.0 {}
    }

    pub fn set_write_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        match self.0 {}
    }

    pub fn shutdown(&self, _: Shutdown) -> io::Result<()> {
        match self.0 {}
    }
}

impl Read for Stream {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        match self.0 {}
    }
}

impl Write for Stream {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match self.0 {}
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0 {}
    }
}

pub fn take_lock(_: &Path) -> io::Result<Option<File>> {
    Err(meloet_os::unsupported())
}

pub fn bind(_: &Path) -> io::Result<Listener> {
    Err(meloet_os::unsupported())
}

pub fn connect(_: &Path) -> io::Result<Stream> {
    Err(meloet_os::unsupported())
}

pub fn peer_uid(stream: &Stream) -> io::Result<u32> {
    match stream.0 {}
}

/// A path from the bytes [`std::ffi::OsStr::as_encoded_bytes`] gave, when they are UTF-8.
pub fn path_of(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// No desktop token is known here.
pub fn activation_token() -> Option<String> {
    None
}
