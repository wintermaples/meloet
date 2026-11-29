use std::sync::atomic::AtomicBool;

use meloet_stretch::Onset;

use super::*;
use crate::pcm::PcmFile;

const KEY: OnsetKey = OnsetKey {
    uid: [7; 16],
    first_frame: 44_100,
    frames: 88_200,
};

fn onset(frame: i64, strength: f32) -> Onset {
    Onset { frame, strength }
}

#[test]
fn onsets_are_in_frames_of_the_file_and_inside_the_take() {
    // Listened to at 48 kHz, a file of 44.1 kHz: 48 000 is the file's 44 100.
    let found = [
        onset(48_000, 1.0),
        onset(60_000, 0.5),
        onset(60_000, 0.4),
        onset(96_000, 0.8),
        onset(143_999, 0.3),
        onset(144_000, 0.9),
    ];
    let onsets = Onsets::new(&KEY, 48_000, 44_100, &found);
    // The same frame twice is one onset; one at the take's end is none.
    assert_eq!(onsets.frames, [44_100, 55_125, 88_200, 132_299]);
    assert_eq!(onsets.strengths, [1.0, 0.5, 0.8, 0.3]);
    // Too few for a tempo.
    assert_eq!(Onsets::new(&KEY, 48_000, 44_100, &found[..2]).tempo, None);

    assert_eq!(onsets.beside(44_100), Some((None, Some(55_125))));
    assert_eq!(onsets.beside(88_200), Some((Some(55_125), Some(132_299))));
    assert_eq!(onsets.beside(132_299), Some((Some(88_200), None)));
    assert_eq!(onsets.beside(88_201), None);
    assert_eq!(Onsets::default().beside(0), None);
}

#[test]
fn the_tempo_comes_with_them() {
    // Eighth notes at 100: every 14 400 frames of 48 kHz.
    let found: Vec<Onset> = (0..24).map(|i| onset(1_000 + i * 14_400, 1.0)).collect();
    let key = OnsetKey {
        uid: [7; 16],
        first_frame: 0,
        frames: 400_000,
    };
    let onsets = Onsets::new(&key, 48_000, 48_000, &found);
    assert_eq!(onsets.frames.len(), 24);
    assert!((onsets.tempo.unwrap() - 100.0).abs() < 0.05);
}

/// A file of two seconds of 48 kHz in memory: silence with a burst from each of `hits` on.
struct Hits(Vec<f32>);

impl Hits {
    fn new(hits: &[usize]) -> Hits {
        let mut audio = vec![0.0f32; 96_000];
        for &at in hits {
            for (i, s) in audio[at..].iter_mut().take(4_800).enumerate() {
                let t = i as f32 / 48_000.0;
                *s += 0.5 * (-t * 60.0).exp() * (t * 6_000.0).sin();
            }
        }
        Hits(audio)
    }
}

struct HitsFile(Vec<f32>);

impl PcmFile for HitsFile {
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

impl PcmStore for Hits {
    fn open(&self, uid: &[u8; 16], _sample_rate: u32) -> Option<Box<dyn PcmFile>> {
        (*uid == KEY.uid).then(|| Box::new(HitsFile(self.0.clone())) as Box<dyn PcmFile>)
    }
}

#[test]
fn a_range_of_a_file_is_listened_to() {
    let store = Hits::new(&[10_000, 30_000, 50_000, 80_000]);
    let ask = OnsetAsk {
        key: OnsetKey {
            uid: KEY.uid,
            first_frame: 20_000,
            frames: 40_000,
        },
        source_rate: 48_000,
        sample_rate: 48_000,
    };
    let never = AtomicBool::new(false);
    let OnsetsDone::Found(onsets) = listen(&store, &ask, &never) else {
        panic!("not found");
    };
    assert_eq!(onsets.frames.len(), 2, "{:?}", onsets.frames);
    assert!(onsets.frames[0].abs_diff(30_000) <= 96);
    assert!(onsets.frames[1].abs_diff(50_000) <= 96);

    // Another file, and a search that is given up.
    let other = OnsetAsk {
        key: OnsetKey {
            uid: [9; 16],
            ..ask.key
        },
        ..ask
    };
    assert_eq!(listen(&store, &other, &never), OnsetsDone::Unreadable);
    let stop = AtomicBool::new(true);
    assert_eq!(listen(&store, &ask, &stop), OnsetsDone::GivenUp);
}
