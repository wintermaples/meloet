//! How long one block takes with many tracks of the built-in sounds, laid out as
//! `tools/measure/make_song.py --tracks N` lays them out: the instruments of BAND
//! in turn, an EQ and a compressor on some tracks, a send to return A (a reverb), a delay on
//! return B, a limiter on the master, 200 notes a track over 16 bars at 96. Stopped, and playing
//! the loop of those bars. Run in release, on a quiet PC:
//! `cargo test --release -p meloet-sound --test tracks_speed -- --ignored --nocapture`
//! With `MELOET_PACK=<the folder of a sound pack>` the sampled sounds are the pack's; without
//! it they are the computed ones in their place. `MELOET_TRACKS=64,1024`: other track counts.
//! `MELOET_WORKERS=0,5`: each count of tracks with these numbers of workers beside the thread
//! of the test (at the priority they start with, as that thread is; they take part when the
//! engine finds the tracks' work large enough, as in a stream).

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    BlockTiming, Engine, EngineCommand, EngineConfig, EngineParts, Instrument, InstrumentEvent,
    MAX_TRACKS, MixStrip, Sequence, SequenceEvent,
};
use meloet_model::TICKS_PER_QUARTER as Q;
use meloet_model::effects::EffectKind;
use meloet_model::tempo_map::{TempoMap, Timeline};
use meloet_model::time::{Meter, Tempo};
use meloet_sound::effects::create;
use meloet_sound::knobs::Knobbed;
use meloet_sound::sampler::{Sampler, load_instrument};
use meloet_sound::synth::{ElectroKit, PolySynth, SineSynth};
use support::mix::gain;
use support::{BLOCK, SR};

const BARS: u64 = 16;
const NOTES: u64 = 200;

/// The pack's folder, the keys, the inserts and the send to return A (dB) of a sound.
type Sound = (&'static str, (u8, u8), &'static [EffectKind], Option<f32>);

const BAND: [Sound; 8] = {
    use EffectKind::{Compressor as C, Eq4 as E};
    [
        ("grand-piano", (48, 85), &[E, C], Some(-15.0)),
        ("finger-bass", (28, 53), &[C], None),
        ("studio-kit", (36, 52), &[E, C], Some(-24.0)),
        ("strings", (48, 85), &[E], Some(-15.0)),
        ("electric-piano", (48, 85), &[], Some(-15.0)),
        ("synthLead", (60, 85), &[C], Some(-15.0)),
        ("warmPad", (48, 73), &[], Some(-15.0)),
        ("organ", (48, 85), &[E, C], Some(-15.0)),
    ]
};
const PANS: [f32; 8] = [0.0, -0.2, 0.0, 0.3, -0.4, 0.2, -0.1, 0.4];

/// The same numbers on every run.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn sequence(track: usize) -> Sequence {
    let (_, (lo, hi), ..) = BAND[track % BAND.len()];
    let length = BARS * 4 * Q;
    let mut rng = Lcg(track as u64 * 1000 + 1);
    let mut events = Vec::new();
    for i in 0..NOTES {
        let start = (i * length / NOTES + rng.below(Q / 8)).min(length - 1);
        let long = [Q / 4, Q / 2, Q, 2 * Q][rng.below(4) as usize].min(length - start);
        let note = lo + rng.below(u64::from(hi - lo)) as u8;
        let velocity = 40 + rng.below(61) as u8;
        events.push(SequenceEvent {
            tick: start,
            event: InstrumentEvent::NoteOn { note, velocity },
        });
        events.push(SequenceEvent {
            tick: start + long,
            event: InstrumentEvent::NoteOff { note },
        });
    }
    events.sort_by_key(|e| e.tick);
    Sequence::new(events)
}

struct Sounds {
    pack: Option<PathBuf>,
    banks: Vec<Option<Arc<meloet_sound::sampler::SampleBank>>>,
}

impl Sounds {
    fn new() -> Sounds {
        let pack = std::env::var_os("MELOET_PACK").map(PathBuf::from);
        let banks = BAND
            .iter()
            .map(|(folder, ..)| {
                let json = pack.as_ref()?.join(folder).join("instrument.json");
                json.exists()
                    .then(|| load_instrument(&json, 4).expect("the pack reads"))
            })
            .collect();
        Sounds { pack, banks }
    }

    fn instrument(&self, track: usize) -> Box<dyn Instrument> {
        let band = track % BAND.len();
        if let Some(bank) = &self.banks[band] {
            return Box::new(Knobbed::new(Sampler::new(bank.clone())));
        }
        match BAND[band].0 {
            "synthLead" => Box::new(Knobbed::new(PolySynth::lead())),
            "warmPad" => Box::new(Knobbed::new(PolySynth::pad())),
            "finger-bass" => Box::new(Knobbed::new(PolySynth::bass())),
            "studio-kit" => Box::new(Knobbed::new(ElectroKit::new())),
            _ => Box::new(Knobbed::new(SineSynth::new())),
        }
    }
}

fn send(parts: &mut EngineParts, command: EngineCommand) {
    let mut out = [0.0f32; BLOCK * 2];
    let mut command = Some(command);
    while let Some(c) = command.take() {
        if let Err(back) = parts.handle.send(c) {
            parts.engine.process(&mut out, BlockTiming::default());
            command = Some(back);
        }
    }
}

fn song(tracks: usize, sounds: &Sounds, workers: usize) -> EngineParts {
    let mut parts = Engine::new(EngineConfig {
        sample_rate: SR as u32,
        max_frames: 1024,
        max_tracks: MAX_TRACKS,
        workers,
        worker_priority: CrewPriority::Normal,
    });
    let mut out = [0.0f32; BLOCK * 2];
    let tempo = Tempo::from_centi(9600).unwrap();
    let map = Arc::new(TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR)));
    assert!(parts.handle.set_tempo_map(map).is_ok());
    for track in 0..tracks {
        let (_, _, inserts, to_a) = BAND[track % BAND.len()];
        let mut instrument = sounds.instrument(track);
        while let Err(EngineCommand::SwapInstrument {
            instrument: back, ..
        }) = parts.handle.swap_instrument(track, instrument)
        {
            instrument = back;
            parts.engine.process(&mut out, BlockTiming::default());
        }
        while parts.handle.swap_sequence(track, sequence(track)).is_err() {
            parts.engine.process(&mut out, BlockTiming::default());
        }
        for (slot, kind) in inserts.iter().enumerate() {
            let mut effect = Some(create(*kind));
            while let Some(e) = effect.take() {
                if let Err(EngineCommand::SetEffect { effect: back, .. }) =
                    (parts.handle).set_effect(MixStrip::Track(track), slot, Some(e))
                {
                    effect = back;
                    parts.engine.process(&mut out, BlockTiming::default());
                }
            }
        }
        send(
            &mut parts,
            EngineCommand::SetStrip {
                strip: MixStrip::Track(track),
                gain: gain(-6.0),
                pan: PANS[track % PANS.len()],
            },
        );
        if let Some(db) = to_a {
            send(
                &mut parts,
                EngineCommand::SetSends {
                    track,
                    sends: meloet_engine::sends_ab(gain(db), 0.0),
                    pre: 0,
                },
            );
        }
        while parts.handle.take_retired_sequence().is_some() {}
    }
    for (strip, kind) in [
        (MixStrip::Return(0), EffectKind::Reverb),
        (MixStrip::Return(1), EffectKind::Delay),
        (MixStrip::Master, EffectKind::Limiter),
    ] {
        assert!(
            parts
                .handle
                .set_effect(strip, 0, Some(create(kind)))
                .is_ok()
        );
    }
    send(
        &mut parts,
        EngineCommand::SetLoop {
            start: 0,
            end: BARS * 4 * Q,
            on: true,
        },
    );
    parts
}

/// Mean, median and 99th percentile of `blocks` blocks, in microseconds. On a PC that is not
/// quiet the median is the one to read.
fn time(parts: &mut EngineParts, blocks: usize) -> [f64; 3] {
    let mut out = [0.0f32; BLOCK * 2];
    let mut times = Vec::with_capacity(blocks);
    for _ in 0..blocks {
        let began = Instant::now();
        parts.engine.process(&mut out, BlockTiming::default());
        times.push(began.elapsed().as_secs_f64() * 1.0e6);
        std::hint::black_box(&out);
    }
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / blocks as f64;
    [mean, times[blocks / 2], times[blocks * 99 / 100]]
}

#[test]
#[ignore = "a measurement, not a check"]
fn time_per_block() {
    let sounds = Sounds::new();
    let block_us = BLOCK as f64 / f64::from(SR) * 1.0e6;
    let pack = match &sounds.pack {
        Some(pack) => format!("the pack {}", pack.display()),
        None => "computed sounds (no MELOET_PACK)".to_string(),
    };
    println!("48 kHz, {BLOCK} frames ({block_us:.0} us), {pack}");
    println!("block time in % of the block's length: mean, median, 99th percentile");
    println!(
        "stretches a block while playing: of the song, and of a track (the mean over the tracks)"
    );
    println!(
        "threads: those the tracks of the last block were rendered on; waited: how long the \
         thread of the test waited for workers a block, in % of the block"
    );
    println!(
        "{:>6} {:>7} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>9} {:>9} {:>7} {:>7}",
        "tracks",
        "workers",
        "stopped",
        "median",
        "p99",
        "playing",
        "median",
        "p99",
        "stretches",
        "a track",
        "threads",
        "waited"
    );
    let workers: Vec<usize> = match std::env::var("MELOET_WORKERS") {
        Ok(list) => list.split(',').filter_map(|n| n.parse().ok()).collect(),
        Err(_) => vec![0],
    };
    let counts: Vec<usize> = match std::env::var("MELOET_TRACKS") {
        Ok(list) => list.split(',').filter_map(|n| n.parse().ok()).collect(),
        Err(_) => vec![16, 64, 128, 1024],
    };
    let runs = (counts.iter()).flat_map(|tracks| workers.iter().map(move |w| (*tracks, *w)));
    for (tracks, workers) in runs {
        let mut parts = song(tracks, &sounds, workers);
        // Past the fades of what was just put in.
        time(&mut parts, 2000);
        let stopped = time(&mut parts, 2000);
        send(&mut parts, EngineCommand::Play { from: 0 });
        time(&mut parts, 200);
        let blocks = if tracks > 256 { 400 } else { 2000 };
        let meters = parts.handle.meters().clone();
        let before = (meters.stretches(), meters.track_stretches());
        let waited = meters.crew_waited_ns();
        let playing = time(&mut parts, blocks);
        let waited = (meters.crew_waited_ns() - waited) as f64 / 1e3 / blocks as f64;
        let waited = waited / block_us * 100.0;
        let threads = meters.crew_threads();
        let stretches = (meters.stretches() - before.0) as f64 / blocks as f64;
        // The audition seat is cut with the tracks.
        let a_track =
            (meters.track_stretches() - before.1) as f64 / blocks as f64 / (tracks + 1) as f64;
        let [a, b, c, d, e, f] = [stopped, playing].concat()[..] else {
            unreachable!()
        };
        let pct = |us: f64| us / block_us * 100.0;
        println!(
            "{tracks:>6} {workers:>7} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {stretches:>9.2} \
             {a_track:>9.2} {threads:>7} {waited:>7.2}",
            pct(a),
            pct(b),
            pct(c),
            pct(d),
            pct(e),
            pct(f)
        );
    }
}
