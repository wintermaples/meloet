//! Round 13 P3 on the playing side, all of it but the device: a file made ready by
//! `crate::reference::prepare`, the store that opens it, the read-ahead thread that fills
//! its ring, and the engine that plays it in place of the song. The test stands in for the
//! stream and calls the engine's blocks.

use std::f32::consts::TAU;
use std::time::Instant;

use meloet_engine::BlockTiming;

use super::*;
use crate::audiofiles::wav::CacheWav;
use crate::play::Play;
use crate::reference::prepare;
use crate::settings::temp_dir;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;

fn wave(frame: usize) -> f32 {
    0.25 * (TAU * 440.0 * frame as f32 / RATE as f32).sin()
}

fn audio(store: Arc<AudioStore>) -> Audio {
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
    )
    .with_store(store);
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

fn block(audio: &mut Audio) -> Vec<f32> {
    let mut out = vec![0.0f32; BLOCK * 2];
    let engine = audio.engine.as_mut().expect("the test is the stream");
    engine.process(&mut out, BlockTiming::default());
    audio.handle.drop_retired();
    out.as_chunks::<2>().0.iter().map(|f| f[0]).collect()
}

/// Three seconds of [`wave`] turned by `gain`, in both channels.
fn write(file: &std::path::Path, gain: f32) {
    let mut wav = CacheWav::create(file, RATE, 2).unwrap();
    let samples: Vec<f32> = (0..RATE as usize * 3)
        .flat_map(|i| [wave(i) * gain, wave(i) * gain])
        .collect();
    wav.write(&samples).unwrap();
    wav.finish().unwrap();
}

#[test]
fn a_reference_made_ready_is_heard_from_the_songs_head_in_place_of_the_song() {
    let dir = temp_dir("r13p3-playing");
    let file = dir.join("好きな曲.wav");
    write(&file, 1.0);
    let store = Arc::new(AudioStore::new(None).with_cache(Some(dir.join("cache"))));
    let mut audio = audio(store);
    let prepared = prepare(&file, RATE, Some(&dir.join("cache")), &|| false).unwrap();
    audio.set_reference(Some(prepared));
    audio.command(EngineCommand::SetReference {
        on: true,
        gain: 0.5,
    });
    // Standing still, the ring fills from the song's head; nothing is heard.
    let until = Instant::now() + Duration::from_secs(10);
    while audio.readahead.stats().frames.load(Relaxed) < u64::from(RATE) {
        assert!(
            Instant::now() < until,
            "the read-ahead thread fills the ring"
        );
        assert!(block(&mut audio).iter().all(|&s| s == 0.0));
        std::thread::sleep(Duration::from_millis(5));
    }
    audio.op(EngineOp::Play { from: 0 });
    let heard: Vec<f32> = (0..40).flat_map(|_| block(&mut audio)).collect();
    // From the first frame it comes in over 10 ms, then it is the file at its gain.
    for (n, &got) in heard.iter().enumerate().skip(480) {
        assert!((got - wave(n) * 0.5).abs() < 1e-6, "frame {n}: {got}");
    }
    assert!(heard[..480].iter().any(|&s| s != 0.0));
    // Another file while it is heard, then none: each goes out over 10 ms, never at once.
    let other = dir.join("もう一曲.wav");
    write(&other, 0.5);
    let prepared = prepare(&other, RATE, Some(&dir.join("cache")), &|| false).unwrap();
    audio.set_reference(Some(prepared));
    let mut other: Vec<f32> = Vec::new();
    for _ in 0..40 {
        other.extend(block(&mut audio));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(other[other.len() - 480..].iter().any(|&s| s.abs() > 0.05));
    audio.set_reference(None);
    let after: Vec<f32> = (0..8).flat_map(|_| block(&mut audio)).collect();
    assert!(after[960..].iter().all(|&s| s == 0.0));
    let all: Vec<f32> = [heard, other, after].concat();
    // The wave itself moves by less than 0.01 from frame to frame.
    for (n, pair) in all.windows(2).enumerate() {
        assert!((pair[1] - pair[0]).abs() < 0.01, "frame {n}: {pair:?}");
    }
}
