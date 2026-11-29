//! Round 14 X3: a sample that waits for the next beat of the metronome's grid while the song
//! moves (`EngineCommand::PlaySampleOnBeat`), without a device.

mod common;

use meloet_engine::{BlockTiming, Engine, EngineCommand, EngineConfig, EngineParts, Instrument};

const RATE: u64 = 48_000;
const BLOCK: usize = 256;
/// A beat at 120 quarter notes a minute.
const BEAT: usize = 24_000;

/// The same value on both sides, every frame.
struct Level(f32);

impl Instrument for Level {
    fn prepare(&mut self, _sample_rate: f32, _max_frames: usize) {}
    fn event(&mut self, _ev: meloet_engine::InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(self.0);
        right.fill(self.0);
    }
    fn reset(&mut self) {}
}

struct Rig {
    parts: EngineParts,
    out: Vec<f32>,
    frames: u64,
}

impl Rig {
    fn new() -> Rig {
        let mut parts = Engine::new(EngineConfig::default());
        assert!(
            parts
                .handle
                .set_tempo_map(common::flat_map(12_000, 4, 4))
                .is_ok()
        );
        let mut rig = Rig {
            parts,
            out: vec![0.0; BLOCK * 2],
            frames: 0,
        };
        rig.blocks(1);
        rig
    }

    fn send(&mut self, command: EngineCommand) {
        assert!(self.parts.handle.send(command).is_ok());
    }

    fn on_beat(&mut self, level: f32) {
        let handle = &mut self.parts.handle;
        assert!(handle.play_sample_on_beat(Box::new(Level(level))).is_ok());
    }

    /// The left side of `count` blocks.
    fn blocks(&mut self, count: usize) -> Vec<f32> {
        let mut left = Vec::with_capacity(count * BLOCK);
        for _ in 0..count {
            let t_us = 1_000_000 + self.frames * 1_000_000 / RATE;
            let timing = BlockTiming {
                callback_us: t_us,
                playback_us: t_us + 5_000,
            };
            self.parts.engine.process(&mut self.out, timing);
            self.frames += BLOCK as u64;
            left.extend(self.out.as_chunks::<2>().0.iter().map(|f| f[0]));
            self.parts.handle.drop_retired();
        }
        left
    }
}

fn first_sound(out: &[f32]) -> Option<usize> {
    out.iter().position(|v| v.abs() > 1e-6)
}

fn no_memory_was_taken() {
    assert_eq!(common::audio_block_counts(), (0, 0));
}

#[test]
fn while_the_song_plays_it_waits_for_the_next_beat() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::Play { from: 0 });
    let mut out = rig.blocks(4);
    rig.on_beat(0.5);
    out.extend(rig.blocks(BEAT * 3 / BLOCK));
    assert_eq!(
        first_sound(&out),
        Some(BEAT),
        "the first beat after it came"
    );
    no_memory_was_taken();
}

#[test]
fn with_the_song_stopped_it_sounds_at_once() {
    let mut rig = Rig::new();
    rig.on_beat(0.5);
    let out = rig.blocks(2);
    assert_eq!(first_sound(&out), Some(0));
    no_memory_was_taken();
}

#[test]
fn stopping_the_song_lets_it_in_at_once() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::Play { from: 0 });
    rig.blocks(4);
    rig.on_beat(0.5);
    assert_eq!(first_sound(&rig.blocks(8)), None);
    rig.send(EngineCommand::Stop { t_us: 0 });
    assert_eq!(first_sound(&rig.blocks(2)), Some(0));
    no_memory_was_taken();
}

#[test]
fn stop_sample_and_play_sample_send_back_what_waits() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::Play { from: 0 });
    rig.blocks(4);
    rig.on_beat(0.5);
    rig.send(EngineCommand::StopSample);
    assert_eq!(first_sound(&rig.blocks(BEAT * 2 / BLOCK)), None);

    rig.on_beat(0.5);
    assert!(rig.parts.handle.play_sample(Box::new(Level(0.25))).is_ok());
    let out = rig.blocks(BEAT * 2 / BLOCK);
    let level = out[BLOCK * 4];
    assert!(level > 1e-6, "the sample plays at once");
    assert!(
        out.iter().skip(BLOCK * 4).all(|v| (v - level).abs() < 1e-6),
        "and the one that waited never comes"
    );
    no_memory_was_taken();
}

#[test]
fn a_newer_one_takes_the_place_of_the_one_that_waits() {
    let mut rig = Rig::new();
    rig.send(EngineCommand::Play { from: 0 });
    rig.blocks(4);
    rig.on_beat(0.25);
    rig.blocks(2);
    rig.on_beat(0.5);
    let out = rig.blocks(BEAT / BLOCK + 4);
    let at = first_sound(&out).expect("it sounds on the beat");
    assert_eq!(at + 6 * BLOCK, BEAT);
    let quarter = rig.blocks(1)[0];
    let mut half = Rig::new();
    half.on_beat(0.5);
    let want = half.blocks(1)[0];
    assert!((quarter - want).abs() < 1e-6, "{quarter} {want}");
    no_memory_was_taken();
}
