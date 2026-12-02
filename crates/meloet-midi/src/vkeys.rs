//! A virtual keyboard: a sequencer client with one readable port, and a second one for buttons
//! when asked. For tests and measurements, used by the `meloet-vkeys` tool. Not part of the
//! product's own behavior.

use std::time::Duration;

use crate::imp::vkeys::{Keyboard, Synth};
use crate::{MidiError, MidiEvent, OutEvent};

/// A virtual synth: a sequencer client with one port anyone may write to, which keeps what it
/// is sent and when. For tests and measurements; meloet sends to it when it
/// takes virtual clients ([`crate::MidiOptions::accept_virtual`]).
pub struct VirtualSynth {
    synth: Synth,
}

impl VirtualSynth {
    /// Appears as `client_name` with one port of the same name. Dropping it makes it disappear.
    pub fn open(client_name: &str) -> Result<Self, MidiError> {
        Synth::open(client_name).map(|synth| Self { synth })
    }

    /// Where the OS has it, as [`crate::Keyboard::address`] (on Linux the ALSA address, e.g.
    /// "129:0").
    pub fn address(&self) -> String {
        self.synth.address()
    }

    /// The next event sent to the synth, with the time it was read (CLOCK_MONOTONIC µs), or
    /// `None` when none came within `timeout`. Other kinds of events are passed over.
    pub fn read(&self, timeout: Duration) -> Option<(OutEvent, u64)> {
        self.synth.read(timeout)
    }
}

/// The port of a [`VirtualKeyboard`] that sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyboardPort {
    Keys,
    Buttons,
}

pub struct VirtualKeyboard {
    keyboard: Keyboard,
}

impl VirtualKeyboard {
    /// Appears as `client_name` with one port of the same name. Dropping it makes it disappear.
    pub fn open(client_name: &str) -> Result<Self, MidiError> {
        Self::open_as(client_name, false)
    }

    /// [`VirtualKeyboard::open`] with a second readable port, "`client_name` buttons", which
    /// meloet hears as a button port (Mackie Control notes, [`VirtualKeyboard::press_button`]).
    pub fn open_with_buttons(client_name: &str) -> Result<Self, MidiError> {
        Self::open_as(client_name, true)
    }

    fn open_as(client_name: &str, with_buttons: bool) -> Result<Self, MidiError> {
        Keyboard::open(client_name, with_buttons).map(|keyboard| Self { keyboard })
    }

    /// Where the OS has it, as [`crate::Keyboard::address`] (on Linux the ALSA address, e.g.
    /// "129:0").
    pub fn address(&self) -> String {
        self.keyboard.address()
    }

    /// Sends to whoever is subscribed (nobody is fine) and returns the time just before sending.
    /// A `NoteOn` with velocity 0 goes out as it is, like a real keyboard would send it.
    pub fn send(&self, event: MidiEvent) -> Result<u64, MidiError> {
        self.send_timed(event).map(|(before, _)| before)
    }

    /// [`VirtualKeyboard::send`], returning the times just before and just after sending. The
    /// event is in the receiver's queue when the call returns, so a key the receiver stamps
    /// later than the second time was late on the receiver's side.
    pub fn send_timed(&self, event: MidiEvent) -> Result<(u64, u64), MidiError> {
        self.keyboard.send(KeyboardPort::Keys, 0, event)
    }

    /// [`VirtualKeyboard::send`] on the MIDI channel `channel` (0..=15) in place of the first.
    pub fn send_on(&self, channel: u8, event: MidiEvent) -> Result<u64, MidiError> {
        self.keyboard
            .send(KeyboardPort::Keys, channel & 0x0f, event)
            .map(|(before, _)| before)
    }

    /// Sends `event` from the button port. Errors when the keyboard was opened without one.
    pub fn send_button_port(&self, event: MidiEvent) -> Result<u64, MidiError> {
        self.keyboard
            .send(KeyboardPort::Buttons, 0, event)
            .map(|(before, _)| before)
    }

    /// Presses and lets go of the Mackie Control button of `note` (94 is play) on the button
    /// port, as a real keyboard does: note-on with velocity 127, then note-off.
    pub fn press_button(&self, note: u8) -> Result<u64, MidiError> {
        let t_us = self.send_button_port(MidiEvent::NoteOn {
            note,
            velocity: 127,
        })?;
        self.send_button_port(MidiEvent::NoteOff { note, velocity: 0 })?;
        Ok(t_us)
    }
}
