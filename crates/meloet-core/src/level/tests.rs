use std::io;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::pcm::PcmFile;

const KEY: LevelKey = LevelKey {
    uid: [5; 16],
    first_frame: 0,
    frames: 192_000,
};

fn ask(into: LevelInto) -> EvenLevelAsk {
    EvenLevelAsk {
        strength: 100,
        most_db: 12.0,
        target_db: None,
        into,
    }
}

fn word(from: f64, to: f64, db: f64) -> ClipWord {
    ClipWord { from, to, db }
}

/// Four seconds of 48 kHz in memory: 1 kHz tones at the levels of `words` (start and end
/// in seconds, peak level), silence between.
struct Sung(Vec<f32>);

impl Sung {
    fn new(words: &[(f64, f64, f32)]) -> Sung {
        let mut audio = vec![0.0f32; 192_000];
        for &(from, to, peak) in words {
            let (a, b) = ((from * 48_000.0) as usize, (to * 48_000.0) as usize);
            for (i, s) in audio[a..b].iter_mut().enumerate() {
                *s = peak * (i as f32 * std::f32::consts::TAU * 1_000.0 / 48_000.0).sin();
            }
        }
        Sung(audio)
    }
}

struct SungFile(Vec<f32>);

impl PcmFile for SungFile {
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

impl PcmStore for Sung {
    fn open(&self, uid: &[u8; 16], _sample_rate: u32) -> Option<Box<dyn PcmFile>> {
        (*uid == KEY.uid).then(|| Box::new(SungFile(self.0.clone())) as Box<dyn PcmFile>)
    }
}

#[test]
fn a_tone_reads_as_its_loudness() {
    // A 1 kHz sine of 0.5 in one channel: −6.02 dB of power −3.01, K-weighting near +0.69 at
    // 1 kHz, and the −0.691 of BS.1770.
    let tone: Vec<f32> = (0..48_000)
        .map(|i| 0.5 * (i as f32 * std::f32::consts::TAU * 1_000.0 / 48_000.0).sin())
        .collect();
    let mut meter = HopMeter::new(48_000.0, 1, 480);
    meter.feed(&[&tone[..24_000]]);
    meter.feed(&[&tone[24_000..]]);
    let levels = meter.done();
    assert_eq!(levels.len(), 100);
    let settled = levels[20];
    assert!((settled - (-9.03)).abs() < 0.2, "{settled}");
    assert!(levels[20..].iter().all(|l| (l - settled).abs() < 0.05));
    // Silence is very low, but a number.
    let mut quiet = HopMeter::new(48_000.0, 2, 480);
    quiet.feed(&[&[0.0; 960], &[0.0; 960]]);
    assert!(quiet.done().iter().all(|l| *l < -150.0));
}

#[test]
fn words_end_at_pauses_and_short_dips_do_not_cut_them() {
    let mut levels = vec![-120.0; 200];
    // A word of 300 ms at −20, a dip of 40 ms in it, a pause of 100 ms, a word of 200 ms at
    // −30, a click of 50 ms (too short), and a quiet word that is under the loud parts by
    // more than 30 dB (not a word).
    for l in &mut levels[10..40] {
        *l = -20.0;
    }
    for l in &mut levels[25..29] {
        *l = -70.0;
    }
    for l in &mut levels[50..70] {
        *l = -30.0;
    }
    for l in &mut levels[90..95] {
        *l = -20.0;
    }
    for l in &mut levels[120..160] {
        *l = -55.0;
    }
    let words = words_of(&levels);
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!((words[0].0, words[0].1), (10, 40));
    assert!((words[0].2 - (-20.0)).abs() < 1e-9);
    assert_eq!((words[1].0, words[1].1), (50, 70));
    assert!((words[1].2 - (-30.0)).abs() < 1e-9);
    assert!(words_of(&[]).is_empty());
    assert!(words_of(&[-120.0; 50]).is_empty());
}

#[test]
fn a_word_counts_its_loud_parts() {
    // A loud start and a long soft end: the end is under the top by more than 10 dB.
    let mut levels = vec![-120.0; 60];
    for l in &mut levels[0..10] {
        *l = -10.0;
    }
    for l in &mut levels[10..50] {
        *l = -25.0;
    }
    let words = words_of(&levels);
    assert_eq!(words.len(), 1);
    assert!((words[0].2 - (-10.0)).abs() < 1e-9);
}

#[test]
fn the_words_of_a_file_are_found_in_its_own_frames() {
    let store = Sung::new(&[(0.5, 1.0, 0.5), (1.5, 2.2, 0.125), (3.0, 3.6, 0.25)]);
    let ask = LevelFileAsk {
        key: KEY,
        source_rate: 44_100,
        sample_rate: 48_000,
    };
    let never = AtomicBool::new(false);
    let LevelDone::Found(words) = listen(&store, &ask, &never) else {
        panic!("not found");
    };
    assert_eq!(words.len(), 3, "{words:?}");
    // At the file's own rate (44.1 kHz), within a point of 10 ms.
    let near = |frame: u64, s: f64| (frame as f64 - s * 44_100.0).abs() <= 441.0 + 1.0;
    assert!(
        near(words[0].from, 0.5) && near(words[0].to, 1.0),
        "{words:?}"
    );
    assert!(
        near(words[1].from, 1.5) && near(words[1].to, 2.2),
        "{words:?}"
    );
    assert!(
        near(words[2].from, 3.0) && near(words[2].to, 3.6),
        "{words:?}"
    );
    // 12 dB and 6 dB apart, as the tones are.
    assert!((words[0].db - words[1].db - 12.04).abs() < 0.2, "{words:?}");
    assert!((words[0].db - words[2].db - 6.02).abs() < 0.2, "{words:?}");

    let other = LevelFileAsk {
        key: LevelKey {
            uid: [9; 16],
            ..KEY
        },
        ..ask
    };
    assert_eq!(listen(&store, &other, &never), LevelDone::Unreadable);
    assert_eq!(
        listen(&store, &ask, &AtomicBool::new(true)),
        LevelDone::GivenUp
    );
}

#[test]
fn words_go_toward_the_middle_by_the_strength_and_no_further_than_the_limit() {
    let words = [
        word(0.0, 100.0, -20.0),
        word(200.0, 300.0, -26.0),
        word(400.0, 500.0, -14.0),
        word(600.0, 700.0, -38.0),
    ];
    // The middle is −26 (the lower of the two middle ones).
    assert_eq!(
        changes(&words, &ask(LevelInto::Clip), None),
        [-6.0, 0.0, -12.0, 12.0]
    );
    let half = EvenLevelAsk {
        strength: 50,
        most_db: 4.0,
        ..ask(LevelInto::Clip)
    };
    assert_eq!(changes(&words, &half, None), [-3.0, 0.0, -4.0, 4.0]);
    let toward = EvenLevelAsk {
        target_db: Some(-18.0),
        ..ask(LevelInto::Clip)
    };
    assert_eq!(changes(&words, &toward, None), [2.0, 8.0, -4.0, 12.0]);
    // A limit out of the range is put inside it.
    let wide = EvenLevelAsk {
        most_db: 99.0,
        ..ask(LevelInto::Clip)
    };
    assert_eq!(changes(&words, &wide, None)[3], 12.0);
    assert!(changes(&[], &ask(LevelInto::Clip), None).is_empty());
}

#[test]
fn into_the_lane_the_target_follows_the_accompaniment() {
    let words = [
        word(0.0, 100.0, -20.0),
        word(200.0, 300.0, -20.0),
        word(400.0, 500.0, -20.0),
    ];
    // The voice is 4 dB over the accompaniment in the middle; where it gets louder, so does
    // the voice.
    let beside = [-24.0, -20.0, -28.0];
    assert_eq!(
        changes(&words, &ask(LevelInto::TrackVolume), Some(&beside)),
        [0.0, 4.0, -4.0]
    );
    let over = EvenLevelAsk {
        target_db: Some(6.0),
        ..ask(LevelInto::TrackVolume)
    };
    assert_eq!(changes(&words, &over, Some(&beside)), [2.0, 6.0, -2.0]);
}

#[test]
fn the_accompaniment_around_a_word() {
    let parts: Vec<(f64, f64, f64)> = (0..40)
        .map(|i| {
            let at = f64::from(i) * 0.1;
            // 1.0 (0 dB) for the first two seconds, then 0.01 (−20 dB).
            (at, at + 0.1, if i < 20 { 1.0 } else { 0.01 })
        })
        .collect();
    let beside = beside_words(&[(0.5, 0.6), (3.5, 3.6)], &parts, 0.4);
    assert!(beside[0].abs() < 1e-9, "{beside:?}");
    assert!((beside[1] - (-20.0)).abs() < 1e-9, "{beside:?}");
    // Where nothing plays, 20 dB under the middle of the parts.
    let silent: Vec<(f64, f64, f64)> = (0..10)
        .map(|i| {
            let at = f64::from(i) * 0.1;
            (at, at + 0.1, if i < 8 { 1.0 } else { 0.0 })
        })
        .collect();
    assert!((beside_words(&[(0.95, 0.99)], &silent, 0.02)[0] - (-20.0)).abs() < 1e-9);
}

#[test]
fn the_line_is_flat_over_each_word_and_one_stretch_for_the_same_change() {
    let words = [
        word(100.0, 400.0, -20.0),
        word(500.0, 900.0, -20.0),
        word(950.4, 1_200.0, -20.0),
        word(1_200.0, 1_500.0, -20.0),
    ];
    let points = level_points(&words, &[3.0, 3.0, -2.5, 1.0], 1_400);
    let pt = |tick: u64, db: f64| LevelPoint {
        tick,
        gain: ClipGain::from_db(db).unwrap(),
    };
    assert_eq!(
        points,
        [
            pt(100, 3.0),
            pt(900, 3.0),
            pt(950, -2.5),
            pt(1_200, -2.5),
            pt(1_201, 1.0),
            pt(1_400, 1.0),
        ]
    );
    assert!(meloet_model::level_is_valid(&points, 1_400));
    assert!(level_points(&[], &[], 100).is_empty());
}
