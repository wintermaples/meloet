//! Tests against the real ALSA sequencer (/dev/snd/seq). Where it cannot be opened they pass
//! without checking anything and say so on stderr.

#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use alsa::seq::{Addr, ClientIter, PortSubscribeIter, QuerySubsType, Seq};
use meloet_midi::vkeys::VirtualKeyboard;
use meloet_midi::{
    Button, Keyboard, MidiEvent, MidiInput, MidiMessage, MidiOptions, list_ports, monotonic_us,
};

const WAIT: Duration = Duration::from_secs(3);
/// A key's time may be this far before its send: the sequencer's queue is behind for a moment
/// when its timer tick is handled late.
const QUEUE_BEHIND_US: u64 = 2_000;
const VIRTUAL: MidiOptions = MidiOptions {
    accept_virtual: true,
    only_virtual: false,
    virtual_names: Vec::new(),
    fail_after_events: None,
};

/// Listens only to the virtual keyboard named `name` (and to real ones). A listener that also
/// subscribes to the keyboards of tests running at the same time makes their sends fail: a send
/// to the subscribers returns ENOENT while one of them is closing.
fn only(name: &str) -> MidiOptions {
    MidiOptions {
        virtual_names: vec![name.into()],
        ..VIRTUAL
    }
}

fn sequencer_missing() -> bool {
    let missing = Seq::open(None, None, false).is_err();
    if missing {
        eprintln!("skipped: the ALSA sequencer cannot be opened here");
    }
    missing
}

/// Other tests and the real keyboard share the sequencer, so every test uses its own client name.
fn unique(tag: &str) -> String {
    format!("meloet-vkeys-test-{tag}-{}", std::process::id())
}

fn start(options: MidiOptions) -> (MidiInput, Receiver<MidiMessage>) {
    let (tx, rx) = channel();
    let input = MidiInput::start(options, move |m| {
        let _ = tx.send(m);
    })
    .expect("start the MIDI input");
    (input, rx)
}

/// The next message that `pick` accepts. Messages it rejects are dropped.
fn wait_for<T>(rx: &Receiver<MidiMessage>, mut pick: impl FnMut(&MidiMessage) -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let message = rx
            .recv_timeout(left)
            .expect("the expected message did not come in time");
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

fn added(name: &str) -> impl FnMut(&MidiMessage) -> Option<Keyboard> {
    move |m| match m {
        MidiMessage::Added(k) if k.name == name => Some(k.clone()),
        _ => None,
    }
}

fn until_ready(rx: &Receiver<MidiMessage>) -> Vec<Keyboard> {
    let mut seen = Vec::new();
    wait_for(rx, |m| match m {
        MidiMessage::Added(k) => {
            seen.push(k.clone());
            None
        }
        MidiMessage::Ready => Some(()),
        other => panic!("before Ready came {other:?}"),
    });
    seen
}

#[test]
fn keyboard_that_was_there_before_start_is_added_before_ready() {
    if sequencer_missing() {
        return;
    }
    let name = unique("before");
    let keys = VirtualKeyboard::open(&name).unwrap();
    let (input, rx) = start(only(&name));
    let seen = until_ready(&rx);
    let mine: Vec<_> = seen.iter().filter(|k| k.name == name).collect();
    assert_eq!(mine.len(), 1, "added exactly once: {seen:?}");
    assert_eq!(mine[0].address(), keys.address());
    assert_eq!(mine[0].id, format!("{name}:{name}"));
    assert_eq!(mine[0].label(), format!("{name}:{name} {}", keys.address()));

    let listed = list_ports(VIRTUAL).unwrap();
    assert!(
        listed
            .iter()
            .any(|k| k.name == name && k.address() == keys.address()),
        "{listed:?}"
    );
    assert!(
        list_ports(MidiOptions::default())
            .unwrap()
            .iter()
            .all(|k| k.name != name)
    );
    input.stop();
}

#[test]
fn virtual_keyboard_is_ignored_unless_asked() {
    if sequencer_missing() {
        return;
    }
    let name = unique("ignored");
    let _keys = VirtualKeyboard::open(&name).unwrap();
    let (input, rx) = start(MidiOptions::default());
    assert!(until_ready(&rx).iter().all(|k| k.name != name));
    input.stop();
}

#[test]
fn plugging_and_unplugging_after_start_is_reported_with_the_same_id() {
    if sequencer_missing() {
        return;
    }
    let name = unique("plug");
    let (input, rx) = start(only(&name));
    until_ready(&rx);
    let mut ids = Vec::new();
    for _ in 0..2 {
        let keys = VirtualKeyboard::open(&name).unwrap();
        let k = wait_for(&rx, added(&name));
        assert_eq!(k.address(), keys.address());
        drop(keys);
        let id = k.id.clone();
        wait_for(&rx, |m| {
            matches!(m, MidiMessage::Removed { id: gone } if *gone == id).then_some(())
        });
        ids.push(k.id);
    }
    assert_eq!(ids[0], ids[1], "the id survives plugging in again");
    input.stop();
    // Nothing about this keyboard may be left over (no second Added, no second Removed).
    assert!(rx.try_iter().all(|m| !format!("{m:?}").contains(&name)));
}

#[test]
fn notes_controllers_and_bend_arrive_in_order() {
    if sequencer_missing() {
        return;
    }
    let name = unique("events");
    let keys = VirtualKeyboard::open(&name).unwrap();
    let (input, rx) = start(only(&name));
    let id = wait_for(&rx, added(&name)).id;
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));

    let sent = [
        MidiEvent::NoteOn {
            note: 60,
            velocity: 90,
        },
        MidiEvent::NoteOn {
            note: 60,
            velocity: 0,
        },
        MidiEvent::NoteOn {
            note: 64,
            velocity: 1,
        },
        MidiEvent::NoteOff {
            note: 64,
            velocity: 33,
        },
        MidiEvent::Control {
            controller: 64,
            value: 127,
        },
        MidiEvent::Control {
            controller: 1,
            value: 0,
        },
        MidiEvent::PitchBend { value: -8192 },
        MidiEvent::PitchBend { value: 8191 },
        MidiEvent::PitchBend { value: 0 },
    ];
    let mut expected = sent.to_vec();
    expected[1] = MidiEvent::NoteOff {
        note: 60,
        velocity: 0,
    };

    let before = monotonic_us();
    for event in sent {
        keys.send(event).unwrap();
    }
    for want in expected {
        let (got, t_us) = wait_for(&rx, |m| match m {
            MidiMessage::Event {
                keyboard,
                channel: 0,
                event,
                t_us,
            } if *keyboard == id => Some((*event, *t_us)),
            _ => None,
        });
        assert_eq!(got, want);
        assert!(
            t_us + QUEUE_BEHIND_US >= before && t_us <= monotonic_us(),
            "the time is on the monotonic clock"
        );
    }
    input.stop();
}

#[test]
fn the_channel_comes_with_the_event() {
    if sequencer_missing() {
        return;
    }
    let name = unique("channel");
    let keys = VirtualKeyboard::open(&name).unwrap();
    let (input, rx) = start(only(&name));
    let id = wait_for(&rx, added(&name)).id;
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));
    let knob = MidiEvent::Control {
        controller: 21,
        value: 64,
    };
    keys.send_on(9, knob).unwrap();
    let got = wait_for(&rx, |m| match m {
        MidiMessage::Event {
            keyboard,
            channel,
            event,
            ..
        } if *keyboard == id => Some((*channel, *event)),
        _ => None,
    });
    assert_eq!(got, (9, knob));
    input.stop();
}

#[test]
fn button_port_notes_come_as_buttons_and_never_as_keys() {
    if sequencer_missing() {
        return;
    }
    let name = unique("buttons");
    let keys = VirtualKeyboard::open_with_buttons(&name).unwrap();
    let (input, rx) = start(only(&name));
    let keyboard = wait_for(&rx, added(&name));
    assert_eq!(keyboard.port_name, name, "the key port is the keyboard");
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));

    let press = |note| MidiEvent::NoteOn {
        note,
        velocity: 127,
    };
    keys.press_button(94).unwrap();
    keys.send_button_port(press(60)).unwrap();
    keys.send_button_port(MidiEvent::Control {
        controller: 7,
        value: 10,
    })
    .unwrap();
    keys.press_button(97).unwrap();
    keys.send(press(61)).unwrap();

    let mut got = Vec::new();
    while got.len() < 3 {
        let m = rx.recv_timeout(WAIT).expect("a message in time");
        match &m {
            MidiMessage::Button { keyboard: k, .. } | MidiMessage::Event { keyboard: k, .. }
                if *k == keyboard.id =>
            {
                got.push(m.clone())
            }
            _ => {}
        }
    }
    let id = keyboard.id.clone();
    assert_eq!(
        got,
        [
            MidiMessage::Button {
                keyboard: id.clone(),
                button: Button::Play
            },
            MidiMessage::Button {
                keyboard: id.clone(),
                button: Button::Down
            },
            MidiMessage::Event {
                keyboard: id.clone(),
                channel: 0,
                event: press(61),
                t_us: match &got[2] {
                    MidiMessage::Event { t_us, .. } => *t_us,
                    _ => 0,
                },
            },
        ]
    );
    drop(keys);
    wait_for(&rx, |m| {
        matches!(m, MidiMessage::Removed { id: gone } if *gone == id).then_some(())
    });
    assert!(
        rx.try_iter()
            .all(|m| !matches!(m, MidiMessage::Removed { id: gone } if gone == id)),
        "one keyboard, removed once"
    );
    input.stop();
}

#[test]
fn stop_ends_the_thread_and_the_sink_is_not_called_again() {
    if sequencer_missing() {
        return;
    }
    let name = unique("stop");
    let keys = VirtualKeyboard::open(&name).unwrap();
    for _ in 0..20 {
        let (input, rx) = start(only(&name));
        wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));
        let begun = Instant::now();
        input.stop();
        assert!(
            begun.elapsed() < Duration::from_secs(1),
            "stop took {:?}",
            begun.elapsed()
        );
        keys.send(MidiEvent::NoteOn {
            note: 60,
            velocity: 90,
        })
        .unwrap();
        // Other tests' keyboards may have been heard before the stop; this one never.
        let mine = format!("{name}:{name}");
        assert!(
            rx.try_iter()
                .all(|m| !matches!(m, MidiMessage::Event { keyboard, .. } if keyboard == mine))
        );
        // The sink owned the only sender, so a closed channel means the thread and sink are gone.
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(1)),
            Err(RecvTimeoutError::Disconnected)
        );
    }
    // Stopping while the thread has never been woken by an event, and by plain drop.
    let (input, _rx) = start(only(&name));
    drop(input);
}

#[test]
fn vkeys_tool_plays_and_logs_what_it_sent() {
    if sequencer_missing() {
        return;
    }
    // The tool always uses the plain client name, so this is the only test that may run it.
    let log = std::env::temp_dir().join(format!("meloet-vkeys-{}.json", std::process::id()));
    let (input, rx) = start(only("meloet-vkeys"));
    until_ready(&rx);
    let mut tool = Command::new(env!("CARGO_BIN_EXE_meloet-vkeys"))
        .args([
            "play",
            "--notes",
            "60,64,67",
            "--count",
            "6",
            "--interval-ms",
            "30",
            "--hold-ms",
            "10",
            "--velocity",
            "90",
        ])
        .args(["--lead-ms", "300", "--log"])
        .arg(&log)
        .spawn()
        .unwrap();
    let id = wait_for(&rx, added("meloet-vkeys")).id;
    let mut got = Vec::new();
    while got.len() < 12 {
        got.push(wait_for(&rx, |m| match m {
            MidiMessage::Event {
                keyboard,
                event,
                t_us,
                ..
            } if *keyboard == id => Some((*event, *t_us)),
            _ => None,
        }));
    }
    assert!(tool.wait().unwrap().success());
    wait_for(&rx, |m| {
        matches!(m, MidiMessage::Removed { id: gone } if *gone == id).then_some(())
    });
    input.stop();

    let text = std::fs::read_to_string(&log).unwrap();
    let _ = std::fs::remove_file(&log);
    let field = |line: &str, name: &str| -> u64 {
        let rest = line
            .split(&format!("\"{name}\":"))
            .nth(1)
            .unwrap_or_else(|| panic!("{name} in {line}"));
        rest.split([',', '}']).next().unwrap().parse().unwrap()
    };
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("\"index\"")).collect();
    assert_eq!(lines.len(), 6, "{text}");
    for (i, line) in lines.iter().enumerate() {
        let note = [60, 64, 67][i % 3];
        assert_eq!(
            (
                field(line, "index"),
                field(line, "note"),
                field(line, "velocity")
            ),
            (i as u64, note as u64, 90)
        );
        let (on, on_t) = got[i * 2];
        let (off, off_t) = got[i * 2 + 1];
        assert_eq!(on, MidiEvent::NoteOn { note, velocity: 90 });
        assert_eq!(off, MidiEvent::NoteOff { note, velocity: 0 });
        // Sent and received on the same clock.
        let (sent_on, sent_off) = (field(line, "on_t_us"), field(line, "off_t_us"));
        assert!(
            sent_on <= on_t + QUEUE_BEHIND_US && on_t < sent_on + 50_000,
            "on: sent {sent_on}, got {on_t}"
        );
        assert!(
            sent_off <= off_t + QUEUE_BEHIND_US && off_t < sent_off + 50_000,
            "off: sent {sent_off}, got {off_t}"
        );
    }
}

#[test]
#[ignore = "needs the Keystation 49 MK3 plugged in"]
fn real_keystation_is_added_with_its_first_port_for_keys_and_the_second_for_buttons() {
    const NAME: &str = "Keystation 49 MK3";
    let (input, rx) = start(MidiOptions::default());
    let seen = until_ready(&rx);
    let mine: Vec<_> = seen.iter().filter(|k| k.name == NAME).collect();
    assert_eq!(mine.len(), 1, "{seen:?}");
    let k = mine[0];
    let (client, port) = k.address.split_once(':').unwrap();
    assert_eq!(port, "0");
    eprintln!("label: {}   id: {}", k.label(), k.id);
    assert!(
        seen.iter()
            .all(|k| k.name != "Midi Through" && !k.name.starts_with("PipeWire")),
        "{seen:?}"
    );
    assert!(list_ports(MidiOptions::default()).unwrap().contains(k));

    let seq = Seq::open(None, None, false).unwrap();
    let meloet: Vec<i32> = ClientIter::new(&seq)
        .filter(|c| c.get_name() == Ok("meloet"))
        .map(|c| c.get_client())
        .collect();
    assert!(!meloet.is_empty());
    let listeners = |port: i32| -> usize {
        PortSubscribeIter::new(
            &seq,
            Addr {
                client: client.parse().unwrap(),
                port,
            },
            QuerySubsType::READ,
        )
        .filter(|s| meloet.contains(&s.get_dest().client))
        .count()
    };
    assert_eq!(listeners(0), meloet.len(), "port 0 is heard");
    // Another meloet of an older build may be running, which does not hear port 1.
    assert!(
        listeners(1) >= 1,
        "port 1 (Transport) is heard for its buttons"
    );
    input.stop();
}

#[test]
fn a_failed_thread_says_stopped_last_and_its_sink_starts_again() {
    if sequencer_missing() {
        return;
    }
    let name = unique("fail");
    let keys = VirtualKeyboard::open(&name).unwrap();
    let failing = MidiOptions {
        fail_after_events: Some(2),
        ..only(&name)
    };
    let (input, rx) = start(failing);
    let id = wait_for(&rx, added(&name)).id;
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));
    let note = MidiEvent::NoteOn {
        note: 60,
        velocity: 90,
    };
    for _ in 0..2 {
        keys.send(note).unwrap();
    }
    let mut events = 0;
    wait_for(&rx, |m| match m {
        MidiMessage::Event { keyboard, .. } if *keyboard == id => {
            events += 1;
            None
        }
        MidiMessage::Stopped { .. } => Some(()),
        _ => None,
    });
    assert_eq!(events, 2);

    let sink = input.into_sink().expect("the sink comes back");
    // The thread has ended and its client is closed, so this key reaches nobody.
    keys.send(note).unwrap();
    assert!(
        matches!(
            rx.recv_timeout(Duration::from_millis(200)),
            Err(RecvTimeoutError::Timeout)
        ),
        "nothing after Stopped, and the sink is still alive"
    );
    let again = MidiInput::start_boxed(only(&name), sink)
        .map_err(|(e, _)| e)
        .expect("starts again");
    assert_eq!(wait_for(&rx, added(&name)).id, id);
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));
    keys.send(note).unwrap();
    wait_for(&rx, |m| {
        matches!(m, MidiMessage::Event { keyboard, .. } if *keyboard == id).then_some(())
    });
    again.stop();
    // Stopping on purpose sends no Stopped; the sink is dropped with the thread.
    loop {
        match rx.recv_timeout(WAIT) {
            Ok(MidiMessage::Stopped { .. }) => panic!("Stopped after stop()"),
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => panic!("the sink was not dropped"),
        }
    }
}

/// What came in after a burst the MIDI thread was too busy to read.
#[derive(Debug, Default)]
struct AfterBurst {
    controls: usize,
    released: bool,
    overrun: bool,
    removed: bool,
}

/// Holds key 60 of the virtual keyboard `name`, keeps the MIDI thread busy in its sink while
/// the keyboard sends `burst` controller values and lets go of the key, then lets the thread
/// read again. The thread's sink is busy until the test says so, so the burst waits in the
/// sequencer whatever the PC's load.
fn burst_while_busy(
    name: &str,
    burst: u32,
) -> (
    AfterBurst,
    VirtualKeyboard,
    MidiInput,
    Receiver<MidiMessage>,
) {
    let keys = VirtualKeyboard::open(name).unwrap();
    let (tx, rx) = channel();
    let (busy_tx, busy) = channel::<()>();
    let (go, go_rx) = channel::<()>();
    let mut held = Some((busy_tx, go_rx));
    let input = MidiInput::start(only(name), move |m| {
        if let MidiMessage::Event {
            event: MidiEvent::NoteOn { note: 60, .. },
            ..
        } = &m
            && let Some((busy_tx, go_rx)) = held.take()
        {
            let _ = busy_tx.send(());
            let _ = go_rx.recv_timeout(Duration::from_secs(20));
        }
        let _ = tx.send(m);
    })
    .expect("start the MIDI input");
    let id = wait_for(&rx, added(name)).id;
    wait_for(&rx, |m| (*m == MidiMessage::Ready).then_some(()));
    keys.send(MidiEvent::NoteOn {
        note: 60,
        velocity: 90,
    })
    .unwrap();
    busy.recv_timeout(WAIT)
        .expect("the MIDI thread reads the key");
    for i in 0..burst {
        let control = MidiEvent::Control {
            controller: 1,
            value: (i % 128) as u8,
        };
        keys.send(control).unwrap();
    }
    keys.send(MidiEvent::NoteOff {
        note: 60,
        velocity: 0,
    })
    .unwrap();
    go.send(()).unwrap();
    let mut seen = AfterBurst::default();
    let until = Instant::now() + WAIT;
    while !seen.released && !seen.overrun {
        let Ok(m) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) else {
            break;
        };
        match m {
            MidiMessage::Event {
                keyboard,
                event: MidiEvent::Control { controller: 1, .. },
                ..
            } if keyboard == id => seen.controls += 1,
            MidiMessage::Event {
                keyboard,
                event: MidiEvent::NoteOff { note: 60, .. },
                ..
            } if keyboard == id => seen.released = true,
            MidiMessage::Removed { id: gone } if gone == id => seen.removed = true,
            MidiMessage::Overrun => seen.overrun = true,
            _ => {}
        }
    }
    (seen, keys, input, rx)
}

#[test]
fn a_burst_far_past_the_kernels_default_pool_is_read_whole() {
    if sequencer_missing() {
        return;
    }
    let (seen, _keys, input, _rx) = burst_while_busy(&unique("burst"), 1500);
    assert!(
        seen.released && seen.controls == 1500 && !seen.overrun && !seen.removed,
        "{seen:?}"
    );
    input.stop();
}

#[test]
fn a_burst_past_the_pool_is_told_and_the_keyboard_stays() {
    if sequencer_missing() {
        return;
    }
    let name = unique("overrun");
    let (seen, keys, input, rx) = burst_while_busy(&name, 2500);
    assert!(seen.overrun && !seen.removed, "{seen:?}");
    let pressed = MidiEvent::NoteOn {
        note: 62,
        velocity: 90,
    };
    keys.send(pressed).unwrap();
    wait_for(&rx, |m| match m {
        MidiMessage::Removed { id } if id.starts_with(&name) => panic!("{name} was removed"),
        MidiMessage::Event { event, .. } if *event == pressed => Some(()),
        _ => None,
    });
    input.stop();
}
