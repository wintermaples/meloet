//! The rules that hold for every OS: how ids are made, what a button press means, what a note
//! with velocity 0 is, which virtual clients count.

use crate::{Button, MidiEvent, MidiOptions, VKEYS_CLIENT_NAME};

/// What a message from a button port means: only presses of known MCU buttons count.
pub(crate) fn button_of(event: MidiEvent) -> Option<Button> {
    match event {
        MidiEvent::NoteOn { note, .. } => Button::from_mcu_note(note),
        _ => None,
    }
}

pub(crate) fn note(on: bool, note: u8, velocity: u8) -> MidiEvent {
    let (note, velocity) = (note.min(127), velocity.min(127));
    // A note-on with velocity 0 is how many keyboards say "released".
    if on && velocity > 0 {
        MidiEvent::NoteOn { note, velocity }
    } else {
        MidiEvent::NoteOff { note, velocity }
    }
}

/// Whether `name` is a virtual test client ([`VKEYS_CLIENT_NAME`]) that `options` take.
pub(crate) fn virtual_wanted(name: &str, options: &MidiOptions) -> bool {
    (options.accept_virtual || options.only_virtual)
        && name.starts_with(VKEYS_CLIENT_NAME)
        && (options.virtual_names.is_empty() || options.virtual_names.iter().any(|n| n == name))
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn velocity_zero_is_a_release() {
        assert_eq!(
            note(true, 60, 90),
            MidiEvent::NoteOn {
                note: 60,
                velocity: 90
            }
        );
        assert_eq!(
            note(true, 60, 0),
            MidiEvent::NoteOff {
                note: 60,
                velocity: 0
            }
        );
        assert_eq!(
            note(false, 200, 200),
            MidiEvent::NoteOff {
                note: 127,
                velocity: 127
            }
        );
    }

    #[test]
    fn virtual_clients_count_only_when_asked_and_named() {
        let yes = MidiOptions {
            accept_virtual: true,
            ..MidiOptions::default()
        };
        assert!(!virtual_wanted("meloet-vkeys", &MidiOptions::default()));
        assert!(virtual_wanted("meloet-vkeys", &yes));
        assert!(virtual_wanted("meloet-vkeys-a", &yes));
        assert!(!virtual_wanted("other", &yes));
        let only = MidiOptions {
            only_virtual: true,
            virtual_names: vec!["meloet-vkeys-a".into()],
            ..MidiOptions::default()
        };
        assert!(virtual_wanted("meloet-vkeys-a", &only));
        assert!(!virtual_wanted("meloet-vkeys-b", &only));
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
}
