use std::convert::Infallible;

use crate::{Keyboard, MidiError, MidiOptions, MidiSink};

/// Never made here: [`Listening::start`] answers "not supported".
pub(crate) struct Listening {
    never: Infallible,
}

impl Listening {
    pub(crate) fn start(
        _options: MidiOptions,
        sink: MidiSink,
    ) -> Result<Listening, (MidiError, Option<MidiSink>)> {
        Err((super::unsupported("open the MIDI input"), Some(sink)))
    }

    pub(crate) fn into_sink(self) -> Option<MidiSink> {
        match self.never {}
    }
}

/// No keyboards.
pub(crate) fn list_ports(_options: MidiOptions) -> Result<Vec<Keyboard>, MidiError> {
    Ok(Vec::new())
}
