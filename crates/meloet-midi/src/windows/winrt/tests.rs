//! Reading the messages Windows hands over, with messages Windows itself makes.

use std::sync::mpsc::{self, Receiver};

use windows::Devices::Midi::{
    MidiChannelPressureMessage, MidiControlChangeMessage, MidiNoteOffMessage, MidiNoteOnMessage,
    MidiPitchBendChangeMessage, MidiProgramChangeMessage, MidiSystemExclusiveMessage,
    MidiTimingClockMessage,
};
use windows::Storage::Streams::DataWriter;

use super::*;
use crate::windows::com::Apartment;

fn inbox() -> (Inbox, Receiver<Msg>) {
    let (tx, rx) = mpsc::channel();
    let inbox = Inbox {
        tx,
        gate: Gate::default(),
    };
    (inbox, rx)
}

/// What the MIDI thread is handed for `message`.
fn read_one(message: impl Interface) -> Option<(u8, MidiEvent)> {
    let (inbox, rx) = inbox();
    let message: IMidiMessage = message.cast().expect("a MIDI message");
    read(&inbox, 7, 1_234, &message).expect("read");
    let key = match rx.try_recv() {
        Ok(Msg::Key(key)) => key,
        Ok(_) => panic!("not a key"),
        Err(_) => return None,
    };
    assert_eq!((key.serial, key.t_us, key.generation), (7, 1_234, 0));
    assert!(rx.try_recv().is_err(), "one message");
    Some((key.channel, key.event))
}

#[test]
fn notes_controllers_and_the_bend_are_read_as_the_wire_has_them() {
    let _apartment = Apartment::enter().expect("COM");
    let on = |c, n, v| MidiNoteOnMessage::CreateMidiNoteOnMessage(c, n, v).unwrap();
    assert_eq!(
        read_one(on(3, 60, 90)),
        Some((
            3,
            MidiEvent::NoteOn {
                note: 60,
                velocity: 90
            }
        ))
    );
    assert_eq!(
        read_one(on(0, 60, 0)),
        Some((
            0,
            MidiEvent::NoteOff {
                note: 60,
                velocity: 0
            }
        )),
        "velocity 0 is a release"
    );
    assert_eq!(
        read_one(MidiNoteOffMessage::CreateMidiNoteOffMessage(15, 127, 64).unwrap()),
        Some((
            15,
            MidiEvent::NoteOff {
                note: 127,
                velocity: 64
            }
        ))
    );
    assert_eq!(
        read_one(MidiControlChangeMessage::CreateMidiControlChangeMessage(1, 64, 127).unwrap()),
        Some((
            1,
            MidiEvent::Control {
                controller: 64,
                value: 127
            }
        ))
    );
    let bend =
        |b| read_one(MidiPitchBendChangeMessage::CreateMidiPitchBendChangeMessage(2, b).unwrap());
    assert_eq!(bend(0), Some((2, MidiEvent::PitchBend { value: -8192 })));
    assert_eq!(bend(8192), Some((2, MidiEvent::PitchBend { value: 0 })));
    assert_eq!(bend(16383), Some((2, MidiEvent::PitchBend { value: 8191 })));
}

#[test]
fn what_meloet_does_not_use_is_passed_by() {
    let _apartment = Apartment::enter().expect("COM");
    assert_eq!(
        read_one(MidiProgramChangeMessage::CreateMidiProgramChangeMessage(0, 5).unwrap()),
        None
    );
    assert_eq!(
        read_one(MidiChannelPressureMessage::CreateMidiChannelPressureMessage(0, 5).unwrap()),
        None
    );
    assert_eq!(read_one(MidiTimingClockMessage::new().unwrap()), None);
    let writer = DataWriter::new().unwrap();
    writer
        .WriteBytes(&[0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7])
        .unwrap();
    let sysex = MidiSystemExclusiveMessage::CreateMidiSystemExclusiveMessage(
        &writer.DetachBuffer().unwrap(),
    )
    .unwrap();
    assert_eq!(read_one(sysex), None);
}

#[test]
fn keys_past_the_bound_are_dropped_with_one_mark() {
    let _apartment = Apartment::enter().expect("COM");
    let (inbox, rx) = inbox();
    let on: IMidiMessage = MidiNoteOnMessage::CreateMidiNoteOnMessage(0, 60, 90)
        .unwrap()
        .cast()
        .unwrap();
    for _ in 0..crate::gate::WAITING_MOST + 10 {
        read(&inbox, 1, 0, &on).unwrap();
    }
    let all: Vec<Msg> = rx.try_iter().collect();
    let keys = all.iter().filter(|m| matches!(m, Msg::Key(_))).count();
    let marks = all.iter().filter(|m| matches!(m, Msg::Mark)).count();
    assert_eq!((keys, marks), (crate::gate::WAITING_MOST as usize, 1));
    assert!(matches!(all.last(), Some(Msg::Mark)));
}
