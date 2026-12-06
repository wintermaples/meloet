use std::collections::HashMap;

use super::*;
use crate::Keyboard;
use crate::book::PortFacts;

/// The two ports of a Keystation 49 MK3, one device: the first carries the keys.
const KEYS: &str = r"\\?\SWD#MIDISRV#MIDIU_KS49_0#{6dc23320}";
const MIDIIN2: &str = r"\\?\SWD#MIDISRV#MIDIU_KS49_1#{6dc23320}";
const DEVICE: &str = "{c9a1c3e5-ks49}";

fn keys_port() -> PortFacts {
    PortFacts {
        id: KEYS.into(),
        name: "Keystation 49 MK3".into(),
        device: Some(DEVICE.into()),
    }
}

fn midiin2_port() -> PortFacts {
    PortFacts {
        id: MIDIIN2.into(),
        name: "MIDIIN2 (Keystation 49 MK3)".into(),
        device: Some(DEVICE.into()),
    }
}

fn ks49() -> Keyboard {
    Keyboard {
        id: "Keystation 49 MK3:Keystation 49 MK3".into(),
        name: "Keystation 49 MK3".into(),
        port_name: "Keystation 49 MK3".into(),
        address: KEYS.into(),
    }
}

fn cannot_open() -> MidiMessage {
    MidiMessage::Trouble(vec![Trouble::CannotOpen {
        keyboard: "Keystation 49 MK3".into(),
        one_program: false,
    }])
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The OS side, made up: it records what it is asked; the test says how each opening ends.
#[derive(Default)]
struct Pc {
    /// Openings started and not ended, by serial: their port.
    going: HashMap<u32, String>,
    /// Every opening started: its serial and port, and when.
    started: Vec<(u32, String, Duration)>,
    cancelled: Vec<u32>,
    closed: Vec<String>,
    told: Vec<MidiMessage>,
    /// Ports whose openings cannot even be started.
    refused: Vec<String>,
    /// The time of the step being run, from the start.
    at: Duration,
}

impl Side for Pc {
    fn start(&mut self, serial: u32, id: &str) -> bool {
        if self.refused.iter().any(|r| r == id) {
            return false;
        }
        self.going.insert(serial, id.to_owned());
        self.started.push((serial, id.to_owned(), self.at));
        true
    }

    fn cancel(&mut self, serial: u32) {
        self.going.remove(&serial);
        self.cancelled.push(serial);
    }

    fn close(&mut self, id: &str) {
        self.closed.push(id.to_owned());
    }

    fn tell(&mut self, message: MidiMessage) {
        self.told.push(message);
    }
}

/// Ports and a made-up PC, with a clock that only moves when told.
struct World {
    ports: Ports,
    pc: Pc,
    t0: Instant,
    ready_by: Instant,
}

impl World {
    /// Started with no port: `Ready` at once.
    fn new() -> World {
        let t0 = Instant::now();
        let mut world = World {
            ports: Ports::new(MidiOptions::default()),
            pc: Pc::default(),
            t0,
            ready_by: t0 + Duration::from_secs(3),
        };
        world.step(0, |b, o| b.counted(o));
        assert_eq!(world.take_told(), [MidiMessage::Ready]);
        world
    }

    fn now(&mut self, ms_from_start: u64) -> Instant {
        self.pc.at = ms(ms_from_start);
        self.t0 + self.pc.at
    }

    fn step(&mut self, at: u64, step: impl FnOnce(&mut Book, &mut Vec<Do>)) {
        let now = self.now(at);
        self.ports.step(now, &mut self.pc, step);
    }

    /// Lets the time run to `until`, waking whenever the ports ask to be woken.
    fn wait(&mut self, until: u64) {
        while let Some(next) = self.ports.next_at() {
            let at = next.saturating_duration_since(self.t0).as_millis() as u64;
            if at > until {
                break;
            }
            let now = self.now(at);
            self.ports.on_time(now, self.ready_by, &mut self.pc);
        }
        self.now(until);
    }

    /// The opening going on for `id` ends at `at`, with a port or without one.
    fn answer(&mut self, id: &str, at: u64, ok: bool) {
        let serial = self.serial_of(id);
        let now = self.now(at);
        self.pc.going.remove(&serial);
        assert_eq!(self.ports.awaited(serial), Some(id), "awaited");
        self.ports.answered(serial, ok, now, &mut self.pc);
    }

    fn serial_of(&self, id: &str) -> u32 {
        let found = self.pc.going.iter().find(|(_, g)| *g == id);
        *found
            .unwrap_or_else(|| panic!("no opening of {id} goes on"))
            .0
    }

    /// When the openings of `id` were started, from the start.
    fn starts_of(&self, id: &str) -> Vec<u64> {
        (self.pc.started.iter())
            .filter(|(_, s, _)| s == id)
            .map(|(_, _, at)| at.as_millis() as u64)
            .collect()
    }

    fn take_told(&mut self) -> Vec<MidiMessage> {
        std::mem::take(&mut self.pc.told)
    }

    /// The keyboard is plugged in at `at`: its ports are told of 30 ms apart, in this order.
    fn plug(&mut self, at: u64, ports: [PortFacts; 2]) {
        let [first, second] = ports;
        self.step(at, |b, o| b.found(first, o));
        self.step(at + 30, |b, o| b.found(second, o));
    }
}

/// Plugged in at 1 000 (the key port first, the button port 30 ms later); the key port's first
/// opening has started at 1 200, and the button port opens at 1 230.
fn plugged_and_first_opening_started() -> World {
    let mut w = World::new();
    w.plug(1_000, [keys_port(), midiin2_port()]);
    assert!(w.pc.started.is_empty(), "the ports settle first");
    w.wait(1_200);
    assert_eq!(w.starts_of(KEYS), [1_200]);
    w
}

/// The button port, due at 1 230, opens.
fn button_port_opens(w: &mut World) {
    w.wait(1_230);
    w.answer(MIDIIN2, 1_240, true);
}

#[test]
fn a_port_whose_openings_give_nothing_is_tried_for_about_two_seconds_before_it_is_said() {
    let mut w = plugged_and_first_opening_started();
    w.answer(KEYS, 1_220, false);
    button_port_opens(&mut w);
    assert!(w.take_told().is_empty(), "the keys are not there yet");
    for (start, end) in [(1_470, 1_490), (1_990, 2_010)] {
        w.wait(start);
        w.answer(KEYS, end, false);
        assert!(
            w.take_told().is_empty(),
            "nothing is said while it is tried again"
        );
    }
    w.wait(3_009);
    assert!(w.take_told().is_empty());
    w.wait(3_010);
    w.answer(KEYS, 3_030, false);
    assert_eq!(w.starts_of(KEYS), [1_200, 1_470, 1_990, 3_010]);
    assert_eq!(w.take_told(), [cannot_open()], "said after the last try");
    assert_eq!(w.ports.book().unopened(), ["Keystation 49 MK3"]);
    assert_eq!(w.ports.next_at(), None, "not tried again by itself");

    // Windows tells of the port again: tried anew, and the line goes away.
    w.step(6_000, |b, o| b.updated(KEYS, o));
    assert_eq!(w.take_told(), [MidiMessage::Trouble(Vec::new())]);
    w.wait(6_200);
    w.answer(KEYS, 6_230, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
}

#[test]
fn a_port_that_opens_at_its_third_try_is_added_and_nothing_else_is_said() {
    let mut w = plugged_and_first_opening_started();
    w.answer(KEYS, 1_210, false);
    button_port_opens(&mut w);
    assert!(w.take_told().is_empty(), "the keys are not there yet");
    w.wait(1_460);
    w.answer(KEYS, 1_470, false);
    w.wait(1_970);
    assert_eq!(w.starts_of(KEYS), [1_200, 1_460, 1_970]);
    w.answer(KEYS, 1_990, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
    assert!(w.ports.book().unopened().is_empty());
    assert_eq!(w.ports.next_at(), None);
}

#[test]
fn an_opening_that_cannot_be_started_counts_as_one_that_gave_nothing() {
    let mut w = World::new();
    w.pc.refused.push(KEYS.into());
    w.plug(1_000, [keys_port(), midiin2_port()]);
    w.wait(1_200);
    button_port_opens(&mut w);
    assert!(w.take_told().is_empty());
    // Refused at 1 200, 1 450 and 1 950; the fourth, at 2 950, is let through and opens.
    w.wait(2_900);
    assert!(w.take_told().is_empty(), "nothing said yet");
    w.pc.refused.clear();
    w.wait(2_950);
    assert_eq!(w.starts_of(KEYS), [2_950]);
    w.answer(KEYS, 2_960, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);

    // Refused every time, the port is said at its last try.
    let mut w = World::new();
    w.pc.refused.push(KEYS.into());
    w.plug(1_000, [keys_port(), midiin2_port()]);
    w.wait(1_200);
    button_port_opens(&mut w);
    w.wait(2_949);
    assert!(w.take_told().is_empty());
    w.wait(2_950);
    assert_eq!(w.take_told(), [cannot_open()]);
}

#[test]
fn openings_that_never_end_are_given_up_and_asked_for_again_at_once() {
    let mut w = plugged_and_first_opening_started();
    // The key port's opening hangs. After a second it is given up, and the button port, asked
    // for after it, goes first.
    w.wait(2_200);
    assert_eq!(w.pc.cancelled.len(), 1);
    w.answer(MIDIIN2, 2_210, true);
    for at in [2_210, 3_210, 4_210] {
        assert_eq!(w.starts_of(KEYS).last(), Some(&at));
        assert!(w.take_told().is_empty());
        w.wait(at + 1_000);
    }
    assert_eq!(w.starts_of(KEYS), [1_200, 2_210, 3_210, 4_210]);
    assert_eq!(w.pc.cancelled.len(), 4);
    assert_eq!(w.take_told(), [cannot_open()]);
}

#[test]
fn a_port_that_a_given_up_opening_gives_after_all_is_taken() {
    let mut w = plugged_and_first_opening_started();
    let first = w.serial_of(KEYS);
    w.wait(2_200);
    // The button port opens; then the key port's second opening goes on.
    w.answer(MIDIIN2, 2_210, true);
    let second = w.serial_of(KEYS);
    assert_ne!(first, second);
    // The first, given up, ends with a port after all: it is taken and the second cancelled.
    let now = w.now(2_500);
    assert_eq!(w.ports.awaited(first), Some(KEYS));
    w.ports.answered(first, true, now, &mut w.pc);
    assert!(w.pc.cancelled.contains(&second));
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
    assert_eq!(w.ports.awaited(second), None, "the second's port is let go");
    assert_eq!(w.ports.next_at(), None);

    // Once the port is open, the late port of an opening given up is let go.
    let mut w = plugged_and_first_opening_started();
    let first = w.serial_of(KEYS);
    w.wait(2_200);
    w.answer(MIDIIN2, 2_210, true);
    w.answer(KEYS, 2_230, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
    assert_eq!(w.ports.awaited(first), None);
}

#[test]
fn a_port_that_waits_for_its_next_try_does_not_hold_the_others_back() {
    let mut w = World::new();
    // The button port is told of first.
    w.plug(1_000, [midiin2_port(), keys_port()]);
    w.wait(1_200);
    assert_eq!(w.starts_of(MIDIIN2), [1_200]);
    w.answer(MIDIIN2, 1_210, false);
    // The key port, due at 1 230, goes while the button port waits.
    w.wait(1_230);
    assert_eq!(w.starts_of(KEYS), [1_230]);
    w.answer(KEYS, 1_240, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
    w.wait(1_460);
    assert_eq!(w.starts_of(MIDIIN2), [1_200, 1_460]);
    w.answer(MIDIIN2, 1_470, true);
    assert!(
        w.take_told().is_empty(),
        "a button port changes nothing that is told"
    );
}

#[test]
fn a_port_pulled_out_while_it_waits_for_its_next_try_is_not_opened_and_comes_back_anew() {
    let mut w = plugged_and_first_opening_started();
    w.answer(KEYS, 1_210, false);
    button_port_opens(&mut w);
    // Pulled out before the next try.
    w.step(1_300, |b, o| b.gone(KEYS, o));
    w.step(1_310, |b, o| b.gone(MIDIIN2, o));
    assert!(w.pc.closed.iter().any(|c| c == KEYS));
    w.wait(5_000);
    assert_eq!(w.starts_of(KEYS), [1_200], "never tried again");
    assert!(
        w.take_told().is_empty(),
        "it was never added, and nothing is said"
    );

    // Plugged in again: its tries start from nothing, so a fourth one may still open it.
    w.plug(6_000, [keys_port(), midiin2_port()]);
    w.wait(6_200);
    w.answer(KEYS, 6_210, false);
    w.wait(6_230);
    w.answer(MIDIIN2, 6_240, true);
    for (start, end) in [(6_460, 6_470), (6_970, 6_980)] {
        w.wait(start);
        w.answer(KEYS, end, false);
    }
    w.wait(7_980);
    assert_eq!(w.starts_of(KEYS), [1_200, 6_200, 6_460, 6_970, 7_980]);
    assert!(w.take_told().is_empty());
    w.answer(KEYS, 7_990, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
}

#[test]
fn windows_telling_of_a_port_again_while_it_waits_changes_nothing() {
    let mut w = plugged_and_first_opening_started();
    w.answer(KEYS, 1_210, false);
    button_port_opens(&mut w);
    w.step(1_300, |b, o| b.updated(KEYS, o));
    w.step(1_310, |b, o| b.found(keys_port(), o));
    w.wait(1_460);
    assert_eq!(w.starts_of(KEYS), [1_200, 1_460], "one try, at its time");
}

#[test]
fn a_port_gone_and_told_of_again_while_it_opens_is_opened_anew() {
    let mut w = plugged_and_first_opening_started();
    let old = w.serial_of(KEYS);
    w.step(1_210, |b, o| b.gone(KEYS, o));
    assert!(w.pc.cancelled.contains(&old));
    w.step(1_220, |b, o| b.found(keys_port(), o));
    // The old opening's port, if it comes, is let go.
    assert_eq!(w.ports.awaited(old), None);
    button_port_opens(&mut w);
    w.wait(1_420);
    assert_eq!(w.starts_of(KEYS), [1_200, 1_420]);
    w.answer(KEYS, 1_430, true);
    assert_eq!(w.take_told(), [MidiMessage::Added(ks49())]);
}

#[test]
fn at_the_start_a_port_that_needs_tries_holds_ready_back_until_it_opens() {
    let t0 = Instant::now();
    let mut w = World {
        ports: Ports::new(MidiOptions::default()),
        pc: Pc::default(),
        t0,
        ready_by: t0 + Duration::from_secs(3),
    };
    w.step(0, |b, o| b.found(keys_port(), o));
    w.step(0, |b, o| b.found(midiin2_port(), o));
    w.step(5, |b, o| b.counted(o));
    assert_eq!(w.starts_of(KEYS), [0], "no settling before Ready");
    w.answer(KEYS, 10, false);
    w.answer(MIDIIN2, 20, true);
    assert!(w.take_told().is_empty());
    w.wait(260);
    w.answer(KEYS, 270, true);
    assert_eq!(
        w.take_told(),
        [MidiMessage::Added(ks49()), MidiMessage::Ready]
    );
}
