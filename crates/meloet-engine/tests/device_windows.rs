//! Tests of the WASAPI output and input. Those that need a real output are ignored: run them
//! with `-- --ignored`. The inputs are opened at the output's rate and only listened to.
//!
//! The endpoint is `MELOET_TEST_OUTPUT` (an `IMMDevice::GetId`) or else the default output.
//! They play digital zero only: no instrument, no click, no test tone; the keys they press
//! reach no instrument. `MELOET_TEST_FRAMES` is the buffer asked for (256),
//! `MELOET_TEST_SECONDS` how long the silent run lasts (2), `MELOET_TEST_ROUNDS` how often the
//! output is opened and closed (20).
//!
//! `recorded_keys_stand_where_the_devices_clock_says_the_listener_was` measures the error of
//! recorded positions against the device's own clock for `MELOET_TEST_SECONDS` (10 there) and
//! prints its spread; a clean number needs a quiet PC.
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
    AudioInput, AudioOutput, DeviceReading, Engine, EngineCommand, EngineConfig, EngineHandle,
    InputBlock, InputTarget, Instrument, InstrumentEvent, MidiIn, OutputTarget, ProbeHeard,
    ProbeVerdict, Recorded, RunningOutput, TrackSet, TransportClock, judge_probes, monotonic_us,
    probe_wave,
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

/// The capture endpoints that are there, by `IMMDevice::GetId`, with the rate of their mix
/// format; the default one first.
fn inputs() -> Vec<(InputTarget, u32)> {
    let host = cpal::host_from_id(cpal::HostId::Wasapi).expect("the WASAPI host");
    let default = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.id().to_owned());
    let mut found: Vec<(InputTarget, u32)> = (host.input_devices().expect("the inputs"))
        .filter_map(|device| {
            let node_name = device.id().ok()?.id().to_owned();
            let own_rate = device
                .default_input_config()
                .map(|c| c.sample_rate())
                .unwrap_or_default();
            let target = InputTarget {
                node_name,
                sink_monitor: false,
            };
            Some((target, own_rate))
        })
        .collect();
    found.sort_by_key(|(target, _)| Some(&target.node_name) != default.as_ref());
    found
}

/// Every input of the PC at the output's rate, whatever rate the input runs at. Nothing is
/// played and nothing is kept; the PC shows for a moment that the microphone is in use. The
/// loopback of an output is not opened on Windows.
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
    let nowhere = InputTarget {
        node_name: "{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}".to_owned(),
        sink_monitor: false,
    };
    assert!(AudioInput::open(&nowhere, rate, 256).is_err());

    let inputs = inputs();
    if inputs.is_empty() {
        eprintln!("this PC has no input");
    }
    for (input, own_rate) in inputs {
        let mut stream = AudioInput::open(&input, rate, 256).unwrap_or_else(|e| {
            panic!("{input:?} (its mix format at {own_rate} Hz) does not open at {rate} Hz: {e}")
        });
        assert_eq!(stream.sample_rate(), rate);
        let in_meters = stream.meters().clone();
        let mut record = stream.take_record().expect("the record ring");
        in_meters.set_recording(true);
        let (began, first) = (Instant::now(), in_meters.frames());
        sleep(Duration::from_millis(1_500));
        let per_second =
            (in_meters.frames() - first) as f64 / began.elapsed().as_secs_f64() / f64::from(rate);
        let mut into = vec![0.0f32; 8 * 8_192];
        let (mut blocks, mut frames, mut dropped) = (0u32, 0u64, 0u32);
        while let Some(block) = record.pop(&mut into) {
            blocks += 1;
            frames += u64::from(block.frames);
            dropped += u32::from(block.dropped);
        }
        eprintln!(
            "{input:?}: {} channels at {} Hz (its mix format at {own_rate} Hz), {} frames a \
             block (the output runs {}), the PC says in {} us and out {} us, {blocks} blocks of \
             {frames} frames in 1.5 s, {dropped} dropped, {} xruns",
            stream.channels(),
            stream.sample_rate(),
            in_meters.last_frames(),
            meters.last_frames(),
            in_meters.delay_us(),
            meters.out_delay_us(),
            in_meters.xruns(),
        );
        assert!(frames > u64::from(rate), "the input ran");
        assert!(
            (per_second - 1.0).abs() < 0.03,
            "the frames come at the output's rate, not the input's own: {per_second:.3} of it"
        );
        assert_eq!(dropped, 0);
        assert!(!in_meters.stream_lost());
        stream.close();
    }
    drop(running);
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// What the device's clock said at every block of a run, as it was read.
struct Readings {
    all: Vec<DeviceReading>,
    /// For each reading, the frame the engine's clock gave for its instant when it was taken
    /// (the clock keeps a few seconds only).
    engine: Vec<Option<f64>>,
    rate: f64,
}

impl Readings {
    /// Takes the newest reading when it is one not seen yet and the device's clock has moved
    /// since the last one (it stands still before the first frames play).
    fn take(&mut self, running: &RunningOutput, clock: &TransportClock) {
        if let Some(reading) = running.device_reading()
            && (self.all.last())
                .is_none_or(|last| last.at_us < reading.at_us && last.frame < reading.frame)
        {
            let age_us = monotonic_us() as f64 - reading.at_us;
            assert!(
                (-1.0..1e6).contains(&age_us),
                "the device's times are on meloet's clock: read {age_us} us ago"
            );
            self.all.push(reading);
            self.engine.push(clock.frame_at(reading.at_us));
        }
    }

    /// The frame of the stream the device played at `t_us`: the middle one of what the
    /// readings within 150 ms say, each counting frames from its own. A single reading is a
    /// little early or late; the device's clock itself runs evenly. `None` with fewer than
    /// eight readings around.
    fn frame_at(&self, t_us: f64) -> Option<f64> {
        let mut said: Vec<f64> = (self.all.iter())
            .filter(|r| (r.at_us - t_us).abs() <= 150_000.0)
            .map(|r| r.frame + (t_us - r.at_us) * self.rate / 1e6)
            .collect();
        if said.len() < 8 {
            return None;
        }
        said.sort_unstable_by(f64::total_cmp);
        Some(said[said.len() / 2])
    }
}

/// (median, the 95th of a hundred, the largest) of the sizes of `values`, and their mean
/// with its sign.
fn spread(values: &[f64]) -> (f64, f64, f64, f64) {
    let mut sizes: Vec<f64> = values.iter().map(|v| v.abs()).collect();
    sizes.sort_unstable_by(f64::total_cmp);
    let at = |share: f64| sizes[((sizes.len() - 1) as f64 * share).round() as usize];
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    (at(0.5), at(0.95), at(1.0), mean)
}

/// The error of recorded positions on a real output, against the device's own clock
/// (`IAudioClock`, read raw at every block): a key played at an instant is recorded at the
/// song position whose frame the device was playing through the speakers at that instant.
/// The keys are made up (their instants are read from meloet's clock, as the MIDI thread
/// reads them) and reach no instrument; the song is empty and the metronome is off, so
/// digital zero plays. What this cannot see: what the device adds after its clock, and how
/// long a key takes from the finger to the MIDI thread.
#[test]
#[ignore = "needs a WASAPI output"]
fn recorded_keys_stand_where_the_devices_clock_says_the_listener_was() {
    let target = target();
    let asked = number("MELOET_TEST_FRAMES", 256);
    let seconds = u64::from(number("MELOET_TEST_SECONDS", 10).max(3));
    let mut parts = Engine::new(EngineConfig::default());
    let meters = parts.handle.meters().clone();
    let clock = parts.handle.clock().clone();
    let running = AudioOutput::open(&target, asked, parts.engine).expect("output opens");
    let rate = f64::from(running.sample_rate());
    let map = common::flat_map(12_000, 4, 4);
    assert!(parts.handle.set_tempo_map(map).is_ok());
    let mut readings = Readings {
        all: Vec::new(),
        engine: Vec::new(),
        rate,
    };
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_millis(700) {
        readings.take(&running, &clock);
        sleep(Duration::from_micros(300));
    }
    let (xruns_before, late_before) = (meters.xruns(), meters.late_callbacks());
    let record = EngineCommand::Record {
        from: 0,
        count_in_beats: 0,
        muted: TrackSet::default(),
    };
    assert!(parts.handle.send(record).is_ok());
    let from_us = monotonic_us() as f64;

    let mut rolling = None;
    let mut keys: Vec<(u64, f64)> = Vec::new();
    let mut take = |handle: &mut EngineHandle| {
        while let Some(recorded) = handle.pop_recorded() {
            match recorded {
                Recorded::Rolling { frame, tick } => rolling = Some((frame, tick)),
                Recorded::Event { t_us, tick, .. } => keys.push((t_us, tick)),
                _ => {}
            }
        }
    };
    let began = Instant::now();
    let (mut next_key, mut sent, mut down) = (Duration::from_millis(300), 0u32, false);
    while began.elapsed() < Duration::from_secs(seconds) {
        readings.take(&running, &clock);
        take(&mut parts.handle);
        if began.elapsed() >= next_key {
            down = !down;
            key(&mut parts.midi_in, 60, down);
            sent += 1;
            // No two keys the same way into a block: 37 ms and a part of 7 ms more.
            let more = u64::from(sent.wrapping_mul(2_654_435_761) >> 8) % 7_000;
            next_key += Duration::from_micros(37_000 + more);
        }
        sleep(Duration::from_micros(300));
    }
    let until_us = monotonic_us() as f64;
    // The readings after the last key, and its record.
    let tail = Instant::now();
    while tail.elapsed() < Duration::from_millis(300) {
        readings.take(&running, &clock);
        take(&mut parts.handle);
        sleep(Duration::from_micros(300));
    }
    let xruns = meters.xruns() - xruns_before;
    let late = meters.late_callbacks() - late_before;
    let frames = meters.last_frames();
    let said = running.stream_latency_us();
    let out_delay_us = meters.out_delay_us();
    assert_eq!(meters.take_master_peak(), [0.0, 0.0], "digital zero only");
    assert!(running.close().is_some(), "the engine comes back");

    let (roll_frame, roll_tick) = rolling.expect("the recording rolled");
    let frame_us = 1e6 / rate;
    // The readings since the recording began: the first one or two of a stream stand up to a
    // period off the line of the later ones.
    let counted =
        || (readings.all.iter().zip(&readings.engine)).filter(|(r, _)| r.at_us >= from_us);
    // One reading against the middle of those around it: how even the readings are.
    let own: Vec<f64> = counted()
        .filter_map(|(r, _)| Some((r.frame - readings.frame_at(r.at_us)?) * frame_us))
        .collect();
    // The engine's frame at a reading's instant against the device's.
    let blocks: Vec<f64> = counted()
        .filter_map(|(r, engine)| Some(((*engine)? - readings.frame_at(r.at_us)?) * frame_us))
        .collect();
    // How fast the device's clock runs against meloet's, over the recording.
    let (early, late_us) = (from_us + 500_000.0, until_us - 500_000.0);
    let ppm = match (readings.frame_at(early), readings.frame_at(late_us)) {
        (Some(a), Some(b)) => ((b - a) / (late_us - early) * 1e6 / rate - 1.0) * 1e6,
        _ => f64::NAN,
    };
    // At 120 a second holds two quarter notes.
    let ticks_per_s = 2.0 * meloet_model::TICKS_PER_QUARTER as f64;
    let errors: Vec<f64> = (keys.iter())
        .filter_map(|(t_us, tick)| {
            let device = readings.frame_at(*t_us as f64)?;
            let expected = roll_tick + (device - roll_frame as f64) * ticks_per_s / rate;
            Some(tick - expected)
        })
        .collect();
    let ms = |ticks: f64| ticks / ticks_per_s * 1e3;
    eprintln!(
        "target {} | rate {rate} Hz | asked {asked}, running {frames} frames | {seconds} s | \
         xruns {xruns} | late blocks {late} | the stream's latency as Windows says it {said:?} us \
         | out delay {out_delay_us} us | {} readings of the device's clock, which runs \
         {ppm:+.1} ppm against meloet's",
        target.node_name,
        readings.all.len(),
    );
    assert!(
        own.len() > 100 && blocks.len() > 100,
        "the device's clock was read"
    );
    let (median, p95, max, mean) = spread(&own);
    eprintln!(
        "a reading against the middle of those around it, us: median {median:.1} | p95 \
         {p95:.1} | max {max:.1} | mean {mean:+.1}"
    );
    let (median, p95, max, mean) = spread(&blocks);
    eprintln!(
        "the engine's frame at an instant against the device's, us (+: the engine says later \
         in the stream): median {median:.1} | p95 {p95:.1} | max {max:.1} | mean {mean:+.1}"
    );
    assert_eq!(keys.len(), sent as usize, "every key was recorded");
    assert!(
        errors.len() + 8 > keys.len(),
        "the keys have readings around"
    );
    let (median, p95, max, mean) = spread(&errors);
    eprintln!(
        "{} recorded keys against the device's clock, ticks at 120 (+: recorded late): median \
         {median:.3} | p95 {p95:.3} | max {max:.3} | mean {mean:+.3}",
        errors.len()
    );
    eprintln!(
        "the same in ms: median {:.3} | p95 {:.3} | max {:.3} | mean {:+.3}",
        ms(median),
        ms(p95),
        ms(max),
        ms(mean)
    );
    if xruns == 0 {
        // A period of 128 frames is 2.7 ms: an error of a period would show here.
        assert!(ms(p95) < 0.5, "p95 {} ms", ms(p95));
        assert!(ms(max) < 1.5, "max {} ms", ms(max));
    } else {
        eprintln!("the output had underruns: the numbers hold the breaks, nothing is asserted");
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// 「遅れを測る」 on the real output and the PC's default input, its click replaced by
/// digital zero (`Engine::silence_probe`): five clicks are sent and told, the input is kept
/// as the measurement keeps it, and nothing comes back, which is the right answer. Nothing
/// is heard and nothing is kept; the PC shows for a moment that the microphone is in use.
#[test]
#[ignore = "needs a WASAPI output"]
fn the_latency_measurement_runs_its_way_in_silence_and_hears_nothing() {
    let target = target();
    let mut parts = Engine::new(EngineConfig::default());
    parts.engine.silence_probe();
    let meters = parts.handle.meters().clone();
    let clock = parts.handle.clock().clone();
    let running = AudioOutput::open(&target, 256, parts.engine).expect("output opens");
    let rate = running.sample_rate();

    let Some((input, own_rate)) = inputs().into_iter().next() else {
        eprintln!("this PC has no input");
        return;
    };
    let mut stream = AudioInput::open(&input, rate, 256).unwrap_or_else(|e| {
        panic!("{input:?} (its mix format at {own_rate} Hz) does not open at {rate} Hz: {e}")
    });
    let in_meters = stream.meters().clone();
    let channels = usize::from(stream.channels());
    let mut record = stream.take_record().expect("the record ring");
    let opened = Instant::now();
    while in_meters.frames() < u64::from(rate) / 2 {
        assert!(opened.elapsed() < Duration::from_secs(5), "the input runs");
        sleep(Duration::from_millis(5));
    }

    in_meters.set_recording(true);
    let mut blocks: Vec<InputBlock> = Vec::new();
    let mut heard: Vec<f32> = Vec::new();
    let mut into = vec![0.0f32; channels * 8_192];
    let mut sent = Vec::new();
    for _ in 0..5 {
        assert!(parts.handle.send(EngineCommand::Probe).is_ok());
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            while let Some(block) = record.pop(&mut into) {
                assert!(!block.dropped, "the ring ran full");
                let samples = &into[..channels * block.frames as usize];
                heard.extend(samples.chunks(channels).map(|f| f[0]));
                blocks.push(block);
            }
            sent.extend(std::iter::from_fn(|| parts.handle.pop_probe()));
            sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(sent.len(), 5, "every click was sent and told");
    assert_eq!(meters.take_master_peak(), [0.0, 0.0], "digital zero only");
    let first_frame = blocks.first().expect("input came").first_frame;

    // What the input's times say, against meloet's clock and against the frames counted.
    let frame_us = 1e6 / f64::from(rate);
    let before_callback: Vec<f64> = (blocks.iter())
        .map(|b| b.callback_us as f64 - b.first_frame_us(rate))
        .collect();
    let (b0, bn) = (blocks[0], blocks[blocks.len() - 1]);
    let by_times = bn.first_frame_us(rate) - b0.first_frame_us(rate);
    let by_frames = (bn.first_frame - b0.first_frame) as f64 * frame_us;
    let steps: Vec<f64> = (blocks.windows(2))
        .map(|w| {
            let frames = (w[1].first_frame - w[0].first_frame) as f64;
            w[1].first_frame_us(rate) - w[0].first_frame_us(rate) - frames * frame_us
        })
        .collect();
    let now = monotonic_us() as f64;
    let (lag, lag95, lag_max, _) = spread(&before_callback);
    let (step, step95, step_max, _) = spread(&steps);
    eprintln!(
        "{input:?}: {channels} channels at {rate} Hz, {} blocks of {} frames | a block's first \
         frame before its callback, us: median {lag:.0} | p95 {lag95:.0} | max {lag_max:.0} | \
         the last block's time is {:.1} ms before now | a block's time against the frames \
         counted from the one before, us: median {step:.1} | p95 {step95:.1} | max \
         {step_max:.1} | over the run the times move {:+.1} us against the frames | {} xruns",
        blocks.len(),
        in_meters.last_frames(),
        (now - bn.first_frame_us(rate)) / 1e3,
        by_times - by_frames,
        in_meters.xruns(),
    );
    assert!(
        (0.0..1e6).contains(&(now - bn.first_frame_us(rate))),
        "the input's times are on meloet's clock"
    );
    assert!(lag_max < 1e6 && before_callback.iter().all(|us| *us >= -1_000.0));

    let wave = probe_wave(rate);
    let all = ProbeHeard {
        blocks: &blocks,
        first_frame,
        heard: &heard,
        sample_rate: rate,
    };
    let out_delay_us = f64::from(meters.out_delay_us());
    let answers: Vec<Option<f64>> = (sent.iter())
        .map(|probe| {
            let left_us = clock.time_of_frame(probe.frame as f64).expect("the clock");
            assert!(
                left_us > b0.first_frame_us(rate) && left_us < now,
                "a click's time"
            );
            all.way_round(&wave, left_us, out_delay_us)
                .map(|(us, _)| us)
        })
        .collect();
    eprintln!("the clicks' answers: {answers:?}");
    assert_eq!(
        judge_probes(&answers, rate),
        ProbeVerdict::TooQuiet,
        "a click of digital zero does not come back: {answers:?}"
    );
    assert!(!in_meters.stream_lost());
    stream.close();
    assert!(running.close().is_some(), "the engine comes back");
    assert_eq!(common::audio_block_counts(), (0, 0));
}

/// What Windows says of an ordinary shared stream (`IAudioClient::Initialize`, the way
/// meloet's output takes without IAudioClient3): its `GetStreamLatency`, and how far the
/// device's position stands behind what was written at each wake. Written with WASAPI alone,
/// apart from meloet's output; it plays one second of digital zero and prints.
#[test]
#[ignore = "needs a WASAPI output"]
fn what_windows_says_of_an_ordinary_shared_stream() {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        IAudioClient, IAudioClock, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::core::PCWSTR;

    let endpoint: Vec<u16> = target().node_name.encode_utf16().chain([0]).collect();
    // SAFETY: plain COM calls on this thread, which joins the multithreaded apartment for the
    // rest of its life; the format is freed once; the buffers GetBuffer gives are released
    // at once, as silence; the event outlives the stream's use of it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).expect("the endpoints");
        let device = enumerator
            .GetDevice(PCWSTR(endpoint.as_ptr()))
            .expect("the endpoint");
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).expect("a client");
        let format = client.GetMixFormat().expect("the mix format");
        let rate = f64::from((*format).nSamplesPerSec);
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, format, None)
            .expect("an ordinary shared stream");
        CoTaskMemFree(Some(format as *const _));
        let mut period_hns = 0i64;
        client
            .GetDevicePeriod(Some(&mut period_hns), None)
            .expect("the period");
        let latency_hns = client.GetStreamLatency().expect("the latency");
        let buffer = client.GetBufferSize().expect("the buffer");
        let event = CreateEventW(None, false, false, None).expect("an event");
        client.SetEventHandle(event).expect("the event is taken");
        let render: IAudioRenderClient = client.GetService().expect("the render client");
        let clock: IAudioClock = client.GetService().expect("the clock");
        let frequency = clock.GetFrequency().expect("the frequency") as f64;
        let silent = AUDCLNT_BUFFERFLAGS_SILENT.0 as u32;
        let period = (period_hns as f64 * rate / 1e7).round() as u32;
        let first = period.min(buffer);
        render.GetBuffer(first).expect("room");
        render.ReleaseBuffer(first, silent).expect("silence");
        let mut written = u64::from(first);
        client.Start().expect("the stream starts");
        let mut behind_ms = Vec::new();
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(1) {
            if WaitForSingleObject(event, 200) != WAIT_OBJECT_0 {
                continue;
            }
            let room = buffer - client.GetCurrentPadding().expect("the padding");
            let (mut position, mut qpc) = (0u64, 0u64);
            if clock.GetPosition(&mut position, Some(&mut qpc)).is_ok() && position > 0 {
                // The position moved on to now, at the stream's rate.
                let since_us = monotonic_us() as f64 - qpc as f64 / 10.0;
                let played = position as f64 / frequency * rate + since_us * rate / 1e6;
                behind_ms.push((written as f64 - played) / rate * 1e3);
            }
            if room > 0 {
                render.GetBuffer(room).expect("room");
                render.ReleaseBuffer(room, silent).expect("silence");
                written += u64::from(room);
            }
        }
        client.Stop().expect("the stream stops");
        drop((render, clock, client));
        let _ = CloseHandle(event);
        let (median, p95, max, _) = spread(&behind_ms[behind_ms.len() / 4..]);
        eprintln!(
            "an ordinary shared stream at {rate} Hz: period {:.2} ms ({period} frames), a \
             buffer of {buffer} frames, GetStreamLatency {:.2} ms | at a wake the device's \
             position is behind what was written, ms: median {median:.2} | p95 {p95:.2} | max \
             {max:.2} ({} wakes)",
            period_hns as f64 / 1e4,
            latency_hns as f64 / 1e4,
            behind_ms.len(),
        );
        assert!(behind_ms.len() > 20, "the stream ran");
    }
}
