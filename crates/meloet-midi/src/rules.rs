//! The parts that need no device: which port counts as a keyboard, how ALSA events map to
//! [`MidiEvent`], how ids are made.

use alsa::seq::{EvCtrl, EvNote, Event, EventType, PortCap, PortType};

use crate::{Button, MidiEvent, MidiOptions, OWN_CLIENT_NAME, VKEYS_CLIENT_NAME};

pub(crate) struct PortFacts {
    pub port: i32,
    pub cap: PortCap,
    pub kind: PortType,
}

/// The ports of a keyboard client: the lowest readable port carries the keys; the other
/// readable ports carry buttons (Keystation 49 MK3 "Transport": Mackie Control notes).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeyboardPorts {
    pub keys: i32,
    /// In port order.
    pub buttons: Vec<i32>,
}

/// The ports of a client to listen to, if the client is a keyboard.
pub(crate) fn keyboard_ports(
    client_name: &str,
    ports: &[PortFacts],
    options: &MidiOptions,
) -> Option<KeyboardPorts> {
    let is_virtual = (options.accept_virtual || options.only_virtual)
        && client_name.starts_with(VKEYS_CLIENT_NAME)
        && (options.virtual_names.is_empty()
            || options.virtual_names.iter().any(|n| n == client_name));
    let mut readable: Vec<i32> = ports
        .iter()
        .filter(|p| p.cap.contains(PortCap::READ | PortCap::SUBS_READ))
        .filter(|p| is_virtual || (!options.only_virtual && p.kind.contains(PortType::HARDWARE)))
        .map(|p| p.port)
        .collect();
    readable.sort_unstable();
    readable.dedup();
    let (&keys, buttons) = readable.split_first()?;
    Some(KeyboardPorts {
        keys,
        buttons: buttons.to_vec(),
    })
}

/// The client numbers the kernel gives the system and the "Midi Through" loop (`snd-seq-dummy`).
const SYSTEM_CLIENT: i32 = 0;
const THROUGH_CLIENT: i32 = 14;

/// Whether meloet may send to a port (round 14 X2): anyone may write to it, and its client is
/// not the system, not the kernel's "Midi Through" loop and not one of meloet's own. A virtual
/// test client counts by the same options as a virtual keyboard.
pub(crate) fn out_port_wanted(
    client: i32,
    client_name: &str,
    cap: PortCap,
    options: &MidiOptions,
) -> bool {
    if matches!(client, SYSTEM_CLIENT | THROUGH_CLIENT) || client_name == OWN_CLIENT_NAME {
        return false;
    }
    if !cap.contains(PortCap::WRITE | PortCap::SUBS_WRITE) {
        return false;
    }
    if client_name.starts_with(VKEYS_CLIENT_NAME) {
        (options.accept_virtual || options.only_virtual)
            && (options.virtual_names.is_empty()
                || options.virtual_names.iter().any(|n| n == client_name))
    } else {
        !options.only_virtual
    }
}

/// What a message from a button port means: only presses of known MCU buttons count.
pub(crate) fn button_of(event: MidiEvent) -> Option<Button> {
    match event {
        MidiEvent::NoteOn { note, .. } => Button::from_mcu_note(note),
        _ => None,
    }
}

pub(crate) fn keyboard_id<'a>(
    client_name: &str,
    port_name: &str,
    mut taken: impl FnMut(&str) -> bool + 'a,
) -> String {
    let base = format!("{client_name}:{port_name}");
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}#{n}"))
        .find(|id| !taken(id))
        .expect("an endless range")
}

pub(crate) fn convert(event: &Event<'_>) -> Option<MidiEvent> {
    match event.get_type() {
        EventType::Noteon => {
            let n: EvNote = event.get_data()?;
            Some(note(true, n.note, n.velocity))
        }
        EventType::Noteoff => {
            let n: EvNote = event.get_data()?;
            Some(note(false, n.note, n.velocity))
        }
        EventType::Controller => {
            let c: EvCtrl = event.get_data()?;
            let controller = u8::try_from(c.param).ok().filter(|p| *p <= 127)?;
            Some(MidiEvent::Control {
                controller,
                value: c.value.clamp(0, 127) as u8,
            })
        }
        EventType::Pitchbend => {
            let c: EvCtrl = event.get_data()?;
            Some(MidiEvent::PitchBend {
                value: c.value.clamp(-8192, 8191) as i16,
            })
        }
        _ => None,
    }
}

/// The MIDI channel of a note, controller or bend event, 0..=15; 0 for other events.
pub(crate) fn channel_of(event: &Event<'_>) -> u8 {
    let channel = match event.get_type() {
        EventType::Noteon | EventType::Noteoff => event.get_data::<EvNote>().map(|n| n.channel),
        EventType::Controller | EventType::Pitchbend => {
            event.get_data::<EvCtrl>().map(|c| c.channel)
        }
        _ => None,
    };
    channel.map_or(0, |c| c & 0x0f)
}

fn note(on: bool, note: u8, velocity: u8) -> MidiEvent {
    let (note, velocity) = (note.min(127), velocity.min(127));
    // A note-on with velocity 0 is how many keyboards say "released".
    if on && velocity > 0 {
        MidiEvent::NoteOn { note, velocity }
    } else {
        MidiEvent::NoteOff { note, velocity }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: PortCap = PortCap::READ.union(PortCap::SUBS_READ);
    const WRITE: PortCap = PortCap::WRITE.union(PortCap::SUBS_WRITE);
    const HW: PortType = PortType::MIDI_GENERIC
        .union(PortType::HARDWARE)
        .union(PortType::PORT);
    const APP: PortType = PortType::MIDI_GENERIC.union(PortType::APPLICATION);
    const NO: MidiOptions = MidiOptions {
        accept_virtual: false,
        only_virtual: false,
        virtual_names: Vec::new(),
        fail_after_events: None,
    };
    const YES: MidiOptions = MidiOptions {
        accept_virtual: true,
        only_virtual: false,
        virtual_names: Vec::new(),
        fail_after_events: None,
    };
    const ONLY: MidiOptions = MidiOptions {
        accept_virtual: false,
        only_virtual: true,
        virtual_names: Vec::new(),
        fail_after_events: None,
    };

    fn port(port: i32, cap: PortCap, kind: PortType) -> PortFacts {
        PortFacts { port, cap, kind }
    }

    fn keyboard_port(client_name: &str, ports: &[PortFacts], options: &MidiOptions) -> Option<i32> {
        keyboard_ports(client_name, ports, options).map(|k| k.keys)
    }

    #[test]
    fn only_virtual_leaves_real_keyboards_out() {
        assert_eq!(
            keyboard_port("Keystation 49 MK3", &[port(0, READ, HW)], &ONLY),
            None
        );
        assert_eq!(
            keyboard_port("meloet-vkeys", &[port(0, READ, APP)], &ONLY),
            Some(0)
        );
        assert_eq!(
            keyboard_port("Other app", &[port(0, READ, APP)], &ONLY),
            None
        );
    }

    #[test]
    fn lowest_readable_port_has_the_keys_and_the_others_the_buttons() {
        let ports = [port(1, READ, HW), port(0, READ | WRITE, HW)];
        assert_eq!(
            keyboard_ports("Keystation 49 MK3", &ports, &NO),
            Some(KeyboardPorts {
                keys: 0,
                buttons: vec![1]
            })
        );
        let ports = [port(3, READ, HW), port(0, WRITE, HW), port(1, READ, HW)];
        assert_eq!(
            keyboard_ports("Synth", &ports, &NO),
            Some(KeyboardPorts {
                keys: 1,
                buttons: vec![3]
            })
        );
        assert_eq!(
            keyboard_ports("Synth", &[port(0, READ, HW)], &NO),
            Some(KeyboardPorts {
                keys: 0,
                buttons: vec![]
            })
        );
    }

    #[test]
    fn a_virtual_keyboard_may_have_a_button_port() {
        let ports = [port(0, READ, APP), port(1, READ, APP)];
        assert_eq!(
            keyboard_ports("meloet-vkeys", &ports, &YES),
            Some(KeyboardPorts {
                keys: 0,
                buttons: vec![1]
            })
        );
        assert_eq!(keyboard_ports("meloet-vkeys", &ports, &NO), None);
    }

    #[test]
    fn mcu_notes_name_the_buttons() {
        let press = |note| {
            button_of(MidiEvent::NoteOn {
                note,
                velocity: 127,
            })
        };
        assert_eq!(press(94), Some(Button::Play));
        assert_eq!(press(93), Some(Button::Stop));
        assert_eq!(press(95), Some(Button::Record));
        assert_eq!(press(91), Some(Button::Rewind));
        assert_eq!(press(92), Some(Button::FastForward));
        assert_eq!(press(86), Some(Button::Cycle));
        assert_eq!(press(96), Some(Button::Up));
        assert_eq!(press(97), Some(Button::Down));
        assert_eq!(press(98), Some(Button::Left));
        assert_eq!(press(99), Some(Button::Right));
        assert_eq!(press(100), Some(Button::Middle));
        assert_eq!(press(60), None);
        assert_eq!(press(101), None);
        assert_eq!(
            button_of(MidiEvent::NoteOff {
                note: 94,
                velocity: 0
            }),
            None
        );
        assert_eq!(
            button_of(MidiEvent::Control {
                controller: 94,
                value: 127
            }),
            None
        );
    }

    #[test]
    fn ports_meloet_sends_to() {
        let wanted = |client, name, cap| out_port_wanted(client, name, cap, &NO);
        assert!(wanted(24, "Reface DX", READ | WRITE));
        assert!(wanted(130, "FLUID Synth (1234)", WRITE));
        assert!(!wanted(24, "Reface DX", READ));
        assert!(!wanted(24, "Odd", PortCap::WRITE));
        assert!(!wanted(0, "System", WRITE));
        assert!(!wanted(14, "Midi Through", READ | WRITE));
        assert!(!wanted(129, "meloet", WRITE));
        assert!(!wanted(140, "meloet-vkeys-synth", WRITE));
        assert!(out_port_wanted(140, "meloet-vkeys-synth", WRITE, &YES));
        let only = MidiOptions {
            virtual_names: vec!["meloet-vkeys-mine".into()],
            ..YES
        };
        assert!(out_port_wanted(140, "meloet-vkeys-mine", WRITE, &only));
        assert!(!out_port_wanted(141, "meloet-vkeys-other", WRITE, &only));
        assert!(out_port_wanted(24, "Reface DX", WRITE, &only));
        assert!(!out_port_wanted(24, "Reface DX", WRITE, &ONLY));
    }

    #[test]
    fn write_only_ports_are_skipped() {
        let ports = [port(0, WRITE, HW), port(1, READ, HW), port(2, READ, HW)];
        assert_eq!(keyboard_port("Synth", &ports, &NO), Some(1));
        assert_eq!(keyboard_port("Synth", &[port(0, WRITE, HW)], &NO), None);
    }

    #[test]
    fn readable_without_subscription_right_is_not_a_keyboard() {
        assert_eq!(
            keyboard_port("Odd", &[port(0, PortCap::READ, HW)], &NO),
            None
        );
    }

    #[test]
    fn software_clients_are_not_keyboards() {
        assert_eq!(
            keyboard_port("PipeWire-System", &[port(0, READ, APP)], &NO),
            None
        );
        assert_eq!(
            keyboard_port(
                "Midi Through",
                &[port(
                    0,
                    READ | WRITE,
                    PortType::MIDI_GENERIC | PortType::SOFTWARE | PortType::PORT
                )],
                &YES
            ),
            None
        );
        assert_eq!(keyboard_port("No ports", &[], &YES), None);
    }

    #[test]
    fn virtual_keyboard_counts_only_when_asked() {
        let ports = [port(0, READ, APP)];
        assert_eq!(keyboard_port("meloet-vkeys", &ports, &NO), None);
        assert_eq!(keyboard_port("meloet-vkeys", &ports, &YES), Some(0));
        assert_eq!(keyboard_port("meloet-vkeys-test-1", &ports, &YES), Some(0));
        assert_eq!(keyboard_port("other-vkeys", &ports, &YES), None);
    }

    #[test]
    fn named_virtual_keyboards_leave_other_virtual_ones_out() {
        let ports = [port(0, READ, APP)];
        let mine = MidiOptions {
            virtual_names: vec!["meloet-vkeys-mine".into()],
            ..YES
        };
        assert_eq!(keyboard_port("meloet-vkeys-mine", &ports, &mine), Some(0));
        assert_eq!(keyboard_port("meloet-vkeys", &ports, &mine), None);
        assert_eq!(keyboard_port("meloet-vkeys-mine-2", &ports, &mine), None);
        assert_eq!(
            keyboard_port("Keystation 49 MK3", &[port(0, READ, HW)], &mine),
            Some(0)
        );
        let not_asked = MidiOptions {
            accept_virtual: false,
            ..mine
        };
        assert_eq!(keyboard_port("meloet-vkeys-mine", &ports, &not_asked), None);
    }

    #[test]
    fn id_comes_from_names_and_stays_unique() {
        assert_eq!(
            keyboard_id("Keystation 49 MK3", "MIDI 1", |_| false),
            "Keystation 49 MK3:MIDI 1"
        );
        let taken = ["K:P".to_string(), "K:P#2".to_string()];
        assert_eq!(
            keyboard_id("K", "P", |id| taken.iter().any(|t| t == id)),
            "K:P#3"
        );
    }

    fn note_event(kind: EventType, note: u8, velocity: u8) -> Event<'static> {
        Event::new(
            kind,
            &EvNote {
                channel: 3,
                note,
                velocity,
                off_velocity: 0,
                duration: 0,
            },
        )
    }

    fn ctrl_event(kind: EventType, param: u32, value: i32) -> Event<'static> {
        Event::new(
            kind,
            &EvCtrl {
                channel: 0,
                param,
                value,
            },
        )
    }

    #[test]
    fn notes_convert_and_velocity_zero_is_note_off() {
        assert_eq!(
            convert(&note_event(EventType::Noteon, 60, 90)),
            Some(MidiEvent::NoteOn {
                note: 60,
                velocity: 90
            })
        );
        assert_eq!(
            convert(&note_event(EventType::Noteon, 60, 0)),
            Some(MidiEvent::NoteOff {
                note: 60,
                velocity: 0
            })
        );
        assert_eq!(
            convert(&note_event(EventType::Noteoff, 61, 40)),
            Some(MidiEvent::NoteOff {
                note: 61,
                velocity: 40
            })
        );
    }

    #[test]
    fn controllers_and_bend_convert_and_stay_in_range() {
        assert_eq!(
            convert(&ctrl_event(EventType::Controller, 64, 127)),
            Some(MidiEvent::Control {
                controller: 64,
                value: 127
            })
        );
        assert_eq!(
            convert(&ctrl_event(EventType::Controller, 1, 300)),
            Some(MidiEvent::Control {
                controller: 1,
                value: 127
            })
        );
        assert_eq!(convert(&ctrl_event(EventType::Controller, 200, 1)), None);
        assert_eq!(
            convert(&ctrl_event(EventType::Pitchbend, 0, -8192)),
            Some(MidiEvent::PitchBend { value: -8192 })
        );
        assert_eq!(
            convert(&ctrl_event(EventType::Pitchbend, 0, 8191)),
            Some(MidiEvent::PitchBend { value: 8191 })
        );
        assert_eq!(
            convert(&ctrl_event(EventType::Pitchbend, 0, 9000)),
            Some(MidiEvent::PitchBend { value: 8191 })
        );
    }

    #[test]
    fn the_channel_is_read_from_notes_and_controllers() {
        assert_eq!(channel_of(&note_event(EventType::Noteon, 60, 90)), 3);
        let ctrl = Event::new(
            EventType::Controller,
            &EvCtrl {
                channel: 9,
                param: 21,
                value: 64,
            },
        );
        assert_eq!(channel_of(&ctrl), 9);
        assert_eq!(channel_of(&ctrl_event(EventType::Pitchbend, 0, 0)), 0);
        assert_eq!(channel_of(&ctrl_event(EventType::Pgmchange, 0, 5)), 0);
    }

    #[test]
    fn other_events_are_ignored() {
        assert_eq!(convert(&ctrl_event(EventType::Pgmchange, 0, 5)), None);
        assert_eq!(convert(&note_event(EventType::Keypress, 60, 10)), None);
    }
}
