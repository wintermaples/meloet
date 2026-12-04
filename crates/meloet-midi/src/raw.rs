//! MIDI 1.0 messages as the bytes of the wire, for an OS that hands them over as bytes
//! (Windows). Only what the ALSA side passes on comes out: notes, controllers and the bend.
//! Program change, pressure, system exclusive and system messages are read past.

use crate::MidiEvent;
use crate::rules::note;

/// The channel (0..=15) and event of one whole message: a status byte and its data bytes.
/// `None` for a message meloet does not use, and for one that is cut short or has a data byte
/// with its top bit set. Bytes after the message are not looked at.
pub(crate) fn channel_message(bytes: &[u8]) -> Option<(u8, MidiEvent)> {
    let (&status, data) = bytes.split_first()?;
    let channel = status & 0x0f;
    let two = || match data {
        [a, b, ..] if (a | b) & 0x80 == 0 => Some((*a, *b)),
        _ => None,
    };
    let event = match status & 0xf0 {
        0x80 => {
            let (n, v) = two()?;
            note(false, n, v)
        }
        0x90 => {
            let (n, v) = two()?;
            note(true, n, v)
        }
        0xb0 => {
            let (controller, value) = two()?;
            MidiEvent::Control { controller, value }
        }
        0xe0 => {
            let (lsb, msb) = two()?;
            MidiEvent::PitchBend {
                value: ((i16::from(msb) << 7) | i16::from(lsb)) - 8192,
            }
        }
        _ => return None,
    };
    Some((channel, event))
}

/// Whether a message whose status byte is `status` can be one [`channel_message`] reads: a
/// note, a controller or the bend, on any channel.
pub(crate) fn carries(status: u8) -> bool {
    matches!(status & 0xf0, 0x80 | 0x90 | 0xb0 | 0xe0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_and_velocity_zero() {
        assert_eq!(
            channel_message(&[0x93, 60, 90]),
            Some((
                3,
                MidiEvent::NoteOn {
                    note: 60,
                    velocity: 90
                }
            ))
        );
        assert_eq!(
            channel_message(&[0x90, 60, 0]),
            Some((
                0,
                MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                }
            ))
        );
        assert_eq!(
            channel_message(&[0x8f, 61, 40]),
            Some((
                15,
                MidiEvent::NoteOff {
                    note: 61,
                    velocity: 40
                }
            ))
        );
    }

    #[test]
    fn controllers_and_the_bend() {
        assert_eq!(
            channel_message(&[0xb9, 64, 127]),
            Some((
                9,
                MidiEvent::Control {
                    controller: 64,
                    value: 127
                }
            ))
        );
        assert_eq!(
            channel_message(&[0xe0, 0, 0]),
            Some((0, MidiEvent::PitchBend { value: -8192 }))
        );
        assert_eq!(
            channel_message(&[0xe0, 0x7f, 0x7f]),
            Some((0, MidiEvent::PitchBend { value: 8191 }))
        );
        assert_eq!(
            channel_message(&[0xe1, 0x00, 0x40]),
            Some((1, MidiEvent::PitchBend { value: 0 }))
        );
        // The low seven bits come first.
        assert_eq!(
            channel_message(&[0xe0, 0x01, 0x40]),
            Some((0, MidiEvent::PitchBend { value: 1 }))
        );
    }

    #[test]
    fn what_meloet_does_not_use_is_read_past() {
        for message in [
            &[0xc0, 5][..],
            &[0xd0, 64],
            &[0xa0, 60, 10],
            &[0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7],
            &[0xf8],
            &[0xfa],
            &[0xfe],
            &[0xf2, 0x10, 0x00],
        ] {
            assert_eq!(channel_message(message), None, "{message:02x?}");
            assert!(!carries(message[0]), "{message:02x?}");
        }
        for status in [0x80, 0x9f, 0xb3, 0xe7] {
            assert!(carries(status));
        }
    }

    #[test]
    fn a_message_cut_short_or_broken_is_read_past() {
        assert_eq!(channel_message(&[]), None);
        assert_eq!(channel_message(&[0x90]), None);
        assert_eq!(channel_message(&[0x90, 60]), None);
        assert_eq!(channel_message(&[0xb0, 7]), None);
        assert_eq!(channel_message(&[0xe0, 0]), None);
        // A data byte with its top bit set is the start of another message.
        assert_eq!(channel_message(&[0x90, 0x80, 90]), None);
        assert_eq!(channel_message(&[0x90, 60, 0xf8]), None);
        assert_eq!(channel_message(&[0xb0, 0xff, 1]), None);
        // Running status (data bytes with no status byte of their own) is not a message.
        assert_eq!(channel_message(&[60, 90]), None);
        // Bytes past the message are not read.
        assert_eq!(
            channel_message(&[0x90, 60, 90, 0x80, 60, 0]),
            Some((
                0,
                MidiEvent::NoteOn {
                    note: 60,
                    velocity: 90
                }
            ))
        );
    }
}
