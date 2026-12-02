//! Not supported yet: no memory can be made or handed over here.

use std::convert::Infallible;
use std::io;
use std::process::Stdio;

pub(crate) struct Memory(Infallible);

impl Memory {
    pub(crate) fn create(_: usize) -> io::Result<Memory> {
        Err(meloet_os::unsupported())
    }

    pub(crate) fn from_handle(handle: super::launch::Handle) -> Memory {
        handle.never()
    }

    pub(crate) fn len(&self) -> io::Result<usize> {
        match self.0 {}
    }

    pub(crate) fn sealed(&self) -> bool {
        match self.0 {}
    }

    pub(crate) fn map(&self, _: usize) -> io::Result<*mut u8> {
        match self.0 {}
    }

    pub(crate) fn hand(&self) -> io::Result<Stdio> {
        match self.0 {}
    }
}

/// # Safety
/// Never called: no mapping is made here.
pub(crate) unsafe fn unmap(_: *mut u8, _: usize) {}
