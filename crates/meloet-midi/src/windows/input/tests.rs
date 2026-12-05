//! The MIDI thread with Windows' real watcher and ports. They hold on a PC with no MIDI input
//! too; with one keyboard of one port plugged in, the keys are also run through it.

use std::sync::Mutex;
use std::sync::atomic::Ordering::SeqCst;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::*;
use crate::MidiEvent;
use crate::book::PortFacts;
use crate::gate::Admit;
use crate::windows::winrt::live::HANDLERS;

/// The tests here run one at a time, so that the counts of handlers and threads are theirs.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `work` on a thread of its own and fails, instead of hanging, when it takes longer than
/// `limit`.
fn within(limit: Duration, work: impl FnOnce() + Send + 'static) {
    let (done, finished) = mpsc::channel();
    let worker = thread::spawn(move || {
        work();
        let _ = done.send(());
    });
    match finished.recv_timeout(limit) {
        Ok(()) => worker.join().unwrap(),
        Err(RecvTimeoutError::Disconnected) => {
            std::panic::resume_unwind(worker.join().unwrap_err())
        }
        Err(RecvTimeoutError::Timeout) => panic!("still running after {limit:?}"),
    }
}

const READY_LIMIT: Duration = Duration::from_secs(10);

/// Starts the MIDI thread and waits for `Ready`; gives what came before it.
fn started(options: MidiOptions) -> (Listening, Receiver<MidiMessage>, Vec<MidiMessage>) {
    let (tx, rx) = mpsc::channel();
    let sink: MidiSink = Box::new(move |m| {
        let _ = tx.send(m);
    });
    let listening = Listening::start(options, sink)
        .map_err(|(e, _)| e)
        .expect("the MIDI thread starts");
    let mut before = Vec::new();
    loop {
        match rx.recv_timeout(READY_LIMIT).expect("Ready comes") {
            MidiMessage::Ready => break,
            other => before.push(other),
        }
    }
    (listening, rx, before)
}

fn added(before: &[MidiMessage]) -> Vec<Keyboard> {
    before
        .iter()
        .map(|m| match m {
            MidiMessage::Added(k) => k.clone(),
            other => panic!("only keyboards come before Ready: {other:?}"),
        })
        .collect()
}

fn ports_here() -> Vec<PortFacts> {
    let _apartment = Apartment::enter().expect("COM on this thread");
    winrt::ports_now(LIST_WITHIN)
        .expect("a list")
        .expect("the list in time")
}

/// The handlers Windows still holds go when it lets them go, which may be a moment after.
fn handlers_let_go() -> isize {
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        let left = HANDLERS.load(SeqCst);
        if left == 0 || Instant::now() > until {
            return left;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn threads_of_this_process() -> usize {
    // SAFETY: a snapshot of every thread, read with an entry of the size it asks for and
    // closed at the end.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        assert_ne!(snapshot, INVALID_HANDLE_VALUE);
        let me = GetCurrentProcessId();
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut count = 0;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == me {
                count += 1;
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        count
    }
}

#[test]
fn this_pcs_midi_inputs() {
    let _one = one_at_a_time();
    for port in ports_here() {
        println!(
            "port: id={} name={:?} device={:?}",
            port.id, port.name, port.device
        );
    }
    for keyboard in list_ports(MidiOptions::default()).expect("the keyboards") {
        println!("keyboard: {keyboard:?}");
    }
}

#[test]
fn the_keyboards_there_come_before_ready_then_the_outputs() {
    let _one = one_at_a_time();
    within(Duration::from_secs(30), || {
        let listed = list_ports(MidiOptions::default()).expect("the keyboards");
        let (listening, rx, before) = started(MidiOptions::default());
        let added = added(&before);
        println!("listed: {listed:?}\nadded: {added:?}");
        // A port another program holds cannot be opened, so some may be missing.
        assert!(added.iter().all(|k| listed.contains(k)), "{added:?}");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(MidiMessage::Outputs(Vec::new()))
        );
        let sink = listening.into_sink();
        assert!(sink.is_some(), "the sink comes back");
        assert!(
            rx.try_iter()
                .all(|m| matches!(m, MidiMessage::Event { .. })),
            "nothing but keys after the start"
        );
        assert_eq!(handlers_let_go(), 0);
    });
}

#[test]
fn starts_and_stops_twenty_times_without_a_hang_or_a_leak() {
    let _one = one_at_a_time();
    within(Duration::from_secs(180), || {
        // The first round brings Windows' own threads that stay.
        let (listening, _rx, before) = started(MidiOptions::default());
        let first = added(&before);
        drop(listening);
        assert_eq!(handlers_let_go(), 0);
        thread::sleep(Duration::from_millis(500));
        let threads_before = threads_of_this_process();
        let mut slowest = Duration::ZERO;
        for round in 0..20 {
            let began = Instant::now();
            let (listening, _rx, before) = started(MidiOptions::default());
            slowest = slowest.max(began.elapsed());
            assert_eq!(added(&before), first, "round {round}");
            let stopping = Instant::now();
            drop(listening);
            assert!(
                stopping.elapsed() < Duration::from_secs(2),
                "round {round}: the stop took {:?}",
                stopping.elapsed()
            );
            assert_eq!(handlers_let_go(), 0, "round {round}");
        }
        thread::sleep(Duration::from_millis(500));
        let threads_after = threads_of_this_process();
        println!(
            "keyboards: {first:?}; slowest Ready: {slowest:?}; threads: {threads_before} → {threads_after}"
        );
        assert!(
            threads_after <= threads_before + 4,
            "threads: {threads_before} → {threads_after}"
        );
    });
}

/// With exactly one keyboard plugged in and no other MIDI input port: the keyboard and how
/// many ports it has. Its ports are opened as serials `1..=ports`.
fn the_one_keyboard() -> Option<(Keyboard, u32)> {
    let ports = ports_here();
    let keyboards = list_ports(MidiOptions::default()).expect("the keyboards");
    let device = ports.first().and_then(|p| p.device.clone());
    if keyboards.len() == 1 && (ports.len() == 1 || ports.iter().all(|p| p.device == device)) {
        let keyboard = keyboards.into_iter().next()?;
        Some((keyboard, ports.len() as u32))
    } else {
        println!("left out: it needs exactly one keyboard and no other MIDI input ({ports:?})");
        None
    }
}

fn send_key(listening: &Listening, serial: u32, t_us: u64, event: MidiEvent) {
    let Admit::Send(generation) = listening.inbox.gate.admit() else {
        panic!("the key is let in");
    };
    let _ = listening.inbox.tx.send(Msg::Key(Key {
        serial,
        generation,
        channel: 2,
        event,
        t_us,
        port_time: 0,
    }));
}

const ON: MidiEvent = MidiEvent::NoteOn {
    note: 60,
    velocity: 90,
};
const OFF: MidiEvent = MidiEvent::NoteOff {
    note: 60,
    velocity: 0,
};
/// The MCU note of the play button.
const PLAY: MidiEvent = MidiEvent::NoteOn {
    note: 94,
    velocity: 127,
};

/// Starts the MIDI thread with the one keyboard there, and gives the serial of its key port.
/// Every other port of it gives its MCU notes as buttons.
fn started_with_the_keyboard(
    options: MidiOptions,
) -> Option<(Listening, Receiver<MidiMessage>, Keyboard, u32)> {
    let (keyboard, ports) = the_one_keyboard()?;
    let (listening, rx, before) = started(options);
    if added(&before) != [keyboard.clone()] {
        println!("left out: the port did not open (another program may hold it)");
        return None;
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(2)),
        Ok(MidiMessage::Outputs(Vec::new()))
    );
    let mut keys = None;
    for serial in 1..=ports {
        send_key(&listening, serial, 1, PLAY);
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(MidiMessage::Event {
                keyboard: k, event, ..
            }) => {
                assert_eq!((k, event), (keyboard.id.clone(), PLAY));
                assert_eq!(keys.replace(serial), None, "one key port");
            }
            Ok(MidiMessage::Button {
                keyboard: k,
                button,
            }) => {
                assert_eq!((k, button), (keyboard.id.clone(), crate::Button::Play));
            }
            other => panic!("serial {serial}: {other:?}"),
        }
    }
    Some((listening, rx, keyboard, keys.expect("a key port")))
}

#[test]
fn keys_go_to_their_keyboard_and_their_times_never_go_back() {
    let _one = one_at_a_time();
    within(Duration::from_secs(30), || {
        let Some((listening, rx, keyboard, keys)) =
            started_with_the_keyboard(MidiOptions::default())
        else {
            return;
        };
        send_key(&listening, keys, 1_000, ON);
        send_key(&listening, keys, 900, OFF);
        let event = |t_us, event| MidiMessage::Event {
            keyboard: keyboard.id.clone(),
            channel: 2,
            event,
            t_us,
        };
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(event(1_000, ON))
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(event(1_000, OFF))
        );
        // A port that is not open sends nowhere.
        send_key(&listening, 99, 3_000, ON);

        // The mark of dropped keys: the keyboard lets go of everything.
        send_key(&listening, keys, 2_000, ON);
        let _ = listening.inbox.tx.send(Msg::Mark);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(event(2_000, ON))
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(MidiMessage::Overrun)
        );
        drop(listening);
        assert_eq!(handlers_let_go(), 0);
    });
}

#[test]
fn a_failure_ends_the_thread_with_stopped_and_the_sink_comes_back() {
    let _one = one_at_a_time();
    within(Duration::from_secs(30), || {
        let options = MidiOptions {
            fail_after_events: Some(3),
            ..MidiOptions::default()
        };
        // The key port's first event is the play note of `started_with_the_keyboard`.
        let Some((listening, rx, _, keys)) = started_with_the_keyboard(options) else {
            return;
        };
        for t_us in [10, 20, 30] {
            send_key(&listening, keys, t_us, ON);
        }
        let mut after: Vec<MidiMessage> = Vec::new();
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(2)) {
            after.push(m);
        }
        let events = after
            .iter()
            .filter(|m| matches!(m, MidiMessage::Event { .. }))
            .count();
        assert_eq!(events, 2, "{after:?}");
        assert_eq!(
            after.last(),
            Some(&MidiMessage::Stopped {
                reason: "failure injected for a test".into()
            })
        );
        assert!(listening.into_sink().is_some());
        assert_eq!(handlers_let_go(), 0);
    });
}
