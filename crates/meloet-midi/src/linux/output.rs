//! meloet's port "out" on the sequencer, and the ports it sends to.

use std::collections::HashMap;
use std::ffi::CString;

use alsa::seq::{
    Addr, ClientIter, EvCtrl, EvNote, EvQueueControl, Event, EventType, PortCap, PortIter,
    PortType, Seq,
};

use super::alsa_error;
use super::rules::out_port_wanted;
use crate::rules::keyboard_id;
use crate::{MidiError, MidiEvent, MidiOptions, OUT_PORT_NAME, OWN_CLIENT_NAME, OutEvent, OutPort};

/// meloet's sending port, and where the ports it may send to are. Events go straight to a
/// port ([`Event::set_direct`]).
pub(crate) struct Port {
    seq: Seq,
    port: i32,
    ports: HashMap<String, Addr>,
}

impl Port {
    pub(crate) fn open() -> Result<Port, MidiError> {
        // Non-blocking: a device that takes nothing must not hold up the sends to the others.
        let seq = Seq::open(None, None, true).map_err(alsa_error("open the ALSA sequencer"))?;
        let own = CString::new(OWN_CLIENT_NAME).expect("no NUL in the name");
        seq.set_client_name(&own)
            .map_err(alsa_error("name the sequencer client"))?;
        let name = CString::new(OUT_PORT_NAME).expect("no NUL in the name");
        let port = seq
            .create_simple_port(
                &name,
                PortCap::READ | PortCap::SUBS_READ,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )
            .map_err(alsa_error("create the output port"))?;
        Ok(Port {
            seq,
            port,
            ports: HashMap::new(),
        })
    }

    /// The ports there are now, by [`OutPort::id`]. One whose address cannot be read is left
    /// out, as a port that is not there.
    pub(crate) fn set_ports(&mut self, ports: Vec<OutPort>) {
        self.ports = ports
            .into_iter()
            .filter_map(|p| Some((p.id, address(&p.address)?)))
            .collect();
    }

    /// Sends to the port of `id`; nothing when there is none.
    pub(crate) fn send(&self, id: &str, event: OutEvent) {
        let Some(&addr) = self.ports.get(id) else {
            return;
        };
        let mut ev = alsa_event(event);
        ev.set_source(self.port);
        ev.set_dest(addr);
        ev.set_direct();
        // A port that went away a moment ago, or one that takes nothing: the event is lost.
        let _ = self.seq.event_output_direct(&mut ev);
    }
}

/// The address [`OutPort::address`] names: "client:port".
fn address(text: &str) -> Option<Addr> {
    let (client, port) = text.split_once(':')?;
    Some(Addr {
        client: client.parse().ok()?,
        port: port.parse().ok()?,
    })
}

pub(crate) fn list_out_ports(options: MidiOptions) -> Result<Vec<OutPort>, MidiError> {
    let seq = Seq::open(None, None, false).map_err(alsa_error("open the ALSA sequencer"))?;
    Ok(out_ports_of(&seq, &options))
}

pub(crate) fn out_ports_of(seq: &Seq, options: &MidiOptions) -> Vec<OutPort> {
    let mut found: Vec<OutPort> = Vec::new();
    let clients: Vec<i32> = ClientIter::new(seq).map(|c| c.get_client()).collect();
    for client in clients {
        let Ok(info) = seq.get_any_client_info(client) else {
            continue;
        };
        let Ok(name) = info.get_name() else {
            continue;
        };
        let name = name.trim_end().to_string();
        let mut ports: Vec<(i32, String)> = PortIter::new(seq, client)
            .filter(|p| out_port_wanted(client, &name, p.get_capability(), options))
            .filter_map(|p| Some((p.get_port(), p.get_name().ok()?.trim_end().to_string())))
            .collect();
        ports.sort_by_key(|(port, _)| *port);
        for (port, port_name) in ports {
            let id = keyboard_id(&name, &port_name, |id| found.iter().any(|p| p.id == id));
            found.push(OutPort {
                id,
                name: name.clone(),
                port_name,
                address: format!("{client}:{port}"),
            });
        }
    }
    found
}

fn alsa_event(event: OutEvent) -> Event<'static> {
    let queue = |kind| {
        Event::new(
            kind,
            &EvQueueControl {
                queue: 0,
                value: (),
            },
        )
    };
    match event {
        OutEvent::Voice { channel, event } => {
            let channel = channel & 15;
            let note = |note: u8, velocity: u8| EvNote {
                channel,
                note: note & 127,
                velocity: velocity & 127,
                off_velocity: 0,
                duration: 0,
            };
            match event {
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
                        param: u32::from(controller & 127),
                        value: i32::from(value & 127),
                    },
                ),
                MidiEvent::PitchBend { value } => Event::new(
                    EventType::Pitchbend,
                    &EvCtrl {
                        channel,
                        param: 0,
                        value: i32::from(value.clamp(-8192, 8191)),
                    },
                ),
            }
        }
        OutEvent::Clock => queue(EventType::Clock),
        OutEvent::Start => queue(EventType::Start),
        OutEvent::Continue => queue(EventType::Continue),
        OutEvent::Stop => queue(EventType::Stop),
        OutEvent::SongPosition(at) => Event::new(
            EventType::Songpos,
            &EvCtrl {
                channel: 0,
                param: 0,
                value: i32::from(at.min(16383)),
            },
        ),
    }
}

/// The thread wakes when asked, not up to 50 µs later (the kernel's slack for a normal thread).
pub(crate) fn set_timer_slack() {
    // SAFETY: PR_SET_TIMERSLACK takes one unsigned long and touches only this thread.
    unsafe {
        libc::prctl(libc::PR_SET_TIMERSLACK, 1_000 as libc::c_ulong);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_back() {
        let made = |client: i32, port: i32| format!("{client}:{port}");
        assert_eq!(
            address(&made(24, 0)),
            Some(Addr {
                client: 24,
                port: 0
            })
        );
        assert_eq!(
            address(&made(130, 3)),
            Some(Addr {
                client: 130,
                port: 3
            })
        );
        assert_eq!(address(""), None);
        assert_eq!(address("24"), None);
        assert_eq!(address("a:0"), None);
    }
}
