use std::convert::Infallible;

use crate::{MidiError, MidiOptions, OutEvent, OutPort};

/// Never made here: [`Port::open`] answers "not supported".
pub(crate) struct Port {
    never: Infallible,
}

impl Port {
    pub(crate) fn open() -> Result<Port, MidiError> {
        Err(super::unsupported("open the MIDI output"))
    }

    pub(crate) fn set_ports(&mut self, _ports: Vec<OutPort>) {
        match self.never {}
    }

    pub(crate) fn send(&self, _id: &str, _event: OutEvent) {
        match self.never {}
    }
}

/// No ports to send to.
pub(crate) fn list_out_ports(_options: MidiOptions) -> Result<Vec<OutPort>, MidiError> {
    Ok(Vec::new())
}

/// Nothing to set.
pub(crate) fn set_timer_slack() {}
