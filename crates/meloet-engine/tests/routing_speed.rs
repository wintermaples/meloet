//! How long one block takes with many tracks, the eight returns and the buses (round 14 M1).
//! Run in release, on a quiet PC:
//! `cargo test --release -p meloet-engine --test routing_speed -- --ignored --nocapture`

use std::time::Instant;

use meloet_engine::{
    BlockTiming, Effect, EffectContext, Engine, EngineCommand, EngineConfig, EngineParts,
    FOLDER_BUSES, Instrument, InstrumentEvent, MAX_TRACKS, MixStrip, RETURNS,
};

const BLOCK: usize = 256;
const BLOCKS: usize = 20_000;

/// The same value on every frame: the engine's own work is what is measured.
struct Dc(f32);

impl Instrument for Dc {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(self.0);
        right.fill(self.0);
    }
    fn reset(&mut self) {}
}

/// An effect that costs next to nothing, so that a return or a bus holds one.
struct Half;

impl Effect for Half {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn set_param(&mut self, _index: u32, _value: f32) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &EffectContext) {
        for s in left.iter_mut().chain(right.iter_mut()) {
            *s *= 0.5;
        }
    }
    fn reset(&mut self) {}
}

struct Case {
    name: &'static str,
    tracks: usize,
    /// How many returns each track sends to, and how many of those before its fader.
    sends: usize,
    pre: usize,
    /// How many buses the tracks are spread over; each goes into the next, the last to
    /// the master.
    buses: usize,
}

fn send(parts: &mut EngineParts, command: EngineCommand) {
    let mut out = [0.0f32; BLOCK * 2];
    let mut command = Some(command);
    while let Some(c) = command.take() {
        if let Err(back) = parts.handle.send(c) {
            // The ring is full: let the engine read it.
            parts.engine.process(&mut out, BlockTiming::default());
            command = Some(back);
        }
    }
}

fn time(case: &Case) -> (f64, f64, f64) {
    let mut parts = Engine::new(EngineConfig {
        max_tracks: MAX_TRACKS,
        ..EngineConfig::default()
    });
    let mut out = [0.0f32; BLOCK * 2];
    for bus in 0..case.sends {
        let effect: Box<dyn Effect> = Box::new(Half);
        assert!(
            (parts.handle)
                .set_effect(MixStrip::Return(bus), 0, Some(effect))
                .is_ok()
        );
    }
    for bus in 0..case.buses {
        let effect: Box<dyn Effect> = Box::new(Half);
        assert!(
            (parts.handle)
                .set_effect(MixStrip::Folder(bus), 0, Some(effect))
                .is_ok()
        );
        let to = (bus + 1 < case.buses).then_some(bus + 1);
        send(&mut parts, EngineCommand::SetFolderOut { folder: bus, to });
    }
    for track in 0..case.tracks {
        let instrument = Box::new(Dc(0.001));
        assert!(parts.handle.swap_instrument(track, instrument).is_ok());
        let mut sends = [0.0; RETURNS];
        for gain in sends.iter_mut().take(case.sends) {
            *gain = 0.1;
        }
        let pre = (1u16 << case.pre) as u8 - u8::from(case.pre < 8);
        let pre = if case.pre >= 8 { 0xff } else { pre };
        send(&mut parts, EngineCommand::SetSends { track, sends, pre });
        if case.buses > 0 {
            let folder = Some(track % case.buses);
            send(&mut parts, EngineCommand::SetTrackFolder { track, folder });
        }
        parts.engine.process(&mut out, BlockTiming::default());
        parts.handle.drop_retired();
    }
    for _ in 0..1000 {
        parts.engine.process(&mut out, BlockTiming::default());
    }
    let mut times = Vec::with_capacity(BLOCKS);
    let mut heard = 0.0f32;
    for _ in 0..BLOCKS {
        let began = Instant::now();
        parts.engine.process(&mut out, BlockTiming::default());
        times.push(began.elapsed().as_secs_f64() * 1.0e6);
        heard = heard.max(out[0].abs());
    }
    assert!(heard > 0.0, "{}: the song sounds", case.name);
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / BLOCKS as f64;
    (times[BLOCKS / 2], mean, times[BLOCKS * 99 / 100])
}

#[test]
#[ignore = "a measurement, not a check"]
fn time_per_block_with_returns_and_buses() {
    let case = |name, tracks, sends, pre, buses| Case {
        name,
        tracks,
        sends,
        pre,
        buses,
    };
    let cases = [
        case("128 tracks, no sends", 128, 0, 0, 0),
        case("128 tracks, 2 sends after the fader", 128, 2, 0, 0),
        case("128 tracks, 8 sends after the fader", 128, 8, 0, 0),
        case("128 tracks, 8 sends, 4 before the fader", 128, 8, 4, 0),
        case("128 tracks, 8 sends before the fader", 128, 8, 8, 0),
        case(
            "128 tracks through 16 buses in a chain",
            128,
            0,
            0,
            FOLDER_BUSES,
        ),
        case(
            "128 tracks, 8 sends (4 before), 16 buses",
            128,
            8,
            4,
            FOLDER_BUSES,
        ),
        case("16 tracks, 2 sends after the fader", 16, 2, 0, 0),
        case(
            "16 tracks, 8 sends (4 before), 16 buses",
            16,
            8,
            4,
            FOLDER_BUSES,
        ),
        case("128 tracks, no sends", 128, 0, 0, 0),
    ];
    let block_us = BLOCK as f64 / 48_000.0 * 1.0e6;
    println!("48 kHz, {BLOCK} frames ({block_us:.0} us), {BLOCKS} blocks each");
    println!(
        "{:44} {:>10} {:>8} {:>8} {:>7}",
        "", "median us", "mean us", "p99 us", "% mean"
    );
    for case in &cases {
        let (median, mean, p99) = time(case);
        println!(
            "{:44} {median:>10.1} {mean:>8.1} {p99:>8.1} {:>7.2}",
            case.name,
            mean / block_us * 100.0
        );
    }
}
