//! The ALSA sequencer.

pub(crate) mod input;
pub(crate) mod output;
mod rules;
pub(crate) mod vkeys;

use crate::MidiError;

/// [`MidiError::Os`] for what the sequencer said while `doing`.
fn alsa_error(doing: &'static str) -> impl FnOnce(alsa::Error) -> MidiError {
    move |source| MidiError::Os {
        doing,
        source: Box::new(source),
    }
}
