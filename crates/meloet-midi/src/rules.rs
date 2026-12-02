//! The rules that hold for every OS: how ids are made, what a button press means.

use crate::{Button, MidiEvent};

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
