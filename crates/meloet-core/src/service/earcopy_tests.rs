//! Round 14 E12 on the playing side: the ear-copy desk's part on the engine's sample seat,
//! heard again and again, and stopped. The test stands in for the stream and calls the
//! engine's blocks.

use meloet_engine::BlockTiming;
use meloet_sound::material::MaterialSound;

use super::*;
use crate::play::Play;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
const LOOP: usize = 1_000;

fn audio() -> Audio {
    let mut play = Play::new(false, 1);
    let parts = Engine::new(EngineConfig::default());
    let mut audio = Audio::new(
        parts.engine,
        parts.handle,
        false,
        Library::open(Vec::new(), Box::new(|_, _| {})),
        Sf2Store::open(None, Box::new(|_| {})),
        play.engine_seats(),
        (BLOCK as u32, RATE),
    );
    audio.open_by_hand(RATE);
    let mut effects = Vec::new();
    play.stream_opened(&mut effects);
    for effect in effects {
        if let crate::state::Effect::Engine(op) = effect {
            audio.op(op);
        }
    }
    audio
}

fn blocks(audio: &mut Audio, count: usize) -> Vec<f32> {
    let mut left = Vec::with_capacity(count * BLOCK);
    for _ in 0..count {
        let mut out = vec![0.0f32; BLOCK * 2];
        let engine = audio.engine.as_mut().expect("the test is the stream");
        engine.process(&mut out, BlockTiming::default());
        audio.handle.drop_retired();
        left.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
    }
    left
}

#[test]
fn the_part_is_heard_again_and_again_until_the_seat_is_emptied() {
    let mut audio = audio();
    let wave: Vec<f32> = (0..LOOP)
        .map(|i| 0.2 * (std::f32::consts::TAU * 3.0 * i as f32 / LOOP as f32).sin())
        .collect();
    audio.play_ear_copy(Arc::new(MaterialSound::new(wave.clone(), wave)));
    let heard = blocks(&mut audio, 40);
    // Once the seat's fade is over, what comes out repeats every `LOOP` frames.
    for k in 2 * LOOP..heard.len() - LOOP {
        assert!((heard[k] - heard[k + LOOP]).abs() < 1e-4, "{k}");
    }
    assert!(heard[2 * LOOP..].iter().any(|s| s.abs() > 0.1));

    audio.op(EngineOp::StopSample);
    let after = blocks(&mut audio, 20);
    assert!(after[BLOCK * 10..].iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn nothing_is_put_on_the_seat_without_a_stream() {
    let mut play = Play::new(false, 1);
    let parts = Engine::new(EngineConfig::default());
    let mut audio = Audio::new(
        parts.engine,
        parts.handle,
        false,
        Library::open(Vec::new(), Box::new(|_, _| {})),
        Sf2Store::open(None, Box::new(|_| {})),
        play.engine_seats(),
        (BLOCK as u32, RATE),
    );
    audio.play_ear_copy(Arc::new(MaterialSound::new(vec![0.5; 10], vec![0.5; 10])));
    audio.open_by_hand(RATE);
    assert!(blocks(&mut audio, 4).iter().all(|s| *s == 0.0));
}
