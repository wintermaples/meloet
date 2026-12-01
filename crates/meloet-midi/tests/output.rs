//! Sending to a port of the real ALSA sequencer (round 14 X2). Where it cannot be opened they
//! pass without checking anything and say so on stderr.

use std::collections::VecDeque;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alsa::seq::Seq;
use meloet_midi::vkeys::VirtualSynth;
use meloet_midi::{
    MidiEvent, MidiInput, MidiMessage, MidiOptions, MidiOutput, OutDest, OutEvent, OutItem,
    OutPort, OutSource, list_out_ports, monotonic_us,
};

fn sequencer_missing() -> bool {
    let missing = Seq::open(None, None, false).is_err();
    if missing {
        eprintln!("skipped: the ALSA sequencer cannot be opened here");
    }
    missing
}

fn unique(tag: &str) -> String {
    format!("meloet-vkeys-out-{tag}-{}", std::process::id())
}

fn only(name: &str) -> MidiOptions {
    MidiOptions {
        accept_virtual: true,
        virtual_names: vec![name.into()],
        ..MidiOptions::default()
    }
}

#[derive(Clone, Default)]
struct Ring(Arc<Mutex<(VecDeque<OutItem>, bool)>>);

impl Ring {
    fn push(&self, items: &[OutItem]) {
        self.0.lock().unwrap().0.extend(items.iter().copied());
    }

    fn end(&self) {
        self.0.lock().unwrap().1 = true;
    }
}

impl OutSource for Ring {
    fn next(&mut self) -> Option<OutItem> {
        self.0.lock().unwrap().0.pop_front()
    }

    fn ended(&self) -> bool {
        self.0.lock().unwrap().1
    }
}

fn mine(name: &str) -> OutPort {
    let ports = list_out_ports(only(name)).expect("list the ports");
    let found: Vec<OutPort> = ports.into_iter().filter(|p| p.name == name).collect();
    assert_eq!(found.len(), 1, "the synth is listed once: {found:?}");
    found.into_iter().next().unwrap()
}

fn voice(event: MidiEvent) -> OutEvent {
    OutEvent::Voice { channel: 5, event }
}

#[test]
fn the_virtual_synth_is_listed_as_a_port_to_send_to() {
    if sequencer_missing() {
        return;
    }
    let name = unique("listed");
    let synth = VirtualSynth::open(&name).unwrap();
    let port = mine(&name);
    assert_eq!(port.id, format!("{name}:{name}"));
    assert_eq!(format!("{}:{}", port.client, port.port), synth.address());
    // Without asking for virtual clients, it is not there.
    let all = list_out_ports(MidiOptions::default()).unwrap();
    assert!(all.iter().all(|p| p.name != name));
    // Nor are meloet's own clients.
    let output = MidiOutput::start().unwrap();
    let all = list_out_ports(only(&name)).unwrap();
    assert!(all.iter().all(|p| p.name != "meloet"), "{all:?}");
    drop(output);
}

#[test]
fn events_arrive_at_their_time_in_order() {
    if sequencer_missing() {
        return;
    }
    let name = unique("timed");
    let synth = VirtualSynth::open(&name).unwrap();
    let port = mine(&name);
    let output = MidiOutput::start().unwrap();
    output.set_ports(vec![port.clone()]);
    let ring = Ring::default();
    output.add(OutDest::Port(port.id.clone()), Box::new(ring.clone()));
    let t0 = monotonic_us() as f64 + 40_000.0;
    let on = voice(MidiEvent::NoteOn {
        note: 60,
        velocity: 100,
    });
    let bend = voice(MidiEvent::PitchBend { value: -4000 });
    let off = voice(MidiEvent::NoteOff {
        note: 60,
        velocity: 0,
    });
    ring.push(&[
        OutItem::Event(on),
        OutItem::Event(bend),
        OutItem::At(t0),
        OutItem::Event(off),
        OutItem::At(t0 + 25_000.0),
    ]);
    let got: Vec<(OutEvent, u64)> = (0..3)
        .map(|_| synth.read(Duration::from_secs(2)).expect("an event"))
        .collect();
    assert_eq!(
        got.iter().map(|(e, _)| *e).collect::<Vec<_>>(),
        [on, bend, off]
    );
    // Never early; late by the scheduler's wake-up only, with room for a loaded PC.
    let late = |(_, t): &(OutEvent, u64), at: f64| *t as f64 - at;
    for (event, at) in [(&got[0], t0), (&got[2], t0 + 25_000.0)] {
        let late = late(event, at);
        assert!((-100.0..20_000.0).contains(&late), "late by {late} µs");
    }
}

#[test]
fn a_source_that_ends_lets_go_of_its_notes_and_live_keys_go_at_once() {
    if sequencer_missing() {
        return;
    }
    let name = unique("ends");
    let synth = VirtualSynth::open(&name).unwrap();
    let port = mine(&name);
    let output = MidiOutput::start().unwrap();
    output.set_ports(vec![port.clone()]);
    let ring = Ring::default();
    output.add(OutDest::Port(port.id.clone()), Box::new(ring.clone()));
    let on = voice(MidiEvent::NoteOn {
        note: 64,
        velocity: 90,
    });
    let sent = Instant::now();
    ring.push(&[OutItem::Event(on), OutItem::Now]);
    assert_eq!(synth.read(Duration::from_secs(2)).map(|(e, _)| e), Some(on));
    assert!(sent.elapsed() < Duration::from_millis(500));
    ring.end();
    assert_eq!(
        synth.read(Duration::from_secs(2)).map(|(e, _)| e),
        Some(voice(MidiEvent::NoteOff {
            note: 64,
            velocity: 0
        }))
    );
}

#[test]
fn the_clock_goes_to_the_clock_port_only() {
    if sequencer_missing() {
        return;
    }
    let name = unique("clock");
    let synth = VirtualSynth::open(&name).unwrap();
    let port = mine(&name);
    let output = MidiOutput::start().unwrap();
    output.set_ports(vec![port.clone()]);
    let ring = Ring::default();
    output.add(OutDest::Clock, Box::new(ring.clone()));
    ring.push(&[OutItem::Event(OutEvent::Clock), OutItem::Now]);
    assert_eq!(synth.read(Duration::from_millis(200)), None);
    output.set_clock_port(Some(port.id.clone()));
    ring.push(&[
        OutItem::Event(OutEvent::SongPosition(300)),
        OutItem::Event(OutEvent::Continue),
        OutItem::Event(OutEvent::Clock),
        OutItem::Now,
    ]);
    let got: Vec<OutEvent> = (0..3)
        .filter_map(|_| synth.read(Duration::from_secs(2)).map(|(e, _)| e))
        .collect();
    assert_eq!(
        got,
        [
            OutEvent::SongPosition(300),
            OutEvent::Continue,
            OutEvent::Clock
        ]
    );
    // The port given up hears Stop at once.
    output.set_clock_port(None);
    assert_eq!(
        synth.read(Duration::from_secs(2)).map(|(e, _)| e),
        Some(OutEvent::Stop)
    );
}

#[test]
fn the_input_thread_reports_the_ports_to_send_to() {
    if sequencer_missing() {
        return;
    }
    let name = unique("reported");
    let (tx, rx) = channel();
    let input = MidiInput::start(only(&name), move |m| {
        let _ = tx.send(m);
    })
    .unwrap();
    let ours = |ports: &[OutPort]| ports.iter().filter(|p| p.name == name).count();
    let wait_for = |want: usize| {
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left).expect("the ports were not reported") {
                MidiMessage::Outputs(ports) if ours(&ports) == want => return,
                _ => {}
            }
        }
    };
    wait_for(0);
    let synth = VirtualSynth::open(&name).unwrap();
    wait_for(1);
    drop(synth);
    wait_for(0);
    input.stop();
}
