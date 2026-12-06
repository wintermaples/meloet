use crate::imp::input::Listening;
use crate::{Keyboard, MidiError, MidiMessage, MidiOptions};

/// The sink in the form [`MidiInput::into_sink`] gives back.
pub type MidiSink = Box<dyn FnMut(MidiMessage) + Send>;

/// The keyboard input. Dropping it stops the thread, the same as [`MidiInput::stop`].
pub struct MidiInput {
    listening: Listening,
}

impl MidiInput {
    /// Starts listening to the OS's MIDI input (on Linux it joins the sequencer as "meloet")
    /// and starts the MIDI thread.
    ///
    /// The sink first gets one `Added` for every keyboard that is already there, then `Ready`,
    /// then events and plug changes as they happen. See the crate docs for what the sink may do.
    pub fn start(
        options: MidiOptions,
        sink: impl FnMut(MidiMessage) + Send + 'static,
    ) -> Result<MidiInput, MidiError> {
        Self::start_boxed(options, Box::new(sink)).map_err(|(e, _)| e)
    }

    /// [`MidiInput::start`] with a boxed sink. When the MIDI input cannot be opened the sink
    /// comes back with the error; when the thread cannot be started it is gone.
    pub fn start_boxed(
        options: MidiOptions,
        sink: MidiSink,
    ) -> Result<MidiInput, (MidiError, Option<MidiSink>)> {
        Listening::start(options, sink).map(|listening| MidiInput { listening })
    }

    /// Wakes the thread, lets it end, and waits for it. The sink is not called after this returns.
    pub fn stop(self) {}

    /// Stops the thread if it still runs, waits for it, and gives the sink back. `None` if the
    /// sink panicked.
    pub fn into_sink(self) -> Option<MidiSink> {
        self.listening.into_sink()
    }
}

/// The keyboard ports that exist right now, in client order.
pub fn list_ports(options: MidiOptions) -> Result<Vec<Keyboard>, MidiError> {
    crate::imp::input::list_ports(options)
}
