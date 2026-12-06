//! Reading the messages Windows hands over, with messages Windows itself makes.

use std::sync::mpsc::{self, Receiver};

use meloet_os::com::Apartment;
use windows::Devices::Midi::{
    MidiChannelPressureMessage, MidiControlChangeMessage, MidiNoteOffMessage, MidiNoteOnMessage,
    MidiPitchBendChangeMessage, MidiProgramChangeMessage, MidiSystemExclusiveMessage,
    MidiTimingClockMessage,
};
use windows::Storage::Streams::DataWriter;

use super::*;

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
    let _apartment = Apartment::enter_kept().expect("COM");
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
    let _apartment = Apartment::enter_kept().expect("COM");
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
    let _apartment = Apartment::enter_kept().expect("COM");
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

/// One message as a port's handler got it.
struct Got {
    port: usize,
    /// meloet's clock, read first in the handler.
    handler_us: u64,
    /// The port's own time of the message, in 100 ns.
    port_time: i64,
    kind: u8,
    bytes: u32,
}

/// How the port's own time of a message stands against meloet's clock, with real messages:
/// press keys (or move a wheel) on a keyboard while this runs. It prints, for every message,
/// meloet's clock in the handler and the port's time, and at the end how far apart the two
/// run: when the port's time is on the performance counter, "handler − port's time" keeps its
/// smallest value over the whole run, and what a message has above it is how late its handler
/// was. `MELOET_MIDI_SECONDS` is how long it listens (10).
///
/// With `MELOET_MIDI_IDENTITY=1` it also sends the universal identity request (`F0 7E 7F 06
/// 01 F7`, which changes nothing and makes no sound) to every MIDI output named as an input
/// is, ten times: a device that answers gives messages without a person, each between its
/// request and its handler.
#[test]
#[ignore = "needs a keyboard, and a person pressing keys or a device that answers"]
fn the_ports_time_of_a_message_against_meloets_clock() {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::Devices::Midi::MidiOutPort;

    let _apartment = Apartment::enter_kept().expect("COM");
    let seconds = std::env::var("MELOET_MIDI_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10u64);
    let ports = ports_now(Duration::from_secs(10))
        .expect("the ports")
        .expect("the list came");
    if ports.is_empty() {
        println!("left out: no MIDI input port");
        return;
    }
    let got: Arc<Mutex<Vec<Got>>> = Arc::default();
    let mut open = Vec::new();
    for (index, facts) in ports.iter().enumerate() {
        let port = MidiInPort::FromIdAsync(&HSTRING::from(&facts.id))
            .and_then(|opening| opening.join())
            .expect("the port opens");
        let opened_us = monotonic_us();
        let to = got.clone();
        let handler =
            TypedEventHandler::<MidiInPort, MidiMessageReceivedEventArgs>::new(move |_, args| {
                let handler_us = monotonic_us();
                guarded(|| {
                    let message = args.ok()?.Message()?;
                    to.lock().expect("the list").push(Got {
                        port: index,
                        handler_us,
                        port_time: message.Timestamp()?.Duration,
                        kind: message.Type()?.0 as u8,
                        bytes: message.RawData()?.Length()?,
                    });
                    Ok(())
                });
                Ok(())
            });
        let token = port.MessageReceived(&handler).expect("listening");
        println!("port {index}: {:?}, open at {opened_us} us", facts.name);
        open.push((port, token, opened_us));
    }

    let mut asked: Vec<u64> = Vec::new();
    if std::env::var("MELOET_MIDI_IDENTITY").is_ok_and(|v| v == "1") {
        let outs = DeviceInformation::FindAllAsyncAqsFilter(
            &MidiOutPort::GetDeviceSelector().expect("the selector"),
        )
        .and_then(|finding| finding.join())
        .expect("the MIDI outputs");
        let mut out_ports = Vec::new();
        for info in &outs {
            let name = info.Name().map(|n| n.to_string_lossy()).unwrap_or_default();
            if !ports.iter().any(|p| p.name == name) {
                continue;
            }
            let id = info.Id().expect("an id");
            match MidiOutPort::FromIdAsync(&id).and_then(|opening| opening.join()) {
                Ok(port) => {
                    println!("asks {name:?} who it is");
                    out_ports.push(port);
                }
                Err(e) => println!("{name:?} does not open for sending: {e}"),
            }
        }
        for _ in 0..10 {
            for port in &out_ports {
                let writer = DataWriter::new().unwrap();
                writer
                    .WriteBytes(&[0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7])
                    .unwrap();
                let request = MidiSystemExclusiveMessage::CreateMidiSystemExclusiveMessage(
                    &writer.DetachBuffer().unwrap(),
                )
                .unwrap();
                asked.push(monotonic_us());
                if let Err(e) = port.SendMessage(&request) {
                    println!("the request was not sent: {e}");
                }
            }
            std::thread::sleep(Duration::from_millis(137));
        }
        for port in out_ports {
            let _ = port.Close();
        }
    }
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(50));
    }
    for (port, token, _) in &open {
        let _ = port.RemoveMessageReceived(*token);
        let _ = port.Close();
    }

    let got = got.lock().expect("the list");
    println!("{} messages, {} requests sent", got.len(), asked.len());
    for (index, (_, _, opened_us)) in open.iter().enumerate() {
        let of_port: Vec<&Got> = got.iter().filter(|g| g.port == index).collect();
        let apart = |g: &Got| g.handler_us as i64 - g.port_time / 10;
        let Some(least) = of_port.iter().map(|g| apart(g)).min() else {
            continue;
        };
        println!(
            "port {index}: {} messages; handler − port's time is at least {least} us, which is \
             {} us after the port was open",
            of_port.len(),
            least - *opened_us as i64
        );
        // The smallest of the first and of the second half: apart when the two clocks drift.
        let (first, second) = of_port.split_at(of_port.len() / 2);
        let least_of = |half: &[&Got]| half.iter().map(|g| apart(g)).min();
        if let (Some(first), Some(second)) = (least_of(first), least_of(second)) {
            println!(
                "port {index}: the least of the first half and of the second are {} us apart",
                second - first
            );
        }
        let mut late: Vec<i64> = of_port.iter().map(|g| apart(g) - least).collect();
        for (g, late) in of_port.iter().zip(&late) {
            // A request and its answer: the answer's time on meloet's clock lies between.
            let request = (asked.iter().rev()).find(|a| **a <= g.handler_us);
            println!(
                "port {index}: type {:#04x}, {} bytes, handler {} us, port's time {} (100 ns), \
                 handler {late} us after the port's time; {} us after the request before it",
                g.kind,
                g.bytes,
                g.handler_us,
                g.port_time,
                request.map_or(-1, |a| (g.handler_us - a) as i64 - late),
            );
        }
        late.sort_unstable();
        if let (Some(last), Some(middle)) = (late.last(), late.get(late.len() / 2)) {
            println!(
                "port {index}: a handler ran {middle} us after the port's time in the middle, \
                 {last} us at most"
            );
        }
    }
}
