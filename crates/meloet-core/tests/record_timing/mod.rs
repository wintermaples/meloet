//! Where a recorded key lands, measured through the real ALSA sequencer and a real PipeWire.
//!
//! A virtual keyboard (a sequencer client of its own) presses each key at the moment a beat
//! reaches the DAC, as the core's telemetry says: `sent + (beat − tick) / ticksPerUs`. The take
//! that comes out should then hold every note on its beat. The difference is what this measures.
//!
//! The take keeps whole ticks, so one note alone cannot show less than half a tick. To see
//! below that, every press is moved by a known part of a tick (`dither`, −0.5 to +0.5, spread
//! evenly), and the error is taken against `beat + dither`: the mean then shows a bias well
//! below one tick.
//!
//! Times and ticks go through the song's tempo map (`meloet_model::TempoMap`), so a run may
//! cross tempo points, ramps and meter changes: the keys are then pressed on the heads of the
//! beats the map has, and an error in ms is the map's time between the two ticks.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use meloet_core::Core;
use meloet_midi::vkeys::VirtualKeyboard;
use meloet_midi::{MidiEvent, MidiOptions, monotonic_us};
use meloet_model::{Meter, MeterChange, Tempo, TempoMap, TempoPoint, Timeline};
use meloet_protocol::{
    AppState, Command, TakeNotes, Telemetry, TimelineCommand, TimelineView, TransportCommand,
    TransportReading, TransportState,
};

pub const TICKS_PER_BEAT: f64 = meloet_model::TICKS_PER_QUARTER as f64;
/// The first beat pressed; the beats before it let the recording settle.
const FIRST_BEAT: u32 = 4;
const NOTE: u8 = 72;
/// Quiet: the placeholder sound is barely heard.
const VELOCITY: u8 = 1;

/// A virtual keyboard name no other run on this PC uses, and the MIDI options that take only it.
pub fn private_keyboard(tag: &str) -> (String, MidiOptions) {
    let name = format!("meloet-vkeys-timing-{tag}-{}", std::process::id());
    let options = MidiOptions {
        accept_virtual: true,
        only_virtual: true,
        virtual_names: vec![name.clone()],
        fail_after_events: None,
    };
    (name, options)
}

/// The settings file of a core that opens `output` at once, with the metronome on and no
/// count-in.
pub fn write_settings(dir: &std::path::Path, output: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        format!(
            r#"{{ "version": 1, "output": "{output}", "output_name": "{output}", "scale": 100, "metronome": true, "count_in_bars": 0 }}"#
        ),
    )
    .unwrap();
}

pub fn out_dir() -> PathBuf {
    std::env::var_os("MELOET_TIMING_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/measure/record-timing"),
        PathBuf::from,
    )
}

pub fn wait_for(core: &Core, what: &str, limit: Duration, done: impl Fn(&AppState) -> bool) {
    let started = Instant::now();
    loop {
        let state = core.snapshot().state;
        if done(&state) {
            return;
        }
        assert!(
            started.elapsed() < limit,
            "{what}: {:?} {:?} {:?}",
            state.status,
            state.audio,
            state.transport
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The newest telemetry reading with a position, kept by the telemetry sink.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub sent_us: f64,
    pub transport: TransportReading,
}

pub fn listen(core: &Core) -> Arc<Mutex<Option<Reading>>> {
    let latest = Arc::new(Mutex::new(None));
    let sink = latest.clone();
    core.subscribe(
        Box::new(|_| true),
        Box::new(move |bytes| {
            if let Ok(t) = Telemetry::decode(bytes)
                && let Some(transport) = t.transport
            {
                *sink.lock().unwrap() = Some(Reading {
                    sent_us: t.sent_ns as f64 / 1000.0,
                    transport,
                });
            }
            true
        }),
    );
    latest
}

/// The tempo map the core has, made again from what the screen is told.
pub fn map_of(view: &TimelineView) -> TempoMap {
    TempoMap::new(&Timeline {
        tempo: Tempo::from_bpm(view.tempo_bpm).expect("a tempo"),
        meter: Meter::new(view.meter_num, view.meter_den).expect("a meter"),
        head_ramp: view.head_ramp,
        tempo_points: (view.tempo_points.iter())
            .map(|p| TempoPoint {
                tick: p.tick,
                tempo: Tempo::from_bpm(p.tempo_bpm).expect("a tempo"),
                ramp: p.ramp,
            })
            .collect(),
        meter_changes: (view.meter_changes.iter())
            .map(|c| MeterChange {
                bar: c.bar,
                meter: Meter::new(c.meter_num, c.meter_den).expect("a meter"),
            })
            .collect(),
    })
}

#[derive(Clone, Debug)]
pub struct Run {
    pub label: String,
    /// One tempo for the whole song, set before recording. `None`: the tempo points and meter
    /// changes the song has are left as they are.
    pub bpm: Option<f64>,
    pub beats: u32,
    /// Pressed this much after the beat on purpose.
    pub late_ms: f64,
}

#[derive(Clone, Debug)]
pub struct Press {
    /// The tick of the head of the beat.
    pub beat: u64,
    /// The tick the key should land on: the beat, the dither and `late_ms`.
    pub expected_tick: f64,
    /// The map's seconds of `beat`, of `expected_tick` and of `recorded_tick`.
    pub beat_s: f64,
    pub expected_s: f64,
    pub recorded_s: Option<f64>,
    /// Ticks in one millisecond at `expected_tick`.
    pub ticks_per_ms: f64,
    /// Where the plan said the listener would be when the key was really sent.
    pub planned_at_send: f64,
    pub target_us: f64,
    /// When the virtual keyboard sent it, minus `target_us`.
    pub send_late_us: f64,
    /// From just before the send to just after it: the key was in meloet's queue by then.
    pub send_took_us: f64,
    /// Where the listener was when the key was sent, as (tick, the map's seconds): by the
    /// newest reading 2 ms before the send (2 to 19 ms old), and by the first one two blocks
    /// after it, when the block the key was stamped on is surely in the clock. The two differ
    /// only when the map from time to song position moved in between, as after an xrun.
    pub heard_around_send: [(f64, f64); 2],
    /// Where the listener was when the key was sent, by a reading taken 0.4 beat after it.
    pub heard_later: f64,
    pub recorded_tick: Option<u64>,
}

impl Press {
    /// The map moved by more than a quarter tick between the plan and the reading taken 0.4
    /// beat after the press.
    pub fn map_moved(&self) -> bool {
        (self.heard_later - self.planned_at_send).abs() > 0.25
    }

    /// Where the listener was when the key was sent, on the map the key was stamped with:
    /// of [`Press::heard_around_send`], the one nearer to where the key landed.
    pub fn heard_at_send(&self) -> (f64, f64) {
        let [before, after] = self.heard_around_send;
        match self.recorded_tick {
            Some(t) if (t as f64 - after.0).abs() < (t as f64 - before.0).abs() => after,
            _ => before,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub run: Run,
    pub actual_frames: Option<u32>,
    pub latency_ms: Option<f32>,
    pub presses: Vec<Press>,
    pub notes_in_take: usize,
}

pub struct Stats {
    pub mean: f64,
    pub p95_abs: f64,
    pub max_abs: f64,
}

pub fn stats(values: &[f64]) -> Stats {
    let mut abs: Vec<f64> = values.iter().map(|v| v.abs()).collect();
    abs.sort_by(f64::total_cmp);
    let n = abs.len().max(1);
    let p95 = abs
        .get(((n as f64 * 0.95).ceil() as usize).clamp(1, n) - 1)
        .copied()
        .unwrap_or(f64::NAN);
    Stats {
        mean: values.iter().sum::<f64>() / n as f64,
        p95_abs: p95,
        max_abs: abs.last().copied().unwrap_or(f64::NAN),
    }
}

impl Outcome {
    /// Recorded minus expected, in ticks.
    pub fn errors_ticks(&self) -> Vec<f64> {
        self.presses
            .iter()
            .filter_map(|p| p.recorded_tick.map(|t| t as f64 - p.expected_tick))
            .collect()
    }

    /// Recorded minus expected, in ms.
    pub fn errors_ms(&self) -> Vec<f64> {
        self.presses
            .iter()
            .filter_map(|p| p.recorded_s.map(|s| (s - p.expected_s) * 1000.0))
            .collect()
    }

    /// Recorded minus where the listener was at the send, in ms.
    pub fn errors_heard_ms(&self) -> Vec<f64> {
        self.presses
            .iter()
            .filter_map(|p| p.recorded_s.map(|s| (s - p.heard_at_send().1) * 1000.0))
            .collect()
    }

    pub fn moved(&self) -> usize {
        self.presses.iter().filter(|p| p.map_moved()).count()
    }

    /// How late the receiver stamped the key, in ms: recorded minus where the listener was
    /// when the send had returned. More than the rounding to whole ticks (half a tick) means
    /// the lateness came after the key was in meloet's queue.
    pub fn receiver_late_ms(&self) -> Vec<f64> {
        self.presses
            .iter()
            .filter_map(|p| {
                let s = p.recorded_s?;
                Some((s - p.heard_at_send().1) * 1000.0 - p.send_took_us / 1000.0)
            })
            .collect()
    }

    /// Presses whose two readings around the send disagree: judged on either.
    pub fn moved_at_press(&self) -> usize {
        let apart = |p: &&Press| (p.heard_around_send[0].0 - p.heard_around_send[1].0).abs();
        self.presses.iter().filter(|p| apart(p) > 0.25).count()
    }

    /// Recorded minus the beat, in ms: where the note sits against the beat line.
    pub fn offsets_from_beat_ms(&self) -> Vec<f64> {
        self.presses
            .iter()
            .filter_map(|p| p.recorded_s.map(|s| (s - p.beat_s) * 1000.0))
            .collect()
    }

    pub fn send_late_us(&self) -> Vec<f64> {
        self.presses.iter().map(|p| p.send_late_us).collect()
    }

    pub fn json(&self) -> String {
        let presses: Vec<String> = self
            .presses
            .iter()
            .map(|p| {
                format!(
                    r#"{{"beat":{},"expectedTick":{:.4},"recordedTick":{},"errorMs":{},"ticksPerMs":{:.5},"targetUs":{:.1},"sendLateUs":{:.1},"sendTookUs":{:.1},"heardAtSend":{:.4},"heardAround":[{:.4},{:.4}],"heardLater":{:.4}}}"#,
                    p.beat,
                    p.expected_tick,
                    p.recorded_tick
                        .map_or_else(|| "null".to_string(), |t| t.to_string()),
                    p.recorded_s.map_or_else(
                        || "null".to_string(),
                        |s| format!("{:.5}", (s - p.expected_s) * 1000.0)
                    ),
                    p.ticks_per_ms,
                    p.target_us,
                    p.send_late_us,
                    p.send_took_us,
                    p.heard_at_send().0,
                    p.heard_around_send[0].0,
                    p.heard_around_send[1].0,
                    p.heard_later
                )
            })
            .collect();
        format!(
            r#"{{"label":"{}","bpm":{},"beats":{},"lateMs":{},"actualFrames":{},"latencyMs":{},"notesInTake":{},"presses":[{}]}}"#,
            self.run.label,
            self.run
                .bpm
                .map_or_else(|| "null".into(), |b| b.to_string()),
            self.run.beats,
            self.run.late_ms,
            self.actual_frames
                .map_or_else(|| "null".into(), |f| f.to_string()),
            self.latency_ms
                .map_or_else(|| "null".into(), |l| format!("{l:.3}")),
            self.notes_in_take,
            presses.join(",\n")
        )
    }

    pub fn table_row(&self) -> String {
        let e = stats(&self.errors_ticks());
        let ms = stats(&self.errors_ms());
        let b = stats(&self.offsets_from_beat_ms());
        let s = stats(&self.send_late_us());
        let h = stats(&self.errors_heard_ms());
        format!(
            "| {} | {} | {} | {:.1} | {} | {:+.3} ms / {:+.3} t | {:.3} ms / {:.3} t | {:.3} ms / {:.3} t | {:+.3} ms | {:.0} µs | {} | {} | {:+.3} ms / {:.3} ms |",
            self.run.label,
            self.actual_frames.map_or("?".into(), |f| f.to_string()),
            self.run
                .bpm
                .map_or_else(|| "map".into(), |b| format!("{b:.2}")),
            self.run.late_ms,
            self.notes_in_take,
            ms.mean,
            e.mean,
            ms.p95_abs,
            e.p95_abs,
            ms.max_abs,
            e.max_abs,
            b.mean,
            s.max_abs,
            self.moved(),
            self.moved_at_press(),
            h.mean,
            h.max_abs,
        )
    }
}

pub const TABLE_HEAD: &str = "\
| run | quantum | bpm | late ms | notes | mean error | 95 % abs error | max abs error | mean from beat | max send late | map moved | moved at the press | vs heard at send: mean / max abs |
|---|---|---|---|---|---|---|---|---|---|---|---|---|";

/// Low-discrepancy dither in −0.5..0.5 ticks.
fn dither(index: u32) -> f64 {
    (f64::from(index) * 0.618_033_988_749_895).fract() - 0.5
}

pub fn reading(latest: &Mutex<Option<Reading>>) -> Option<Reading> {
    *latest.lock().unwrap()
}

/// The first reading sent after `t_us`; telemetry comes once a frame.
fn first_reading_after(latest: &Mutex<Option<Reading>>, t_us: f64) -> Reading {
    let deadline = Instant::now() + Duration::from_millis(200);
    loop {
        if let Some(r) = reading(latest).filter(|r| r.sent_us > t_us) {
            return r;
        }
        assert!(Instant::now() < deadline, "no reading after the key");
        std::thread::sleep(Duration::from_micros(500));
    }
}

/// Waits to `target_us` on CLOCK_MONOTONIC: sleeps to 2 ms before, then spins.
pub fn wait_until(target_us: f64) {
    let now = monotonic_us() as f64;
    if target_us - now > 2_000.0 {
        std::thread::sleep(Duration::from_micros((target_us - now - 2_000.0) as u64));
    }
    while (monotonic_us() as f64) < target_us {
        std::hint::spin_loop();
    }
}

/// Records one take on track 1 from the song start and reads where each key landed. The core
/// must have its output running, the metronome on, no count-in, and the keyboard `keys`.
pub fn record(
    core: &Core,
    latest: &Mutex<Option<Reading>>,
    keys: &VirtualKeyboard,
    run: Run,
) -> Outcome {
    take(core, latest, keys, run, false)
}

/// As [`record`], but the song only plays while the keys are pressed, and what was played is
/// kept afterwards (「さっきのを残す」).
pub fn play_and_keep(
    core: &Core,
    latest: &Mutex<Option<Reading>>,
    keys: &VirtualKeyboard,
    run: Run,
) -> Outcome {
    take(core, latest, keys, run, true)
}

fn take(
    core: &Core,
    latest: &Mutex<Option<Reading>>,
    keys: &VirtualKeyboard,
    run: Run,
    keep: bool,
) -> Outcome {
    let (start, moving) = if keep {
        (
            Command::Transport(TransportCommand::PlayStop),
            TransportState::Playing,
        )
    } else {
        (
            Command::Transport(TransportCommand::Record),
            TransportState::Recording,
        )
    };
    core.send(Command::Transport(TransportCommand::GoToStart));
    if let Some(bpm) = run.bpm {
        core.send(Command::Timeline(TimelineCommand::SetTempo { bpm }));
    }
    let state = core.snapshot().state;
    if let Some(bpm) = run.bpm {
        assert!(
            (state.timeline.tempo_bpm - bpm).abs() < 1e-9 && state.timeline.tempo_points.is_empty(),
            "tempo {:?}",
            state.timeline
        );
    }
    let map = map_of(&state.timeline);
    assert!(state.transport.metronome);
    assert_eq!(state.transport.count_in_bars, 0);
    let actual_frames = state.audio.actual_frames;
    let latency_ms = state.audio.latency_ms;
    let two_blocks_us = match (actual_frames, state.audio.sample_rate) {
        (Some(frames), Some(rate)) => 2e6 * f64::from(frames) / f64::from(rate),
        _ => panic!("the stream runs: {:?}", state.audio),
    };

    let asked = monotonic_us() as f64;
    core.send(start.clone());
    let deadline = Instant::now() + Duration::from_secs(3);
    // Right after the last take stopped, the DAC still plays its end for one latency: wait for
    // the new recording from tick 0 to be heard.
    while !reading(latest).is_some_and(|r| {
        r.sent_us > asked && r.transport.state == moving && r.transport.tick < TICKS_PER_BEAT
    }) {
        assert!(Instant::now() < deadline, "recording did not start");
        std::thread::sleep(Duration::from_millis(2));
    }

    let mut heads = Vec::with_capacity(run.beats as usize + 1);
    let mut next = map.next_beat(0.0).tick;
    while heads.len() <= (FIRST_BEAT + run.beats) as usize {
        heads.push(next as u64);
        next = map.next_beat(next as f64 + 1.0).tick;
    }
    let mut presses = Vec::with_capacity(run.beats as usize);
    for i in 0..run.beats {
        let at = (FIRST_BEAT + i) as usize;
        let beat = heads[at];
        let beat_s = map.seconds_at(beat as f64);
        let beat_len_s = map.seconds_at(heads[at + 1] as f64) - beat_s;
        let r = reading(latest).expect("a reading");
        assert_eq!(r.transport.state, moving);
        assert!(r.transport.ticks_per_us > 0.0);
        let expected_s = map.seconds_at(beat as f64 + dither(i)) + run.late_ms / 1000.0;
        let expected_tick = map.tick_at(expected_s);
        let target_us = r.sent_us + (expected_s - map.seconds_at(r.transport.tick)) * 1e6;
        assert!(
            target_us > monotonic_us() as f64 + 1_000.0,
            "{}: the beat at {beat} is already past: the reading is {} µs old, at tick {}, {:?}",
            run.label,
            monotonic_us() as f64 - r.sent_us,
            r.transport.tick,
            core.snapshot().state.transport
        );
        wait_until(target_us - 2_000.0);
        let before = reading(latest).expect("a reading");
        wait_until(target_us);
        let (sent, sent_by) = keys
            .send_timed(MidiEvent::NoteOn {
                note: NOTE,
                velocity: VELOCITY,
            })
            .expect("send the key");
        let heard_by = |r: &Reading| {
            let s = map.seconds_at(r.transport.tick) + (sent as f64 - r.sent_us) / 1e6;
            (map.tick_at(s), s)
        };
        let next = first_reading_after(latest, sent as f64 + two_blocks_us);
        wait_until(sent as f64 + beat_len_s * 0.4 * 1e6);
        keys.send(MidiEvent::NoteOff {
            note: NOTE,
            velocity: 0,
        })
        .expect("send the release");
        let after = reading(latest).expect("a reading");
        assert!(after.sent_us > sent as f64, "no reading since the key");
        let send_late_us = sent as f64 - target_us;
        presses.push(Press {
            beat,
            expected_tick,
            beat_s,
            expected_s,
            recorded_s: None,
            ticks_per_ms: (map.tick_at(expected_s + 0.0005) - map.tick_at(expected_s - 0.0005)),
            planned_at_send: map.tick_at(expected_s + send_late_us / 1e6),
            target_us,
            send_late_us,
            send_took_us: (sent_by - sent) as f64,
            heard_around_send: [heard_by(&before), heard_by(&next)],
            heard_later: heard_by(&after).0,
            recorded_tick: None,
        });
        // Wait into the next beat's half before reading again, so that the next target is ahead.
        std::thread::sleep(Duration::from_secs_f64(beat_len_s * 0.2));
    }
    std::thread::sleep(Duration::from_secs_f64(0.3));
    let steps = core.snapshot().state.song.undo_count;
    core.send(start);
    if keep {
        wait_for(core, "the play stopped", Duration::from_secs(3), |s| {
            s.transport.state == TransportState::Stopped && s.transport.can_keep_played
        });
        core.send(Command::Transport(TransportCommand::KeepPlayed));
    }
    wait_for(
        core,
        "the take is in the song",
        Duration::from_secs(3),
        |s| {
            s.transport.state == TransportState::Stopped
                && s.transport.recording.is_none()
                && s.song.undo_count > steps
        },
    );

    let state = core.snapshot().state;
    let clip_id = state
        .arrange
        .selected_clip
        .expect("the new clip is selected");
    let clip = state
        .song
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.id == clip_id)
        .expect("the selected clip");
    assert_eq!(clip.take, clip.takes, "the new take is shown");
    let bytes = core.take_notes(clip.take_id).expect("the take's notes");
    let take = TakeNotes::decode(&bytes).expect("a take binary");
    let base = clip
        .start
        .checked_add_signed(clip.take_offset)
        .expect("the take starts in the song");
    let notes_in_take = take.notes.len();
    if notes_in_take == presses.len() {
        for (press, note) in presses.iter_mut().zip(&take.notes) {
            let tick = base + u64::from(note.start);
            press.recorded_tick = Some(tick);
            press.recorded_s = Some(map.seconds_at(tick as f64));
        }
    } else {
        eprintln!(
            "{}: {} notes in the take for {} keys",
            run.label,
            notes_in_take,
            presses.len()
        );
    }
    Outcome {
        run,
        actual_frames,
        latency_ms,
        presses,
        notes_in_take,
    }
}

/// Writes every run's raw JSON and a summary table under `out_dir()/name`.
pub fn write(name: &str, outcomes: &[Outcome], notes: &str) {
    let dir = out_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let all: Vec<String> = outcomes.iter().map(Outcome::json).collect();
    std::fs::write(dir.join("runs.json"), format!("[{}]\n", all.join(",\n"))).unwrap();
    let rows: Vec<String> = outcomes.iter().map(Outcome::table_row).collect();
    let table = format!("{TABLE_HEAD}\n{}\n", rows.join("\n"));
    std::fs::write(dir.join("summary.md"), format!("{notes}\n\n{table}")).unwrap();
    eprintln!("{table}\nwritten to {}", dir.display());
}

/// The checks every run must pass. The bounds are loose on purpose: they catch a broken path
/// (a key placed by a whole buffer off, a missing key), not tenths of a millisecond.
pub fn check(o: &Outcome) {
    assert_eq!(
        o.notes_in_take,
        o.presses.len(),
        "{}: a key went missing",
        o.run.label
    );
    // Against where the listener was at the send, on the map of that moment: a press whose
    // plan went stale, or whose later reading did (the map moved, as after an xrun), is still
    // judged by what was heard then.
    let e = stats(&o.errors_heard_ms());
    assert!(
        e.mean.abs() < 0.5,
        "{}: mean error {} ms",
        o.run.label,
        e.mean
    );
    for p in &o.presses {
        let Some(tick) = p.recorded_tick else {
            continue;
        };
        // Half a tick from the rounding to whole ticks, plus one millisecond.
        let off = tick as f64 - p.heard_at_send().0;
        assert!(
            off.abs() < 0.5 + p.ticks_per_ms,
            "{}: the key of the beat at {} is {off} ticks off",
            o.run.label,
            p.beat,
        );
    }
}
