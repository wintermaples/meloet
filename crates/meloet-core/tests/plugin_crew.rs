//! Plugins with the engine's workers (docs/architecture.md 27-41), with the real
//! `meloet-plughost` and its fake plugins: 16 instruments that fill the mapping of one host
//! process and four effects of another, asked ahead by the audio thread and waited for by 7
//! workers. Every block is answered, and the sound is bit for bit the one without workers,
//! for a playing engine and for an export's.
#![cfg(target_os = "linux")]

mod plughost;

use std::sync::Arc;
use std::time::Duration;

use meloet_core::plugins::export::{ExportPlugin, ExportSeats, ExportWant, export_seats};
use meloet_core::plugins::hosts::{DEFAULT_GEOMETRY, HostOptions, Hosts, LoadSpec, wait};
use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    BlockTiming, Effect, Engine, EngineCommand, EngineConfig, EngineHandle, EngineParts,
    Instrument, InstrumentEvent, MixStrip, PluginEffect, PluginInstrument, PluginWatch, Sequence,
    SequenceEvent,
};
use meloet_model::{PluginPlace, StripId, TrackId};
use meloet_plugin::{PluginKey, PluginRole};

use plughost::{alive, wait_for};

const RATE: u32 = 48_000;
/// A slot's block; the engine's pieces are as long.
const PIECE: usize = DEFAULT_GEOMETRY.max_frames as usize;
/// A device block of eight pieces: its deadline (most of 171 ms) is far away on a busy PC.
const DEVICE: usize = 8 * PIECE;
/// As many instruments as one host process has slots.
const TRACKS: usize = DEFAULT_GEOMETRY.slots as usize;
/// The first tracks have an effect of another process.
const EFFECTS: usize = 4;
const WORKERS: usize = 7;
const SURGE_VST3: (&str, &str) = (
    "vst3:ABCDEF019182FAEB566D624153675854",
    "/usr/lib/vst3/Surge XT.vst3",
);

fn options() -> HostOptions {
    HostOptions {
        exe: plughost::exe(),
        env: plughost::fake_env(),
        geometry: DEFAULT_GEOMETRY,
        wine: None,
    }
}

fn fake(name: &str) -> (PluginKey, std::path::PathBuf) {
    let key = PluginKey::lv2(&format!("urn:meloet:fake:{name}")).unwrap();
    (key, "/nowhere/fake.lv2".into())
}

fn instrument_at(track: usize) -> PluginPlace {
    PluginPlace::Instrument(TrackId(track as u32 + 1))
}

fn effect_at(track: usize) -> PluginPlace {
    PluginPlace::Insert(StripId::Track(TrackId(track as u32 + 1)), 0)
}

/// The level of the fake sine on `track`: another on each, so a track that is missing or
/// twice in the sum is another sound.
fn level(track: usize) -> f64 {
    0.02 + 0.002 * track as f64
}

/// The plugins of one render, and what keeps their processes.
enum Housed {
    Playing(Hosts),
    Export(ExportSeats),
}

struct Rig {
    engine: Engine,
    handle: EngineHandle,
    watches: Vec<Arc<PluginWatch>>,
    housed: Housed,
}

/// Which plugin sounds on the tracks and which is their effect: `(key, bundle)` each.
type Plugins = (
    (PluginKey, std::path::PathBuf),
    (PluginKey, std::path::PathBuf),
);

impl Rig {
    /// `tracks` tracks with an instrument each, the first `effects` of them with an effect,
    /// in an engine with `workers` workers that take part in every block. `export`: the
    /// plugins are an export's (offline processes, every answer waited for).
    fn new(plugins: &Plugins, tracks: usize, effects: usize, workers: usize, export: bool) -> Rig {
        let EngineParts {
            mut engine,
            mut handle,
            ..
        } = Engine::new(EngineConfig {
            sample_rate: RATE,
            max_frames: PIECE,
            max_tracks: tracks,
            workers,
            worker_priority: CrewPriority::Normal,
        });
        assert_eq!(engine.crew_fit(), workers);
        engine.crew_always();
        engine.prepare(RATE);
        let block = handle.plugin_block().clone();
        let fakes = plugins.0.0.id().contains("meloet:fake");
        let options = HostOptions {
            env: if fakes {
                plughost::fake_env()
            } else {
                Vec::new()
            },
            ..options()
        };
        let mut instruments: Vec<Box<dyn Instrument>> = Vec::new();
        let mut inserts: Vec<Box<dyn Effect>> = Vec::new();
        let mut watches = Vec::new();
        let housed = if export {
            let plugin = |place, of: &(PluginKey, std::path::PathBuf), state| ExportPlugin {
                place,
                name: of.0.to_string().into(),
                key: of.0.clone(),
                bundle: of.1.clone(),
                host: meloet_plugin::HostKind::Native,
                state,
                outputs: Default::default(),
            };
            let state = |track| match fakes {
                true => level(track).to_le_bytes().to_vec(),
                false => Vec::new(),
            };
            let want = ExportWant {
                plugins: (0..tracks)
                    .map(|track| plugin(instrument_at(track), &plugins.0, state(track)))
                    .chain(
                        (0..effects).map(|track| plugin(effect_at(track), &plugins.1, Vec::new())),
                    )
                    .collect(),
                sample_rate: RATE,
                max_frames: PIECE as u32,
            };
            let mut seats = export_seats(&options, want, block).unwrap();
            let mut take = |place| {
                let at = seats.instruments.iter().position(|(p, _)| *p == place);
                seats.instruments.remove(at.unwrap()).1
            };
            instruments.extend((0..tracks).map(|track| take(instrument_at(track))));
            let mut take = |place| {
                let at = seats.effects.iter().position(|(p, _)| *p == place);
                seats.effects.remove(at.unwrap()).1
            };
            inserts.extend((0..effects).map(|track| take(effect_at(track))));
            watches.extend(seats.watches.iter().map(|(_, watch)| watch.clone()));
            Housed::Export(seats)
        } else {
            let hosts = Hosts::start(options, |_| {});
            let load = |of: &(PluginKey, std::path::PathBuf), role| {
                let spec = LoadSpec {
                    key: of.0.clone(),
                    bundle: of.1.clone(),
                    sample_rate: RATE,
                    outputs: Default::default(),
                    role,
                    host: meloet_plugin::HostKind::Native,
                };
                wait(|done| hosts.load(spec, block.clone(), done)).unwrap()
            };
            for track in 0..tracks {
                let loaded = load(&plugins.0, PluginRole::Instrument);
                if fakes {
                    wait(|done| hosts.set_param(loaded.id, 0, level(track), done)).unwrap();
                }
                instruments.push(Box::new(PluginInstrument(loaded.slot)));
                watches.push(loaded.watch);
            }
            for _ in 0..effects {
                let loaded = load(&plugins.1, PluginRole::Effect);
                inserts.push(Box::new(PluginEffect(loaded.slot)));
                watches.push(loaded.watch);
            }
            Housed::Playing(hosts)
        };
        for (track, instrument) in instruments.into_iter().enumerate() {
            assert!(handle.swap_instrument(track, instrument).is_ok());
        }
        for (track, effect) in inserts.into_iter().enumerate() {
            let strip = MixStrip::Track(track);
            assert!(handle.set_effect(strip, 0, Some(effect)).is_ok());
        }
        Rig {
            engine,
            handle,
            watches,
            housed,
        }
    }

    /// Plays `blocks` device blocks of a song in which every track holds a key of its own and
    /// lets it go again, at other places on each: most pieces cut a track into stretches, the
    /// first of which is asked ahead and the others by the thread that has the track's job.
    fn play(&mut self, tracks: usize, blocks: usize) -> Vec<f32> {
        // At 120 a tick is 12.5 frames.
        let ticks = (blocks * DEVICE) as u64 * 2 / 25 + 1;
        for track in 0..tracks {
            let every = 61 + 23 * track as u64;
            let note = 45 + track as u8;
            let events = (0..ticks / every)
                .map(|n| SequenceEvent {
                    tick: n * every + track as u64,
                    event: match n % 2 {
                        0 => InstrumentEvent::NoteOn {
                            note,
                            velocity: 100,
                        },
                        _ => InstrumentEvent::NoteOff { note },
                    },
                })
                .collect();
            let sequence = Sequence::new(events);
            assert!(self.handle.swap_sequence(track, sequence).is_ok());
        }
        assert!(self.handle.send(EngineCommand::Play { from: 0 }).is_ok());
        let mut out = vec![0.0f32; blocks * DEVICE * 2];
        for block in out.chunks_mut(DEVICE * 2) {
            self.engine.process(block, BlockTiming::default());
            self.handle.drop_retired();
        }
        out
    }

    /// No block went without its answer, and no plugin was stopped.
    #[track_caller]
    fn all_answered(&self) {
        let unanswered: Vec<u64> = self.watches.iter().map(|w| w.unanswered()).collect();
        assert!(unanswered.iter().all(|n| *n == 0), "{unanswered:?}");
        assert!(self.watches.iter().all(|w| !w.stopped()));
        if let Housed::Export(seats) = &self.housed {
            assert_eq!(seats.stopped(), None);
        }
    }

    /// The engine's ends go first, then the processes; none is left.
    fn end(mut self) {
        let pids = match &self.housed {
            Housed::Playing(hosts) => hosts.processes().iter().map(|p| p.pid).collect(),
            Housed::Export(seats) => seats.pids(),
        };
        drop(self.engine);
        while self.handle.take_retired().is_some() || self.handle.take_retired_effect().is_some() {}
        drop(self.handle);
        drop(self.housed);
        let gone = wait_for(Duration::from_secs(5), || {
            pids.iter().all(|&pid| !alive(pid)).then_some(())
        });
        assert!(gone.is_some(), "a plugin's process is still there");
    }
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// The fake sines (one process, all its 16 slots) and gains (another) under an engine with
/// `workers` workers: what came out.
fn fakes(workers: usize, export: bool, blocks: usize) -> Vec<f32> {
    let plugins = (fake("sine"), fake("gain"));
    let mut rig = Rig::new(&plugins, TRACKS, EFFECTS, workers, export);
    let pids = match &rig.housed {
        Housed::Playing(hosts) => hosts.processes().iter().map(|p| p.pid).collect(),
        Housed::Export(seats) => seats.pids(),
    };
    assert_eq!(pids.len(), 2, "one process for each kind of plugin");
    let out = rig.play(TRACKS, blocks);
    rig.all_answered();
    let meters = rig.handle.meters().clone();
    assert_eq!(meters.crew_batches() > 0, workers > 0);
    assert!(meters.track_stretches() > meters.stretches() * TRACKS as u64);
    // Sound in every block after the first.
    for (at, block) in out.chunks(DEVICE * 2).enumerate().skip(1) {
        assert!(block.iter().all(|x| x.is_finite()));
        assert!(rms(block) > 0.01, "block {at}: {}", rms(block));
    }
    rig.end();
    out
}

#[track_caller]
fn same(with: &[f32], without: &[f32]) {
    let off = (with.iter().zip(without)).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(
        off.map(|at| (at / 2, with[at], without[at])),
        None,
        "the first frame that differs"
    );
    assert_eq!(with.len(), without.len());
}

#[test]
fn playing_plugins_answer_seven_workers_and_sound_as_without_them() {
    let blocks = 120;
    let with = fakes(WORKERS, false, blocks);
    let without = fakes(0, false, blocks);
    same(&with, &without);
}

#[test]
fn an_export_with_plugins_is_the_same_with_and_without_workers() {
    let blocks = 120;
    let with = fakes(WORKERS, true, blocks);
    let without = fakes(0, true, blocks);
    same(&with, &without);
    // And once more with other timing: not the same by luck.
    same(&fakes(3, true, blocks), &without);
}

/// The real Surge XT (VST3), eight of them in one host process, with and without workers.
/// Surge XT is not the same sample for sample from run to run (its oscillators start where
/// they like), so the two are compared by how loud each half second is.
#[test]
#[ignore = "needs Surge XT (VST3)"]
fn surge_xt_sounds_alike_with_and_without_workers() {
    if !std::path::Path::new(SURGE_VST3.1).exists() {
        eprintln!("Surge XT is not installed; nothing tested");
        return;
    }
    const SURGES: usize = 8;
    let surge = (SURGE_VST3.0.parse().unwrap(), SURGE_VST3.1.into());
    let plugins: Plugins = (surge, fake("gain"));
    let half_second = RATE as usize;
    for export in [true, false] {
        let run = |workers: usize| {
            let mut rig = Rig::new(&plugins, SURGES, 0, workers, export);
            let began = std::time::Instant::now();
            // 10 s of the song.
            let out = rig.play(SURGES, 60);
            let took = began.elapsed();
            rig.all_answered();
            let batches = rig.handle.meters().crew_batches();
            rig.end();
            let loud: Vec<f32> = out.chunks(half_second).map(rms).collect();
            eprintln!(
                "export {export}, {workers} workers: {took:?}, {batches} batches, rms {:.4}",
                rms(&out)
            );
            (rms(&out), loud)
        };
        let (with, with_loud) = run(WORKERS);
        let (without, without_loud) = run(0);
        assert!(without > 0.01, "silence: {without}");
        // Two runs without workers differ by up to 2 % over the whole and 15 % in a half
        // second.
        assert!((with - without).abs() <= 0.05 * without, "{with} {without}");
        for (at, (a, b)) in with_loud.iter().zip(&without_loud).enumerate() {
            assert!(
                (a - b).abs() <= 0.25 * b.max(0.01),
                "half second {at}: {a} {b}"
            );
        }
    }
}
