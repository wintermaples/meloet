//! Not written for Windows yet: meloet opens no socket there, so there is no place to look in
//! and nothing to connect to.

use std::fs::FileType;
use std::io::{self, Read, Write};
use std::path::Path;

use crate::place::Place;

/// A connection to meloet; none can be made here.
pub enum Stream {}

impl Stream {
    pub fn try_clone(&self) -> io::Result<Stream> {
        match *self {}
    }
}

impl Read for Stream {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        match *self {}
    }
}

impl Write for Stream {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match *self {}
    }

    fn flush(&mut self) -> io::Result<()> {
        match *self {}
    }
}

pub fn connect(_: &Path) -> io::Result<Stream> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not supported on this OS",
    ))
}

pub fn uid() -> Option<u32> {
    None
}

pub fn is_socket(_: &FileType) -> bool {
    false
}

/// Why [`places`] has none.
pub const NO_PLACE: &str = "meloet opens no socket on this OS";

pub fn places() -> Vec<Place> {
    Vec::new()
}

/// The variables the report names: those always shown, and those shown only when set.
pub fn report_vars() -> (&'static [&'static str], &'static [&'static str]) {
    (&["PATH"], &[])
}
