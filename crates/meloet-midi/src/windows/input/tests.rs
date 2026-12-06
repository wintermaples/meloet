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
use crate::book::PortFacts;
use crate::gate::Admit;
use crate::trouble::troubles;
use crate::windows::winrt::live::HANDLERS;
use crate::{MidiEvent, Trouble};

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

/// Starts the MIDI thread and waits for `Ready`; gives what came before it. Why a keyboard may
/// not show is left out: what this PC says is not the test's.
fn started(options: MidiOptions) -> (Listening, Receiver<MidiMessage>, Vec<MidiMessage>) {
    started_telling(options, |m| !matches!(m, MidiMessage::Trouble(_)))
}

fn started_telling(
    options: MidiOptions,
    wanted: impl Fn(&MidiMessage) -> bool + Send + 'static,
) -> (Listening, Receiver<MidiMessage>, Vec<MidiMessage>) {
    let (tx, rx) = mpsc::channel();
    let sink: MidiSink = Box::new(move |m| {
        if wanted(&m) {
            let _ = tx.send(m);
        }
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
    let _apartment = Apartment::enter_kept().expect("COM on this thread");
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

/// With exactly one keyboard plugged in and no other MIDI input port: the keyboard, how many
/// ports it has and the id of its key port (the lowest, as the book takes it).
fn the_one_keyboard() -> Option<(Keyboard, u32, String)> {
    let ports = ports_here();
    let keyboards = list_ports(MidiOptions::default()).expect("the keyboards");
    let device = ports.first().and_then(|p| p.device.clone());
    if keyboards.len() == 1 && (ports.len() == 1 || ports.iter().all(|p| p.device == device)) {
        let keyboard = keyboards.into_iter().next()?;
        let keys = ports.iter().map(|p| p.id.clone()).min()?;
        Some((keyboard, ports.len() as u32, keys))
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
/// Every other port of it gives its MCU notes as buttons. An opening given up is tried again
/// under a new serial, so the ports may be open under any of the serials their openings could
/// have had: each of those is sent the play note, with the serial as its time.
fn started_with_the_keyboard(
    options: MidiOptions,
) -> Option<(Listening, Receiver<MidiMessage>, Keyboard, u32)> {
    let (keyboard, ports, _) = the_one_keyboard()?;
    let (listening, rx, before) = started(options);
    if added(&before) != [keyboard.clone()] {
        println!("left out: the port did not open (another program may hold it)");
        return None;
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(2)),
        Ok(MidiMessage::Outputs(Vec::new()))
    );
    for serial in 1..=ports * crate::openings::OPEN_TRIES {
        send_key(&listening, serial, u64::from(serial), PLAY);
    }
    let mut keys = None;
    for answer in 0..ports {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(MidiMessage::Event {
                keyboard: k,
                event,
                t_us,
                ..
            }) => {
                assert_eq!((k, event), (keyboard.id.clone(), PLAY));
                let serial = u32::try_from(t_us).expect("a serial");
                assert_eq!(keys.replace(serial), None, "one key port");
            }
            Ok(MidiMessage::Button {
                keyboard: k,
                button,
            }) => {
                assert_eq!((k, button), (keyboard.id.clone(), crate::Button::Play));
            }
            other => panic!("answer {answer} of {ports}: {other:?}"),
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

#[test]
fn what_windows_says_of_its_devices_is_told_after_ready_and_only_when_there_is_something() {
    let _one = one_at_a_time();
    within(Duration::from_secs(60), || {
        let (listening, rx, before) = started_telling(MidiOptions::default(), |_| true);
        let added = added(&before);
        // The first reading is LOOK_AFTER after the start, on a thread of its own.
        let until = Instant::now() + LOOK_AFTER + Duration::from_secs(5);
        let mut told = None;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(MidiMessage::Trouble(list)) => told = Some(list),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        drop(listening);
        let ports = ports_here();
        let heard: Vec<&str> = (ports.iter())
            .filter(|p| added.iter().any(|k| k.name == p.name))
            .filter_map(|p| p.device.as_deref())
            .collect();
        let pc = super::super::look::look();
        let said = troubles(&pc, &[], &heard);
        println!("keyboards: {added:?}\ntold: {told:?}\nWindows says: {said:?}");
        // A port that another program holds may not open here: only that may be told besides.
        let told: Vec<Trouble> = (told.unwrap_or_default().into_iter())
            .filter(|t| !matches!(t, Trouble::CannotOpen { .. }))
            .collect();
        assert_eq!(told, said);
        assert_eq!(handlers_let_go(), 0);
    });
}

/// The port of `MELOET_MIDI_HOLD` (a port's id) opened in a process of its own, for
/// [`a_keyboard_another_program_holds`]: prints `held` once it is open (`not held` if it does
/// not open) and keeps it open until its stdin ends.
#[test]
#[ignore = "only as the second process of a_keyboard_another_program_holds"]
fn holds_a_port_until_stdin_ends() {
    use std::io::{Read, Write};
    let Ok(id) = std::env::var("MELOET_MIDI_HOLD") else {
        return;
    };
    let _apartment = Apartment::enter_kept().expect("COM");
    let (tx, rx) = mpsc::channel();
    let inbox = Arc::new(Inbox {
        tx,
        gate: Gate::default(),
    });
    let _operation = winrt::open(&id, 1, &inbox).expect("the opening is asked for");
    let port = match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Msg::Opened { port, .. }) => port.and_then(OpenPort::into_port),
        _ => None,
    };
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{}", if port.is_some() { "held" } else { "not held" });
    let _ = out.flush();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    if let Some(port) = port {
        let _ = port.Close();
    }
}

/// With exactly one keyboard plugged in: its key port is opened by another process first. With
/// Windows MIDI Services running, meloet opens it too and tells nothing; without it (Windows
/// lets one program at a time open a port), the keyboard is not there and the trouble told is
/// that it could not be opened, perhaps held by another program.
#[test]
#[ignore = "opens a real keyboard from a second process: run by hand with one keyboard plugged in"]
fn a_keyboard_another_program_holds() {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let _one = one_at_a_time();
    let Some((keyboard, _, keys)) = the_one_keyboard() else {
        return;
    };
    let mut holder = Command::new(std::env::current_exe().expect("this test's program"))
        .args([
            "--ignored",
            "--exact",
            "windows::input::tests::holds_a_port_until_stdin_ends",
            "--nocapture",
        ])
        .env("MELOET_MIDI_HOLD", &keys)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the second process starts");
    let lines = std::io::BufReader::new(holder.stdout.take().expect("its output"));
    let (said_tx, said) = mpsc::channel();
    thread::spawn(move || {
        for line in lines.lines().map_while(Result::ok) {
            let _ = said_tx.send(line);
        }
    });
    let held = loop {
        match said.recv_timeout(Duration::from_secs(20)).as_deref() {
            Ok("held") => break true,
            Ok("not held") => break false,
            Ok(_) => continue,
            Err(e) => panic!("the second process said nothing: {e:?}"),
        }
    };
    assert!(held, "the second process could not open {keyboard:?}");
    let (listening, rx, before) = started_telling(MidiOptions::default(), |_| true);
    let added = added(&before);
    let until = Instant::now() + LOOK_AFTER + Duration::from_secs(5);
    let mut told = Vec::new();
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(MidiMessage::Trouble(list)) => told = list,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    drop(listening);
    drop(holder.stdin.take());
    let _ = holder.wait();
    let one_program = super::super::look::look().one_program;
    println!("one program at a time: {one_program}\nadded: {added:?}\ntold: {told:?}");
    let cannot_open = Trouble::CannotOpen {
        keyboard: keyboard.name.clone(),
        one_program: true,
    };
    if one_program {
        assert_eq!(added, []);
        assert!(told.contains(&cannot_open), "{told:?}");
    } else {
        assert_eq!(added, [keyboard]);
        assert!(
            !told.iter().any(|t| matches!(t, Trouble::CannotOpen { .. })),
            "{told:?}"
        );
    }
}
