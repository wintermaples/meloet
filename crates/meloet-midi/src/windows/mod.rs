//! WinRT's `Windows.Devices.Midi`: the MIDI input ports (`MidiInPort`) and the device watcher
//! that tells of them, and what Windows says of why a keyboard may not show. No output yet:
//! sending, and the virtual keyboard and synth, answer "not supported".

mod com;
pub(crate) mod input;
mod look;
pub(crate) mod output;
pub(crate) mod vkeys;
mod winrt;

use crate::MidiError;

fn unsupported(doing: &'static str) -> MidiError {
    MidiError::io(doing)(meloet_os::unsupported())
}

/// [`MidiError::Os`] for what Windows said while `doing`.
fn winrt_error(doing: &'static str) -> impl FnOnce(windows::core::Error) -> MidiError {
    move |source| MidiError::Os {
        doing,
        source: Box::new(source),
    }
}
