//! Keyboard input and hot-plug for meloet. On Linux this is the ALSA sequencer, on Windows
//! WinRT's `Windows.Devices.Midi` (input only so far).
//!
//! [`MidiInput::start`] owns one thread. Everything it learns goes to the sink as a
//! [`MidiMessage`], in the order it happened.
//!
//! # The sink contract
//!
//! The sink runs on the MIDI thread, once per message. While it runs, no other key is read, so
//! it must return fast: push to a wait-free ring, send on a channel, store to an atomic. No file
//! or network work, no lock that another thread may hold for long. A panic in the sink ends the
//! MIDI thread without a [`MidiMessage::Stopped`].
//!
//! When the thread ends on its own (the OS's MIDI service gave an error), the last message is
//! [`MidiMessage::Stopped`]. [`MidiInput::into_sink`] then gives the sink back for a new
//! [`MidiInput::start_boxed`].

#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("meloet-midi is written for Linux and Windows only");

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

// Pure, but only the Windows part uses them.
#[cfg_attr(not(windows), allow(dead_code))]
mod book;
#[cfg_attr(not(windows), allow(dead_code))]
mod gate;
mod input;
// Pure, but only the Linux part uses it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod keyclock;
#[cfg_attr(not(windows), allow(dead_code))]
mod openings;
mod output;
#[cfg_attr(not(windows), allow(dead_code))]
mod raw;
mod rules;
// Pure; only the Windows part finds any trouble so far.
#[cfg_attr(not(windows), allow(dead_code))]
mod trouble;
pub mod vkeys;

use std::fmt;

pub use input::{MidiInput, MidiSink, list_ports};
pub use output::{
    MidiOutput, OUT_PORT_NAME, OutDest, OutItem, OutSource, SourceId, list_out_ports,
};
pub use trouble::{Driver, Trouble};

/// Client name prefix of the virtual test keyboard. Clients whose name starts with this count as
/// keyboards only when [`MidiOptions::accept_virtual`] is set.
pub const VKEYS_CLIENT_NAME: &str = "meloet-vkeys";

/// The client name meloet joins the sequencer with, for listening and for sending.
pub const OWN_CLIENT_NAME: &str = "meloet";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        note: u8,
        velocity: u8,
    },
    NoteOff {
        note: u8,
        velocity: u8,
    },
    Control {
        controller: u8,
        value: u8,
    },
    /// −8192..=8191, 0 is the centre.
    PitchBend {
        value: i16,
    },
}

/// The transport and cursor buttons of the Mackie Control (MCU) protocol that meloet answers.
/// A button press is a note-on with velocity > 0 on any channel; the release is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Play,
    Stop,
    Record,
    Rewind,
    FastForward,
    Cycle,
    Up,
    Down,
    Left,
    Right,
    /// The middle of the cursor buttons ("zoom" in MCU).
    Middle,
}

impl Button {
    /// The button of an MCU note number.
    pub fn from_mcu_note(note: u8) -> Option<Button> {
        Some(match note {
            86 => Button::Cycle,
            91 => Button::Rewind,
            92 => Button::FastForward,
            93 => Button::Stop,
            94 => Button::Play,
            95 => Button::Record,
            96 => Button::Up,
            97 => Button::Down,
            98 => Button::Left,
            99 => Button::Right,
            100 => Button::Middle,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyboard {
    /// Made from the client name and the port name, so it stays the same when the keyboard is
    /// plugged in again (the ALSA address does not). A second keyboard with the same names gets
    /// `#2`, `#3`, … in the order it was seen.
    pub id: String,
    /// The ALSA client name, e.g. "Keystation 49 MK3". This is the name shown to people.
    pub name: String,
    pub port_name: String,
    /// Where the OS has the port, as people see it: on Linux the ALSA address, e.g. "28:0"; on
    /// Windows the keyboard's number among the plugged-in keyboards of its name, "1", "2", …
    /// (not the port's id). Empty when there is none.
    pub address: String,
}

impl Keyboard {
    /// [`Keyboard::address`].
    pub fn address(&self) -> String {
        self.address.clone()
    }

    /// "client name:port name client:port", the form shown as the MIDI input in the settings.
    pub fn label(&self) -> String {
        format!("{}:{} {}", self.name, self.port_name, self.address())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MidiMessage {
    Event {
        /// [`Keyboard::id`] of the sender.
        keyboard: String,
        /// The MIDI channel the event came on, 0..=15 (shown as 1..=16).
        channel: u8,
        event: MidiEvent,
        /// meloet's clock ([`monotonic_us`]): on Linux when the event arrived at the sequencer
        /// (its queue stamp), or when it was read if the sequencer gave no queue; on Windows when
        /// the port's handler began with the message. Never later than the read, and never
        /// before the time of an earlier event.
        t_us: u64,
    },
    Added(Keyboard),
    Removed {
        id: String,
    },
    /// A Mackie Control button pressed on a button port of a keyboard (a readable port after
    /// its key port). Notes of a button port never come as [`MidiMessage::Event`].
    Button {
        /// [`Keyboard::id`] of the sender.
        keyboard: String,
        button: Button,
    },
    /// Sent once: every keyboard that was already there at start has been reported as `Added`.
    Ready,
    /// The thread ended on its own; nothing follows. Keys and pedals held at this point get no
    /// release. Not sent when the input is stopped on purpose.
    Stopped {
        reason: String,
    },
    /// The ports meloet can send to ([`list_out_ports`]), all of them: once right after
    /// `Ready`, then whenever the list changes.
    Outputs(Vec<OutPort>),
    /// The MIDI thread fell so far behind that the OS dropped what was waiting: a key's or a
    /// pedal's release may be among it. The keyboards stay; what each of them holds should be
    /// let go. Keyboards that came or went meanwhile are reported after it.
    Overrun,
    /// Why a keyboard that is plugged in may not be heard, all the reasons seen now: after
    /// `Ready`, whenever they change (an empty list when the last one went). Only Windows
    /// tells it; Linux never does.
    Trouble(Vec<Trouble>),
}

/// A port of the sequencer that meloet can send to: an outside synth, a drum machine, a sound
/// module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutPort {
    /// Made like [`Keyboard::id`]: the same when the device is plugged in again.
    pub id: String,
    /// The ALSA client name, shown to people.
    pub name: String,
    pub port_name: String,
    /// Made like [`Keyboard::address`]: where [`MidiOutput`] sends.
    pub address: String,
}

/// What meloet sends out to a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutEvent {
    /// A note, a controller or the bend, on the MIDI channel `channel` (0..=15).
    Voice {
        channel: u8,
        event: MidiEvent,
    },
    /// The timing clock, 24 a quarter note.
    Clock,
    Start,
    Continue,
    Stop,
    /// The song position pointer, in sixteenth notes (0..=16383).
    SongPosition(u16),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiOptions {
    /// Also treat `meloet-vkeys*` clients as keyboards (for tests and measurements).
    pub accept_virtual: bool,
    /// Treat only `meloet-vkeys*` clients as keyboards and leave real ones out (to show the
    /// screens without a keyboard while one is plugged in).
    pub only_virtual: bool,
    /// When not empty, a virtual client counts only when its name is one of these, so that the
    /// virtual keyboards of other tests running on the same PC stay out.
    pub virtual_names: Vec<String>,
    /// For tests of what follows a failure: after this many key events the thread ends as if
    /// the sequencer had given an error, and sends [`MidiMessage::Stopped`].
    pub fail_after_events: Option<u32>,
}

impl MidiOptions {
    /// `accept_virtual` is on when the environment has `MELOET_ACCEPT_VIRTUAL=1`,
    /// `only_virtual` when it has `MELOET_ONLY_VIRTUAL=1`, `virtual_names` is
    /// `MELOET_VKEYS_NAME=<name>[,<name>…]`, and `fail_after_events` is
    /// `MELOET_MIDI_FAIL_AFTER=<events>` (a development aid).
    #[cfg(feature = "dev-hooks")]
    pub fn from_env() -> Self {
        let on = |name: &str| std::env::var_os(name).is_some_and(|v| v == "1");
        Self {
            accept_virtual: on("MELOET_ACCEPT_VIRTUAL"),
            only_virtual: on("MELOET_ONLY_VIRTUAL"),
            virtual_names: std::env::var("MELOET_VKEYS_NAME")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(String::from)
                .collect(),
            fail_after_events: std::env::var("MELOET_MIDI_FAIL_AFTER")
                .ok()
                .and_then(|v| v.trim().parse().ok()),
        }
    }

    /// Only real keyboards: the environment is read only by a build with `dev-hooks`.
    #[cfg(not(feature = "dev-hooks"))]
    pub fn from_env() -> Self {
        Self::default()
    }
}

#[derive(Debug)]
pub enum MidiError {
    /// What the OS's MIDI service said (on Linux the ALSA sequencer).
    Os {
        doing: &'static str,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    Io {
        doing: &'static str,
        source: std::io::Error,
    },
}

impl MidiError {
    pub(crate) fn io(doing: &'static str) -> impl FnOnce(std::io::Error) -> Self {
        move |source| Self::Io { doing, source }
    }
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Os { doing, source } => write!(f, "{doing}: {source}"),
            Self::Io { doing, source } => write!(f, "{doing}: {source}"),
        }
    }
}

impl std::error::Error for MidiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Os { source, .. } => Some(&**source),
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// meloet's one clock in microseconds. The same clock the audio side uses for its timestamps.
pub use meloet_os::clock::monotonic_us;
