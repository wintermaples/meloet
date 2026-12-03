//! Not supported yet: no channel, child handle or memory can be made here, and nothing is
//! handed over, so the functions that would act on one are never called.

use std::convert::Infallible;
use std::fs::File;
use std::io;
use std::process::Stdio;
use std::time::Duration;

use crate::launch::Handed;

pub(crate) struct Handle(Infallible);

impl Handle {
    pub(crate) fn never(&self) -> ! {
        match self.0 {}
    }
}

pub(crate) struct Channel(Infallible);

pub(crate) fn hand_channel(channel: &Channel) -> io::Result<Stdio> {
    match channel.0 {}
}

pub(crate) fn hand_file(_: &File) -> io::Result<Stdio> {
    Err(meloet_os::unsupported())
}

pub(crate) fn pair() -> io::Result<(Channel, Channel)> {
    Err(meloet_os::unsupported())
}

pub(crate) fn set_read_timeout(channel: &Channel, _: Option<Duration>) -> io::Result<()> {
    match channel.0 {}
}

pub(crate) fn set_write_timeout(channel: &Channel, _: Option<Duration>) -> io::Result<()> {
    match channel.0 {}
}

pub(crate) fn read(channel: &mut Channel, _: &mut [u8]) -> io::Result<usize> {
    match channel.0 {}
}

pub(crate) fn write(channel: &mut Channel, _: &[u8]) -> io::Result<usize> {
    match channel.0 {}
}

pub(crate) fn flush(channel: &mut Channel) -> io::Result<()> {
    match channel.0 {}
}

pub(crate) fn read_now(channel: &Channel, _: &mut [u8]) -> io::Result<usize> {
    match channel.0 {}
}

pub(crate) fn write_now(channel: &Channel, _: &[u8]) -> io::Result<usize> {
    match channel.0 {}
}

pub(crate) fn channel_from(handle: Handle) -> Channel {
    handle.never()
}

pub(crate) fn file_from(handle: Handle) -> File {
    handle.never()
}

pub(crate) fn low_priority() {}

pub(crate) fn wait_readable(channel: &Channel, _: Duration) -> bool {
    match channel.0 {}
}

pub(crate) fn wait_writable(channel: &Channel, _: Duration) -> bool {
    match channel.0 {}
}

pub(crate) struct PidFd(Infallible);

impl PidFd {
    pub(crate) fn open(_: u32) -> io::Result<PidFd> {
        Err(meloet_os::unsupported())
    }

    pub(crate) fn exited(&self, _: Duration) -> bool {
        match self.0 {}
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        match self.0 {}
    }
}

/// Nothing is handed over.
pub(crate) fn take_stdio(_: bool) -> Handed {
    Handed {
        input: None,
        output: None,
    }
}

pub(crate) fn is_socket(handle: &Handle) -> bool {
    handle.never()
}

pub(crate) fn die_with_parent(_: Option<u32>) {}
