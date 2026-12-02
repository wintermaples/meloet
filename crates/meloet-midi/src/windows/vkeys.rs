use std::convert::Infallible;
use std::time::Duration;

use crate::vkeys::KeyboardPort;
use crate::{MidiError, MidiEvent, OutEvent};

/// Never made here: [`Synth::open`] answers "not supported".
pub(crate) struct Synth {
    never: Infallible,
}

impl Synth {
    pub(crate) fn open(_client_name: &str) -> Result<Self, MidiError> {
        Err(super::unsupported("open the virtual synth"))
    }

    pub(crate) fn address(&self) -> String {
        match self.never {}
    }

    pub(crate) fn read(&self, _timeout: Duration) -> Option<(OutEvent, u64)> {
        match self.never {}
    }
}

/// Never made here: [`Keyboard::open`] answers "not supported".
pub(crate) struct Keyboard {
    never: Infallible,
}

impl Keyboard {
    pub(crate) fn open(_client_name: &str, _with_buttons: bool) -> Result<Self, MidiError> {
        Err(super::unsupported("open the virtual keyboard"))
    }

    pub(crate) fn address(&self) -> String {
        match self.never {}
    }

    pub(crate) fn send(
        &self,
        _from: KeyboardPort,
        _channel: u8,
        _event: MidiEvent,
    ) -> Result<(u64, u64), MidiError> {
        match self.never {}
    }
}
