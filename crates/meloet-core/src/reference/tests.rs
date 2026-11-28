//! Round 13 P3: making the reference ready, with wav files the test writes.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::*;
use crate::settings::temp_dir;

/// A 1 kHz sine of `peak` on both sides, `seconds` long, as a float wav.
fn sine(path: &Path, rate: u32, channels: u8, seconds: f32, peak: f32) {
    let mut wav = CacheWav::create(path, rate, channels).unwrap();
    let frames = (seconds * rate as f32) as usize;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let s = peak * (TAU * 1_000.0 * i as f32 / rate as f32).sin();
            std::iter::repeat_n(s, usize::from(channels))
        })
        .collect();
    wav.write(&samples).unwrap();
    wav.finish().unwrap();
}

fn never() -> bool {
    false
}

#[test]
fn a_wav_at_the_rate_is_heard_from_where_it_is_and_measured() {
    let dir = temp_dir("r13p3-reference");
    let file = dir.as_path().join("好きな曲.wav");
    sine(&file, 48_000, 2, 4.0, 0.1);
    let ready = prepare(&file, 48_000, None, &never).unwrap();
    assert_eq!(ready.pcm, file);
    assert_eq!((ready.rate, ready.frames), (48_000, 192_000));
    // Both sides at 0.1 peak: a 1 kHz sine at full scale on both sides reads 0 LUFS.
    let lufs = ready.lufs.unwrap();
    assert!((lufs + 20.0).abs() < 0.2, "{lufs}");
    let peak = ready.true_peak.unwrap();
    assert!((peak + 20.0).abs() < 0.2, "{peak}");
    // Another file at the same place is another reference.
    let again = prepare(&file, 48_000, None, &never).unwrap();
    assert_eq!(again.uid, ready.uid);
    sine(&file, 48_000, 1, 3.0, 0.2);
    let other = prepare(&file, 48_000, None, &never).unwrap();
    assert_ne!(other.uid, ready.uid);
    assert_eq!(other.frames, 144_000);
    // A mono file is heard on both sides, and measured so.
    let lufs = other.lufs.unwrap();
    assert!((lufs + 13.98).abs() < 0.2, "{lufs}");
}

#[test]
fn another_rate_is_made_once_into_the_cache() {
    let dir = temp_dir("r13p3-reference");
    let cache = dir.as_path().join("cache");
    let file = dir.as_path().join("ref.wav");
    sine(&file, 44_100, 2, 2.0, 0.1);
    let ready = prepare(&file, 48_000, Some(&cache), &never).unwrap();
    assert!(ready.pcm.starts_with(cache.join(CACHE_REFERENCE)));
    assert_eq!(ready.frames, 96_000);
    let wav = WavPcm::open(&ready.pcm).unwrap();
    assert_eq!((wav.sample_rate(), wav.frames()), (48_000, 96_000));
    let lufs = ready.lufs.unwrap();
    assert!((lufs + 20.0).abs() < 0.2, "{lufs}");
    // The second time it is read from the cache, as it was.
    let modified = fs::metadata(&ready.pcm).unwrap().modified().unwrap();
    let again = prepare(&file, 48_000, Some(&cache), &never).unwrap();
    assert_eq!(again, ready);
    assert_eq!(
        fs::metadata(&again.pcm).unwrap().modified().unwrap(),
        modified
    );
    // Without a cache it cannot be heard.
    assert_eq!(
        prepare(&file, 48_000, None, &never),
        Err(Problem::Unreadable)
    );
}

#[test]
fn a_file_that_is_not_there_or_not_audio_says_so() {
    let dir = temp_dir("r13p3-reference");
    let cache = dir.as_path().join("cache");
    let gone = dir.as_path().join("ない.mp3");
    assert_eq!(
        prepare(&gone, 48_000, Some(&cache), &never),
        Err(Problem::Missing)
    );
    assert_eq!(
        prepare(dir.as_path(), 48_000, Some(&cache), &never),
        Err(Problem::Missing)
    );
    let text = dir.as_path().join("メモ.mp3");
    fs::write(&text, "これは音ではありません").unwrap();
    assert_eq!(
        prepare(&text, 48_000, Some(&cache), &never),
        Err(Problem::Unreadable)
    );
}

#[test]
fn a_reference_given_up_leaves_nothing_in_the_cache() {
    let dir = temp_dir("r13p3-reference");
    let cache = dir.as_path().join("cache");
    let file = dir.as_path().join("ref.wav");
    sine(&file, 44_100, 2, 2.0, 0.1);
    let stopped = AtomicBool::new(false);
    let stop = || stopped.swap(true, Relaxed);
    assert_eq!(
        prepare(&file, 48_000, Some(&cache), &stop),
        Err(Problem::Stopped)
    );
    let left: Vec<_> = (fs::read_dir(cache.join(CACHE_REFERENCE)).unwrap())
        .flatten()
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_gain_makes_the_reference_as_loud_as_the_song_without_passing_0_dbtp() {
    // Louder than the song: turned down.
    assert_eq!(
        match_gain_db(Some(-16.0), Some(-9.0), Some(-0.3)),
        Some(-7.0)
    );
    // Quieter: turned up only as far as its true peak lets it.
    assert_eq!(
        match_gain_db(Some(-8.0), Some(-14.0), Some(-3.0)),
        Some(3.0)
    );
    assert_eq!(
        match_gain_db(Some(-12.0), Some(-14.0), Some(-3.0)),
        Some(2.0)
    );
    // The song not measured yet: as loud as the publishing sites play.
    assert_eq!(match_gain_db(None, Some(-8.96), Some(-0.5)), Some(-5.0));
    // One decimal.
    assert_eq!(match_gain_db(Some(-12.04), Some(-9.0), None), Some(-3.0));
    // A silent reference has none.
    assert_eq!(match_gain_db(Some(-12.0), None, None), None);
    assert!((factor(-6.0) - 0.501_187).abs() < 1e-5);
}
