use std::io;

use super::*;
use crate::audiofiles::wav::CacheWav;
use crate::settings::temp_dir;

const RATE: u32 = 48_000;

/// A note with falling harmonics, coming in and going out over 10 ms.
fn tone(note: f64, seconds: f64, amp: f64) -> Vec<f32> {
    let hz = 440.0 * 2f64.powf((note - 69.0) / 12.0);
    let n = (f64::from(RATE) * seconds) as usize;
    let fade = (0.01 * f64::from(RATE)) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let edge = (i.min(n - 1 - i) as f64 / fade as f64).min(1.0);
            let s: f64 = (1..=8)
                .map(|h| (2.0 * std::f64::consts::PI * hz * f64::from(h) * t).sin() / f64::from(h))
                .sum();
            (s * amp * edge) as f32
        })
        .collect()
}

fn line(notes: &[f64], seconds: f64, amp: f64) -> Vec<f32> {
    notes.iter().flat_map(|&n| tone(n, seconds, amp)).collect()
}

/// A bass line under a louder melody, half a second a note.
fn song_part() -> Vec<f32> {
    let bass = line(&[40.0, 43.0, 45.0, 38.0], 0.5, 0.3);
    let melody = line(&[72.0, 76.0, 79.0, 74.0], 0.5, 0.45);
    bass.iter().zip(&melody).map(|(a, b)| a + b).collect()
}

/// Mono files by uid.
struct Files(Vec<([u8; 16], Vec<f32>)>);

struct File(Vec<f32>);

impl PcmFile for File {
    fn frames(&self) -> u64 {
        self.0.len() as u64
    }
    fn channels(&self) -> u8 {
        1
    }
    fn read(&mut self, frame: u64, out: &mut [f32]) -> io::Result<usize> {
        let at = (frame as usize).min(self.0.len());
        let n = out.len().min(self.0.len() - at);
        out[..n].copy_from_slice(&self.0[at..at + n]);
        Ok(n)
    }
}

impl PcmStore for Files {
    fn open(&self, uid: &[u8; 16], _sample_rate: u32) -> Option<Box<dyn PcmFile>> {
        let (_, audio) = self.0.iter().find(|(u, _)| u == uid)?;
        Some(Box::new(File(audio.clone())))
    }
}

fn feed(uid: u8, start: u64, end: u64, file_frame: i64, file_end: i64) -> FeedClip {
    FeedClip {
        start,
        end,
        uid: [uid; 16],
        made: None,
        file_frame,
        file_end,
        lead: 0,
        tail: 0,
    }
}

fn ask(from: u64, to: u64, focus: Focus) -> EarAsk {
    EarAsk {
        from_audio: EarFrom::Clips(Vec::new()),
        rate: RATE,
        from,
        to,
        focus,
        find: true,
        speed: None,
        gain: 1.0,
    }
}

#[test]
fn a_tracks_part_is_read_where_its_clips_play() {
    let store = Files(vec![
        ([1; 16], vec![0.5; 1000]),
        ([2; 16], vec![-0.25; 1000]),
    ]);
    // Clip 1 plays file frames 100.. from song frame 2000 to 2300; clip 2 its whole file
    // from song frame 2500, and the file ends before the clip.
    let feeds = vec![feed(1, 2000, 2300, 100, 1000), feed(2, 2500, 4000, 0, 1000)];
    let never = AtomicBool::new(false);
    let [l, r] = read_part(&store, &EarAudio::Clips(feeds), RATE, 1900, 3700, &never).unwrap();
    assert_eq!(l.len(), 1800);
    assert_eq!(l, r);
    assert!(l[..100].iter().all(|s| *s == 0.0));
    assert!(l[100..400].iter().all(|s| *s == 0.5));
    assert!(l[400..600].iter().all(|s| *s == 0.0));
    assert!(l[600..1600].iter().all(|s| *s == -0.25));
    assert!(l[1600..].iter().all(|s| *s == 0.0));
}

#[test]
fn a_part_with_no_file_that_opens_does_not_read() {
    let store = Files(Vec::new());
    let never = AtomicBool::new(false);
    let feeds = EarAudio::Clips(vec![feed(7, 0, 1000, 0, 1000)]);
    assert_eq!(
        read_part(&store, &feeds, RATE, 0, 1000, &never),
        Err(EarProblem::Unreadable)
    );
    // No clip over the part: silence.
    let [l, _] = read_part(&store, &feeds, RATE, 2000, 3000, &never).unwrap();
    assert!(l.iter().all(|s| *s == 0.0));
    let stop = AtomicBool::new(true);
    let store = Files(vec![([7; 16], vec![0.1; 1000])]);
    assert_eq!(
        read_part(&store, &feeds, RATE, 0, 1000, &stop),
        Err(EarProblem::Stopped)
    );
}

#[test]
fn the_low_focus_finds_the_bass_of_a_clip_at_its_place_in_the_song() {
    let part = song_part();
    let len = part.len() as i64;
    let store = Files(vec![([3; 16], part)]);
    // The clip starts at song frame 48 000 (one second in); the part asked for starts half
    // a second before it.
    let audio = EarAudio::Clips(vec![feed(3, 48_000, 48_000 + len as u64, 0, len)]);
    let from = 24_000;
    let never = AtomicBool::new(false);
    for (focus, keys) in [
        (Focus::Low, [40, 43, 45, 38]),
        (Focus::Middle, [72, 76, 79, 74]),
    ] {
        let made = make(&store, &audio, &ask(from, from + 120_000, focus), &never).unwrap();
        assert_eq!(made.sound, None);
        let notes = made.notes.unwrap();
        for (k, key) in keys.iter().enumerate() {
            // Each note from 0.5 s on in the part, half a second long.
            let start = 24_000 + k as i64 * 24_000;
            let n = notes
                .iter()
                .find(|n| (n.from - start).abs() < 960)
                .unwrap_or_else(|| panic!("{focus:?}: no note at {start}: {notes:?}"));
            assert_eq!(n.note.round() as i32, *key, "{focus:?}: {notes:?}");
            assert!((n.to - (start + 24_000)).abs() < 960, "{focus:?}: {n:?}");
        }
    }
}

#[test]
fn the_part_heard_is_slower_and_as_long_as_the_speed_says() {
    let part = song_part();
    let len = part.len() as u64;
    let store = Files(vec![([3; 16], part.clone())]);
    let audio = EarAudio::Clips(vec![feed(3, 0, len, 0, len as i64)]);
    let never = AtomicBool::new(false);
    for (percent, want) in [(100u8, len), (50, 2 * len), (75, len * 4 / 3)] {
        let asked = EarAsk {
            find: false,
            speed: Some(percent),
            gain: 0.5,
            ..ask(0, len, Focus::All)
        };
        let made = make(&store, &audio, &asked, &never).unwrap();
        assert_eq!(made.notes, None);
        let sound = made.sound.unwrap();
        assert!(
            sound.frames().abs_diff(want as usize) <= 1,
            "{percent}: {}",
            sound.frames()
        );
        // The seam of the loop starts and ends at nothing.
        assert!(sound.left[0].abs() < 0.01 && sound.left[sound.frames() - 1].abs() < 0.01);
        let most = sound.left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(most > 0.1, "{percent}: {most}");
        if percent == 100 {
            // As it is, with the gain, but for the 5 ms at each end.
            for i in 240..part.len() - 240 {
                assert!((sound.left[i] - 0.5 * part[i]).abs() < 1e-6, "{i}");
                assert_eq!(sound.left[i], sound.right[i]);
            }
        }
    }
}

/// How long the longest part takes to be found and made heard at 50 %.
/// `cargo test -p meloet-core --release --lib earcopy::tests::time_of_30_seconds -- --ignored --nocapture`
#[test]
#[ignore]
fn time_of_30_seconds() {
    let part: Vec<f32> = (0..15).flat_map(|_| song_part()).collect();
    let len = part.len() as u64;
    let store = Files(vec![([3; 16], part)]);
    let audio = EarAudio::Clips(vec![feed(3, 0, len, 0, len as i64)]);
    let never = AtomicBool::new(false);
    for (focus, speed) in [
        (Focus::Low, None),
        (Focus::All, Some(50)),
        (Focus::All, Some(75)),
    ] {
        let asked = EarAsk {
            speed,
            find: speed.is_none(),
            ..ask(0, len, focus)
        };
        let at = std::time::Instant::now();
        make(&store, &audio, &asked, &never).unwrap();
        eprintln!("{focus:?} {speed:?}: {:?}", at.elapsed());
    }
}

#[test]
fn the_reference_is_read_from_the_songs_head() {
    let dir = temp_dir("r14earcopy-reference");
    let pcm = dir.join("好きな曲.wav");
    let mut wav = CacheWav::create(&pcm, RATE, 2).unwrap();
    let samples: Vec<f32> = (0..RATE as usize)
        .flat_map(|i| [i as f32 / 1e6, -0.5])
        .collect();
    wav.write(&samples).unwrap();
    wav.finish().unwrap();
    let never = AtomicBool::new(false);
    let audio = EarAudio::Reference { pcm: pcm.clone() };
    let [l, r] = read_part(&Files(Vec::new()), &audio, RATE, 1000, 50_000, &never).unwrap();
    assert_eq!(l.len(), 49_000);
    assert!((l[0] - 1000.0 / 1e6).abs() < 1e-4);
    assert!((l[46_999] - 47_999.0 / 1e6).abs() < 1e-4);
    // Past the reference's end: silence.
    assert!(l[47_000..].iter().all(|s| *s == 0.0));
    assert!((r[10] + 0.5).abs() < 1e-4);
    // Another rate than the engine's: not read.
    assert_eq!(
        read_part(&Files(Vec::new()), &audio, 44_100, 0, 100, &never),
        Err(EarProblem::Unreadable)
    );
}
