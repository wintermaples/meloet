//! No MIDI on Windows yet: nothing opens, and no port is there.

pub(crate) mod input;
pub(crate) mod output;
pub(crate) mod vkeys;

use crate::MidiError;

fn unsupported(doing: &'static str) -> MidiError {
    MidiError::io(doing)(meloet_os::unsupported())
}
