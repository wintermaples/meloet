//! The virtual keyboard and synth of [`crate::vkeys`]: sequencer clients.

use std::ffi::CString;

use alsa::Direction;
use alsa::seq::{EvCtrl, EvNote, Event, EventType, PortCap, PortType, Seq};

use super::alsa_error;
use crate::vkeys::KeyboardPort;
use crate::{MidiError, MidiEvent, OutEvent, monotonic_us};

/// A client with one port anyone may write to.
pub(crate) struct Synth {
    seq: Seq,
    client: i32,
    port: i32,
}

impl Synth {
    pub(crate) fn open(client_name: &str) -> Result<Self, MidiError> {
        let name = CString::new(client_name)
            .map_err(|e| MidiError::io("read the client name")(e.into()))?;
        let seq = Seq::open(None, Some(Direction::Capture), true)
            .map_err(alsa_error("open the ALSA sequencer"))?;
        seq.set_client_name(&name)
            .map_err(alsa_error("name the sequencer client"))?;
        let client = seq
            .client_id()
            .map_err(alsa_error("read the sequencer client id"))?;
        let port = seq
            .create_simple_port(
                &name,
                PortCap::WRITE | PortCap::SUBS_WRITE,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )
            .map_err(alsa_error("create the input port"))?;
        Ok(Self { seq, client, port })
    }

    pub(crate) fn address(&self) -> String {
        format!("{}:{}", self.client, self.port)
    }

    pub(crate) fn read(&self, timeout: std::time::Duration) -> Option<(OutEvent, u64)> {
        use alsa::poll::Descriptors;
        let until = std::time::Instant::now() + timeout;
        loop {
            match self.seq.input().event_input() {
                Ok(event) => {
                    let t_us = monotonic_us();
                    match out_event(&event) {
                        Some(out) => return Some((out, t_us)),
                        None => continue,
                    }
                }
                Err(e) if e.errno() == libc::EAGAIN => {}
                Err(_) => return None,
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return None;
            }
            let mut fds = (&self.seq, Some(Direction::Capture)).get().ok()?;
            let _ = alsa::poll::poll(&mut fds, left.as_millis().clamp(1, 1000) as i32);
        }
    }
}

fn out_event(event: &Event<'_>) -> Option<OutEvent> {
    Some(match event.get_type() {
        EventType::Clock => OutEvent::Clock,
        EventType::Start => OutEvent::Start,
        EventType::Continue => OutEvent::Continue,
        EventType::Stop => OutEvent::Stop,
        EventType::Songpos => {
            OutEvent::SongPosition(event.get_data::<EvCtrl>()?.value.clamp(0, 16383) as u16)
        }
        _ => OutEvent::Voice {
            channel: super::rules::channel_of(event),
            event: super::rules::convert(event)?,
        },
    })
}

/// A client with one readable port, and a second one for buttons when asked.
pub(crate) struct Keyboard {
    seq: Seq,
    client: i32,
    port: i32,
    buttons: Option<i32>,
}

impl Keyboard {
    pub(crate) fn open(client_name: &str, with_buttons: bool) -> Result<Self, MidiError> {
        let name = CString::new(client_name)
            .map_err(|e| MidiError::io("read the client name")(e.into()))?;
        let seq = Seq::open(None, Some(Direction::Playback), false)
            .map_err(alsa_error("open the ALSA sequencer"))?;
        seq.set_client_name(&name)
            .map_err(alsa_error("name the sequencer client"))?;
        let client = seq
            .client_id()
            .map_err(alsa_error("read the sequencer client id"))?;
        let port = seq
            .create_simple_port(
                &name,
                PortCap::READ | PortCap::SUBS_READ,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )
            .map_err(alsa_error("create the output port"))?;
        let buttons = if with_buttons {
            let name = CString::new(format!("{client_name} buttons"))
                .map_err(|e| MidiError::io("read the client name")(e.into()))?;
            Some(
                seq.create_simple_port(
                    &name,
                    PortCap::READ | PortCap::SUBS_READ,
                    PortType::MIDI_GENERIC | PortType::APPLICATION,
                )
                .map_err(alsa_error("create the button port"))?,
            )
        } else {
            None
        };
        Ok(Self {
            seq,
            client,
            port,
            buttons,
        })
    }

    pub(crate) fn address(&self) -> String {
        format!("{}:{}", self.client, self.port)
    }

    /// Sends from `from` to whoever is subscribed; the times just before and just after
    /// sending. Errors for the button port when the keyboard was opened without one.
    pub(crate) fn send(
        &self,
        from: KeyboardPort,
        channel: u8,
        event: MidiEvent,
    ) -> Result<(u64, u64), MidiError> {
        let port = match from {
            KeyboardPort::Keys => self.port,
            KeyboardPort::Buttons => self.buttons.ok_or(MidiError::Io {
                doing: "send from the button port",
                source: std::io::Error::other("the virtual keyboard has no button port"),
            })?,
        };
        let note = |note, velocity| EvNote {
            channel,
            note,
            velocity,
            off_velocity: 0,
            duration: 0,
        };
        let mut ev = match event {
            MidiEvent::NoteOn { note: n, velocity } => {
                Event::new(EventType::Noteon, &note(n, velocity))
            }
            MidiEvent::NoteOff { note: n, velocity } => {
                Event::new(EventType::Noteoff, &note(n, velocity))
            }
            MidiEvent::Control { controller, value } => Event::new(
                EventType::Controller,
                &EvCtrl {
                    channel,
                    param: controller.into(),
                    value: value.into(),
                },
            ),
            MidiEvent::PitchBend { value } => Event::new(
                EventType::Pitchbend,
                &EvCtrl {
                    channel,
                    param: 0,
                    value: value.into(),
                },
            ),
        };
        ev.set_source(port);
        ev.set_subs();
        ev.set_direct();
        let t_us = monotonic_us();
        self.seq
            .event_output_direct(&mut ev)
            .map_err(alsa_error("send the event"))?;
        Ok((t_us, monotonic_us()))
    }
}
