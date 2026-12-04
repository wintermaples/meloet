//! The thread that listens to the PC's sound system (PipeWire; on Windows the MMDevice API) and
//! hands out a fresh picture whenever something changes.

use std::fmt;

use crate::DevicesPicture;
use crate::imp::watcher::Watching;

#[derive(Debug)]
pub enum DevicesError {
    /// The watcher thread could not be started.
    Thread(String),
    /// PipeWire could not be reached.
    PipeWire(String),
    /// Windows' MMDevice API could not be used, or could not list the endpoints.
    MmDevice(String),
    /// This OS has no watcher yet.
    Unsupported,
}

impl fmt::Display for DevicesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Thread(e) => write!(f, "could not start the device watcher thread: {e}"),
            Self::PipeWire(e) => write!(f, "could not connect to PipeWire: {e}"),
            Self::MmDevice(e) => write!(f, "could not read the audio devices of Windows: {e}"),
            Self::Unsupported => write!(f, "could not watch the devices: not supported on this OS"),
        }
    }
}

impl std::error::Error for DevicesError {}

/// What the watcher thread hands to its sink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicesEvent {
    Picture(DevicesPicture),
    /// The connection to PipeWire broke (the daemon stopped or restarted); on Windows, the
    /// endpoints could not be listed again or the audio service is not running. This is the
    /// last event; the thread has ended. Start a new watcher to connect again.
    Lost,
}

pub struct DeviceWatcher {
    /// Held for its drop, which ends the thread.
    _watching: Watching,
}

impl DeviceWatcher {
    /// `sink` is called on the watcher thread: once when the first picture is complete,
    /// then after every change (changes that come close together arrive as one picture), and
    /// with [`DevicesEvent::Lost`] if the connection breaks. Not called after [`Self::stop`].
    pub fn start(
        sink: impl FnMut(DevicesEvent) + Send + 'static,
    ) -> Result<DeviceWatcher, DevicesError> {
        Watching::start(sink).map(|watching| DeviceWatcher {
            _watching: watching,
        })
    }

    /// Ends the thread and waits for it. Dropping the watcher does the same.
    pub fn stop(self) {}
}
