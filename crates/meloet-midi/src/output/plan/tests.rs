use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::*;

/// A ring the test writes into.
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

fn on(note: u8) -> OutItem {
    OutItem::Event(voice(MidiEvent::NoteOn { note, velocity: 90 }))
}

fn off(note: u8) -> OutItem {
    OutItem::Event(voice(MidiEvent::NoteOff { note, velocity: 0 }))
}

fn voice(event: MidiEvent) -> OutEvent {
    OutEvent::Voice { channel: 2, event }
}

fn port(id: &str) -> OutDest {
    OutDest::Port(id.into())
}

fn events(sends: &[Outgoing]) -> Vec<(f64, OutEvent)> {
    sends.iter().map(|s| (s.at, s.event)).collect()
}

#[test]
fn events_wait_for_their_time_and_go_in_time_order() {
    let mut plan = Plan::default();
    let (a, b) = (Ring::default(), Ring::default());
    plan.add(port("a"), Box::new(a.clone()));
    plan.add(port("b"), Box::new(b.clone()));
    a.push(&[on(60), OutItem::At(2_000.0), off(60), OutItem::At(3_000.0)]);
    b.push(&[on(64), OutItem::At(1_000.0)]);
    // An event with no time yet waits.
    a.push(&[on(67)]);
    plan.take_in(0.0);
    assert_eq!(plan.next_at(), Some(1_000.0));
    assert!(plan.due(999.0).is_empty());
    let sent = plan.due(2_000.0);
    assert_eq!(
        events(&sent),
        [
            (
                1_000.0,
                voice(MidiEvent::NoteOn {
                    note: 64,
                    velocity: 90
                })
            ),
            (
                2_000.0,
                voice(MidiEvent::NoteOn {
                    note: 60,
                    velocity: 90
                })
            ),
        ]
    );
    assert_eq!(sent[0].dest, port("b"));
    assert_eq!(sent[1].dest, port("a"));
    a.push(&[OutItem::At(2_500.0)]);
    plan.take_in(2_100.0);
    assert_eq!(
        events(&plan.due(10_000.0)),
        [
            (
                2_500.0,
                voice(MidiEvent::NoteOn {
                    note: 67,
                    velocity: 90
                })
            ),
            (
                3_000.0,
                voice(MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                })
            ),
        ]
    );
}

#[test]
fn now_sends_what_waits_at_once() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    a.push(&[on(60), OutItem::Now]);
    plan.take_in(500.0);
    assert_eq!(
        events(&plan.due(500.0)),
        [(
            500.0,
            voice(MidiEvent::NoteOn {
                note: 60,
                velocity: 90
            })
        )]
    );
}

#[test]
fn a_group_whose_time_never_comes_goes_when_it_is_stale() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    a.push(&[on(60)]);
    plan.take_in(100.0);
    assert!(plan.due(100.0 + STALE_US - 1.0).is_empty());
    plan.take_in(100.0 + STALE_US - 1.0);
    assert!(plan.due(100.0 + STALE_US - 1.0).is_empty());
    plan.take_in(100.0 + STALE_US);
    assert_eq!(plan.due(100.0 + STALE_US).len(), 1);
}

#[test]
fn reset_drops_what_waits_and_lets_go_of_what_sounds() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    let pedal = OutItem::Event(voice(MidiEvent::Control {
        controller: 64,
        value: 127,
    }));
    a.push(&[on(60), pedal, OutItem::At(100.0)]);
    plan.take_in(0.0);
    assert_eq!(plan.due(100.0).len(), 2);
    a.push(&[on(62), OutItem::At(5_000.0), on(64), OutItem::Reset]);
    plan.take_in(200.0);
    assert_eq!(
        events(&plan.due(10_000.0)),
        [
            (
                200.0,
                voice(MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                })
            ),
            (
                200.0,
                voice(MidiEvent::Control {
                    controller: 64,
                    value: 0
                })
            ),
        ]
    );
}

#[test]
fn all_off_lets_go_at_its_time_of_what_is_held_then() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    a.push(&[on(60), on(61), OutItem::At(100.0)]);
    a.push(&[off(61), OutItem::AllOff, OutItem::At(300.0)]);
    plan.take_in(0.0);
    assert_eq!(
        events(&plan.due(1_000.0)),
        [
            (
                100.0,
                voice(MidiEvent::NoteOn {
                    note: 60,
                    velocity: 90
                })
            ),
            (
                100.0,
                voice(MidiEvent::NoteOn {
                    note: 61,
                    velocity: 90
                })
            ),
            (
                300.0,
                voice(MidiEvent::NoteOff {
                    note: 61,
                    velocity: 0
                })
            ),
            (
                300.0,
                voice(MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                })
            ),
        ]
    );
}

#[test]
fn a_source_whose_writer_is_gone_lets_go_at_once_and_is_forgotten() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    let bend = OutItem::Event(voice(MidiEvent::PitchBend { value: 300 }));
    a.push(&[on(60), bend, OutItem::At(100.0), on(72), OutItem::At(900.0)]);
    plan.take_in(0.0);
    assert_eq!(plan.due(100.0).len(), 2);
    a.end();
    plan.take_in(200.0);
    assert_eq!(
        events(&plan.due(200.0)),
        [
            (
                200.0,
                voice(MidiEvent::NoteOff {
                    note: 60,
                    velocity: 0
                })
            ),
            (200.0, voice(MidiEvent::PitchBend { value: 0 })),
        ]
    );
    assert!(plan.is_idle());
    assert!(plan.due(10_000.0).is_empty());
}

#[test]
fn real_time_messages_go_before_notes_at_the_same_time() {
    let mut plan = Plan::default();
    let (notes, clock) = (Ring::default(), Ring::default());
    plan.add(port("a"), Box::new(notes.clone()));
    plan.add(OutDest::Clock, Box::new(clock.clone()));
    notes.push(&[on(60), OutItem::At(100.0)]);
    clock.push(&[
        OutItem::Event(OutEvent::Stop),
        OutItem::Event(OutEvent::SongPosition(16)),
        OutItem::Event(OutEvent::Continue),
        OutItem::At(100.0),
    ]);
    plan.take_in(0.0);
    let sent: Vec<OutEvent> = plan.due(100.0).iter().map(|s| s.event).collect();
    assert_eq!(
        sent,
        [
            OutEvent::Stop,
            OutEvent::SongPosition(16),
            OutEvent::Continue,
            voice(MidiEvent::NoteOn {
                note: 60,
                velocity: 90
            }),
        ]
    );
}

#[test]
fn a_key_played_goes_at_once_and_leaves_the_song_s_events_waiting() {
    let mut plan = Plan::default();
    let a = Ring::default();
    plan.add(port("a"), Box::new(a.clone()));
    let key = voice(MidiEvent::NoteOn {
        note: 72,
        velocity: 90,
    });
    a.push(&[off(60), OutItem::Played(key)]);
    plan.take_in(100.0);
    assert_eq!(events(&plan.due(100.0)), [(100.0, key)]);
    a.push(&[OutItem::At(900.0)]);
    plan.take_in(200.0);
    assert_eq!(
        events(&plan.due(1_000.0)),
        [(
            900.0,
            voice(MidiEvent::NoteOff {
                note: 60,
                velocity: 0
            })
        )]
    );
}

#[test]
fn a_clock_that_ends_while_its_receivers_run_stops_them() {
    for (then, says) in [
        (OutEvent::Clock, vec![OutEvent::Stop]),
        (OutEvent::Stop, vec![]),
    ] {
        let mut plan = Plan::default();
        let clock = Ring::default();
        plan.add(OutDest::Clock, Box::new(clock.clone()));
        clock.push(&[
            OutItem::Event(OutEvent::Start),
            OutItem::Event(then),
            OutItem::At(10.0),
        ]);
        plan.take_in(0.0);
        assert_eq!(plan.due(10.0).len(), 2);
        clock.end();
        plan.take_in(20.0);
        let sent: Vec<OutEvent> = plan.due(20.0).iter().map(|s| s.event).collect();
        assert_eq!(sent, says);
    }
}
