//! Tests of the WASAPI output. Those that need a real output are ignored: run them with
//! `-- --ignored`.
//!
//! The endpoint is `MELOET_TEST_OUTPUT` (an `IMMDevice::GetId`) or else the default output.
//! They play digital zero only: no instrument, no click, no test tone; the keys they press
//! reach no instrument. `MELOET_TEST_FRAMES` is the buffer asked for (256),
//! `MELOET_TEST_SECONDS` how long the silent run lasts (2), `MELOET_TEST_ROUNDS` how often the
//! output is opened and closed (20).
//!
//! For measurements the silent run can carry work: `MELOET_TEST_LOAD` is the share of each
//! block, in thousandths, that eight tracks burn together and give digital zero for (0),
//! `MELOET_TEST_WORKERS` the render workers beside the output's thread (0), and
//! `MELOET_TEST_WORKER_PRIORITY` theirs: `normal`, or else the audio thread's (MMCSS).

#![cfg(windows)]
#![allow(
    clippy::disallowed_methods,
    reason = "the test thread is the control side; it may sleep"
)]

mod common;

use std::thread::sleep;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    AudioInput, AudioOutput, Engine, EngineConfig, InputTarget, Instrument, InstrumentEvent,
    MidiIn, OutputTarget, monotonic_us,
};

fn target() -> OutputTarget {
    if let Ok(node_name) = std::env::var("MELOET_TEST_OUTPUT") {
        return OutputTarget { node_name };
    }
    let host = cpal::host_from_id(cpal::HostId::Wasapi).expect("the WASAPI host");
    let device = host
        .default_output_device()
        .expect("a default output; or set MELOET_TEST_OUTPUT");
    let id = device.id().expect("the output's id");
    OutputTarget {
        node_name: id.id().to_owned(),
    }
}

fn number(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Burns `work` of each block and gives digital zero.
struct Busy {
    work: Duration,
}

impl Instrument for Busy {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let began = Instant::now();
        while began.elapsed() < self.work {
            std::hint::spin_loop();
        }
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}

fn key(midi_in: &mut rtrb::Producer<MidiIn>, note: u8, on: bool) {
    let event = if on {
        InstrumentEvent::NoteOn { note, velocity: 50 }
    } else {
        InstrumentEvent::NoteOff { note }
    };
    midi_in
        .push(MidiIn {
            event,
            t_us: monotonic_us(),
            source: 0,
        })
        .expect("midi ring has room");
}

/// The processor time of this process so far, in microseconds.
fn process_cpu_us() -> u64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the pseudo handle of this process, and four live FILETIMEs the call writes.
    unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }
        .expect("the process times");
    let us = |t: &FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) / 10;
    us(&times[2]) + us(&times[3])
}

fn handle_count() -> u32 {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
    let mut count = 0;
    // SAFETY: the pseudo handle of this process, and a live u32 the call writes.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("the handle count");
    count
}

/// Runs with or without an output, as on CI: either way the open fails and must hand the
/// engine back.
#[test]
fn unknown_output_gives_the_engine_back() {
    let parts = Engine::new(EngineConfig::default());
    let target = OutputTarget {
        node_name: "{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}".to_owned(),
    };
    let Err(error) = AudioOutput::open(&target, 256, parts.engine) else {
        panic!("an endpoint that does not exist cannot be opened");
    };
    assert!(error.engine.is_some(), "{error}");
}

#[test]
#[ignore = "needs a WASAPI output"]
fn real_output_runs_silent_without_touching_the_allocator() {
    let target = target();
    let asked = number("MELOET_TEST_FRAMES", 256);
    let seconds = number("MELOET_TEST_SECONDS", 2).max(2);
    let load = number("MELOET_TEST_LOAD", 0).min(1_000);
    let workers = number("MELOET_TEST_WORKERS", 0) as usize;
    let worker_priority = match std::env::var("MELOET_TEST_WORKER_PRIORITY").as_deref() {
        Ok("normal") => CrewPriority::Normal,
        _ => CrewPriority::RealTime,
    };
    let mut parts = Engine::new(EngineConfig {
        workers,
        worker_priority,
        ..EngineConfig::default()
    });
    let meters = parts.handle.meters().clone();

    let cpu_before = process_cpu_us();
    let began = Instant::now();
    let running = AudioOutput::open(&target, asked, parts.engine).expect("output opens");
    sleep(Duration::from_millis(500));
    if load > 0 {
        let block_us =
            u64::from(meters.last_frames()) * 1_000_000 / u64::from(running.sample_rate());
        let work = Duration::from_micros(block_us * u64::from(load) / 1_000 / 8);
        for track in 0..8 {
            assert!(
                parts
                    .handle
                    .swap_instrument(track, Box::new(Busy { work }))
                    .is_ok()
            );
        }
    }
    for note in [60u8, 64, 67] {
        key(&mut parts.midi_in, note, true);
        sleep(Duration::from_millis(250));
        key(&mut parts.midi_in, note, false);
    }
    let mut most_threads = 0;
    while began.elapsed() < Duration::from_secs(u64::from(seconds)) {
        most_threads = most_threads.max(meters.crew_threads());
        sleep(Duration::from_millis(10));
    }
    let wall_us = began.elapsed().as_micros() as f64;
    let cpu_us = (process_cpu_us() - cpu_before) as f64;

    let frames = meters.last_frames();
    let callbacks = meters.callbacks();
    let mut delays = Vec::new();
    while let Some(record) = parts.handle.pop_latency() {
        assert!(record.callback_us >= record.key_us, "{record:?}");
        assert!(record.playback_us >= record.callback_us, "{record:?}");
        delays.push((record.playback_us - record.key_us) as f64 / 1000.0);
    }
    let rate = running.sample_rate();
    eprintln!(
        "target {} | rate {rate} Hz | asked {asked}, running {frames} frames | {:.1} s | \
         callbacks {callbacks} | late {} | xruns {} | lost {} | other errors {} | \
         load {} permille | out delay {} us | key-to-DAC ms {delays:.2?} | process CPU {:.2} %",
        target.node_name,
        wall_us / 1e6,
        meters.late_callbacks(),
        meters.xruns(),
        meters.streams_lost(),
        meters.other_errors(),
        meters.load_permille(),
        meters.out_delay_us(),
        100.0 * cpu_us / wall_us,
    );
    eprintln!(
        "workers {workers} ({worker_priority:?}) | tracks burn {load} permille | most threads on \
         a block {most_threads} | batches {} | waited for a worker {:.1} ms | blocks late for a \
         worker {} | back to the audio thread alone {}",
        meters.crew_batches(),
        meters.crew_waited_ns() as f64 / 1e6,
        meters.crew_late(),
        meters.crew_backoffs(),
    );
    assert_eq!(meters.take_master_peak(), [0.0, 0.0], "digital zero only");
    assert!(frames > 0);
    let expected = wall_us / 1e6 * f64::from(rate) / f64::from(frames);
    assert!(
        callbacks as f64 > expected * 0.7,
        "{callbacks} callbacks, about {expected:.0} expected"
    );
    assert_eq!(delays.len(), 3);
    assert!(delays.iter().all(|ms| *ms < 200.0), "{delays:?}");
    assert_eq!(meters.streams_lost(), 0);

    assert!(running.close().is_some(), "the engine comes back");
    assert_eq!(
        common::audio_block_counts(),
        (0, 0),
        "(allocations, frees) inside audio blocks"
    );
}

/// Each round opens the output, waits for its blocks, and closes it: the engine comes back,
/// no block runs after the close, and the process keeps no handle of a round.
#[test]
#[ignore = "needs a WASAPI output"]
fn the_output_opens_and_closes_many_times() {
    let target = target();
    let rounds = number("MELOET_TEST_ROUNDS", 20).max(2);
    let parts = Engine::new(EngineConfig::default());
    let meters = parts.handle.meters().clone();
    let mut engine = Some(parts.engine);
    let mut handles_after_first = 0;
    let began = Instant::now();
    for round in 0..rounds {
        let running = AudioOutput::open(&target, 256, engine.take().expect("the engine"))
            .unwrap_or_else(|e| panic!("round {round}: {e}"));
        let before = meters.callbacks();
        let deadline = Instant::now() + Duration::from_secs(2);
        while meters.callbacks() < before + 3 {
            assert!(Instant::now() < deadline, "round {round}: no blocks");
            sleep(Duration::from_millis(1));
        }
        engine = running.close();
        assert!(engine.is_some(), "round {round}: the engine comes back");
        let stopped_at = meters.callbacks();
        sleep(Duration::from_millis(3));
        assert_eq!(
            meters.callbacks(),
            stopped_at,
            "round {round}: no block after the close"
        );
        if round == 0 {
            handles_after_first = handle_count();
        }
    }
    let handles = handle_count();
    eprintln!(
        "{rounds} rounds in {:.1} s | handles after the first {handles_after_first}, at the end \
         {handles} | xruns {} | lost {} | other errors {}",
        began.elapsed().as_secs_f64(),
        meters.xruns(),
        meters.streams_lost(),
        meters.other_errors(),
    );
    assert!(
        handles <= handles_after_first + 16,
        "{handles} handles at the end, {handles_after_first} after the first round"
    );
    assert_eq!(meters.streams_lost(), 0);
    assert_eq!(meters.take_master_peak(), [0.0, 0.0], "digital zero only");
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// The PC's default input, if it has one, at the output's rate. Nothing is played and nothing
/// is kept; the PC shows for a moment that the microphone is in use. The loopback of an
/// output is not opened on Windows.
#[test]
#[ignore = "needs a WASAPI output"]
fn the_real_input_opens_runs_and_closes_without_touching_the_allocator() {
    let target = target();
    let parts = Engine::new(EngineConfig::default());
    let meters = parts.handle.meters().clone();
    let running = AudioOutput::open(&target, 256, parts.engine).expect("output opens");
    let rate = running.sample_rate();

    let loopback = InputTarget {
        node_name: target.node_name.clone(),
        sink_monitor: true,
    };
    assert!(AudioInput::open(&loopback, rate, 256).is_err());

    let host = cpal::host_from_id(cpal::HostId::Wasapi).expect("the WASAPI host");
    let Some(device) = host.default_input_device() else {
        eprintln!("this PC has no input");
        return;
    };
    let own_rate = device
        .default_input_config()
        .map(|c| c.sample_rate())
        .unwrap_or_default();
    let input = InputTarget {
        node_name: device.id().expect("the input's id").id().to_owned(),
        sink_monitor: false,
    };
    let mut stream = match AudioInput::open(&input, rate, 256) {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("{input:?} does not open at {rate} Hz (it runs at {own_rate} Hz): {e}");
            assert_ne!(own_rate, rate, "an input at the output's rate opens");
            return;
        }
    };
    let in_meters = stream.meters().clone();
    let mut record = stream.take_record().expect("the record ring");
    in_meters.set_recording(true);
    sleep(Duration::from_millis(1_500));
    let mut into = vec![0.0f32; 8 * 8_192];
    let (mut blocks, mut frames, mut dropped) = (0u32, 0u64, 0u32);
    while let Some(block) = record.pop(&mut into) {
        blocks += 1;
        frames += u64::from(block.frames);
        dropped += u32::from(block.dropped);
    }
    eprintln!(
        "{input:?}: {} channels at {} Hz, {} frames a block (the output runs {}), the PC says in \
         {} us and out {} us, {blocks} blocks of {frames} frames in 1.5 s, {dropped} dropped, \
         {} xruns",
        stream.channels(),
        stream.sample_rate(),
        in_meters.last_frames(),
        meters.last_frames(),
        in_meters.delay_us(),
        meters.out_delay_us(),
        in_meters.xruns(),
    );
    assert!(frames > u64::from(rate), "the input ran");
    assert_eq!(dropped, 0);
    assert!(!in_meters.stream_lost());
    stream.close();
    drop(running);
    assert_eq!(common::audio_block_counts(), (0, 0));
}
