use std::f64::consts::TAU;
use std::sync::atomic::AtomicBool;

use meloet_protocol::VoicePitch;

use super::*;
use crate::pcm::PcmFile;

/// A track of one point every 480 frames at 48 kHz: 0.2 s of silence, 0.8 s at 60, 0.8 s at
/// 62, 0.2 s of silence.
fn track() -> PitchTrack {
    let mut notes = vec![f32::NAN; 20];
    notes.extend(vec![60.0f32; 80]);
    notes.extend(vec![62.0f32; 80]);
    notes.extend(vec![f32::NAN; 20]);
    PitchTrack {
        first: 0,
        hop: 480,
        notes,
    }
}

fn fix(from: u64, to: u64, cents: i16, flatten: u8) -> BlobFix {
    BlobFix {
        from,
        to,
        cents,
        flatten,
    }
}

fn ranges(blobs: &[VoiceBlob]) -> Vec<(u64, u64, i16, u8)> {
    (blobs.iter())
        .map(|b| (b.from, b.to, b.cents, b.flatten))
        .collect()
}

#[test]
fn the_blobs_found_and_a_fix_in_the_place_of_its_blob() {
    let voice = Voice::new(48_000, 48_000, track());
    let found = voice.shown(&[]);
    // Point 20 stands for the frames from 20 × 480 − 240 on.
    assert_eq!(
        ranges(&found),
        [(9_360, 47_760, 0, 0), (47_760, 86_160, 0, 0)]
    );
    assert_eq!((found[0].note, found[1].note), (60.0, 62.0));

    // A fix made from the second blob takes exactly its place, with its note as sung.
    let shown = voice.shown(&[fix(47_760, 86_160, -100, 40)]);
    assert_eq!(
        ranges(&shown),
        [(9_360, 47_760, 0, 0), (47_760, 86_160, -100, 40)]
    );
    assert_eq!(shown[1].note, 62.0);
    let both = [fix(9_360, 47_760, 0, 100), fix(47_760, 86_160, 1200, 0)];
    assert_eq!(
        ranges(&voice.shown(&both)),
        [(9_360, 47_760, 0, 100), (47_760, 86_160, 1200, 0)]
    );
}

#[test]
fn a_fix_whose_range_is_not_a_found_blobs_wins_over_what_it_covers() {
    let voice = Voice::new(48_000, 48_000, track());
    // Made when the audio was listened to at another rate: a little off at both ends. The
    // blob under it gives way, and its neighbour is cut back to the fix's edge.
    let shown = voice.shown(&[fix(9_300, 47_800, 50, 0)]);
    assert_eq!(
        ranges(&shown),
        [(9_300, 47_800, 50, 0), (47_800, 86_160, 0, 0)]
    );
    assert_eq!(shown[0].note, 60.0);
    // A fix that reaches into the end of the first blob.
    let shown = voice.shown(&[fix(40_000, 86_160, 0, 10)]);
    assert_eq!(
        ranges(&shown),
        [(9_360, 40_000, 0, 0), (40_000, 86_160, 0, 10)]
    );
    // The mean of what was sung in the fix's range: 16 points at 60 and 80 at 62.
    assert!((shown[1].note - (16.0 * 60.0 + 80.0 * 62.0) / 96.0).abs() < 1e-3);
    // A fix where nothing is sung is shown with no note.
    let shown = voice.shown(&[fix(0, 4_800, 100, 0)]);
    assert_eq!(shown.len(), 3);
    assert!(shown[0].note.is_nan());
}

#[test]
fn frames_are_of_the_file_whatever_rate_it_was_listened_to_at() {
    // A file of 44.1 kHz listened to at 48 kHz.
    let voice = Voice::new(48_000, 44_100, track());
    let shown = voice.shown(&[]);
    assert_eq!(ranges(&shown)[0], (8_600, 43_880, 0, 0));
    let bytes = voice.encode(7, &[fix(8_600, 43_880, -200, 0)]);
    let back = VoicePitch::decode(&bytes).unwrap();
    assert_eq!((back.take, back.first, back.hop), (7, 0.0, 441.0));
    assert_eq!(back.notes.len(), 200);
    assert!(back.notes[0].is_nan());
    assert_eq!(back.notes[20], 60.0);
    assert_eq!(back.blobs.len(), 2);
    assert_eq!(
        (back.blobs[0].from, back.blobs[0].to, back.blobs[0].cents),
        (8_600, 43_880, -200)
    );
    assert_eq!(back.blobs[0].note, 60.0);
}

struct Tone {
    rate: f64,
    frames: u64,
}

impl PcmFile for Tone {
    fn channels(&self) -> u8 {
        1
    }
    fn frames(&self) -> u64 {
        self.frames
    }
    fn read(&mut self, frame: u64, out: &mut [f32]) -> io::Result<usize> {
        let n = (out.len() as u64).min(self.frames.saturating_sub(frame)) as usize;
        for (i, s) in out[..n].iter_mut().enumerate() {
            let t = (frame + i as u64) as f64 / self.rate;
            // 220 Hz (A3, note 57) with a few harmonics.
            *s = (1..=6)
                .map(|h| (TAU * 220.0 * f64::from(h) * t).sin() / f64::from(h))
                .sum::<f64>() as f32
                * 0.3;
        }
        Ok(n)
    }
}

struct Store;

impl PcmStore for Store {
    fn open(&self, uid: &[u8; 16], sample_rate: u32) -> Option<Box<dyn PcmFile>> {
        (uid[0] == 9).then(|| {
            Box::new(Tone {
                rate: f64::from(sample_rate),
                frames: u64::from(sample_rate) * 2,
            }) as Box<dyn PcmFile>
        })
    }
}

#[test]
fn the_voice_of_a_take_is_found_in_its_audio() {
    let ask = |uid: u8, first_frame, frames| VoiceAsk {
        key: VoiceKey {
            uid: [uid; 16],
            first_frame,
            frames,
        },
        source_rate: 44_100,
        sample_rate: 48_000,
    };
    let stop = AtomicBool::new(false);
    // The second second of the file, in frames of the file's own rate.
    let VoiceDone::Found(voice) = listen(&Store, &ask(9, 44_100, 44_100), &stop) else {
        panic!("not found");
    };
    assert_eq!((voice.sample_rate, voice.source_rate), (48_000, 44_100));
    assert_eq!(voice.track.first, 48_000);
    assert_eq!(voice.track.notes.len(), 101);
    let shown = voice.shown(&[]);
    assert_eq!(shown.len(), 1);
    assert!((shown[0].note - 57.0).abs() < 0.05, "{}", shown[0].note);
    // From the take's first frame (half a point before it) to the file's end.
    assert!(shown[0].from.abs_diff(44_100) <= 441, "{}", shown[0].from);
    assert!(shown[0].to.abs_diff(88_200) <= 2_000, "{}", shown[0].to);

    assert_eq!(
        listen(&Store, &ask(1, 0, 44_100), &stop),
        VoiceDone::Unreadable
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        listen(&Store, &ask(9, 0, 88_200), &stop),
        VoiceDone::GivenUp
    );
}

/// Round 14 R9: two sung phrases (0.5–1.0 s and 1.3–1.7 s of a file at 48 kHz), the first
/// with five samples at the top and, later, two.
struct Phrases;

impl PcmFile for Phrases {
    fn channels(&self) -> u8 {
        1
    }
    fn frames(&self) -> u64 {
        96_000
    }
    fn read(&mut self, frame: u64, out: &mut [f32]) -> io::Result<usize> {
        let n = (out.len() as u64).min(96_000u64.saturating_sub(frame)) as usize;
        for (i, s) in out[..n].iter_mut().enumerate() {
            let f = frame + i as u64;
            let t = f as f64 / 48_000.0;
            let sung = (0.5..1.0).contains(&t) || (1.3..1.7).contains(&t);
            *s = match f {
                36_000..36_005 | 43_200..43_202 => 1.0,
                _ if sung => ((TAU * 220.0 * t).sin() * 0.5) as f32,
                _ => 0.0,
            };
        }
        Ok(n)
    }
}

struct PhraseStore;

impl PcmStore for PhraseStore {
    fn open(&self, _: &[u8; 16], _: u32) -> Option<Box<dyn PcmFile>> {
        Some(Box::new(Phrases))
    }
}

#[test]
fn the_words_and_the_clipped_places_are_found_with_the_pitch() {
    let ask = VoiceAsk {
        key: VoiceKey {
            uid: [3; 16],
            first_frame: 0,
            frames: 96_000,
        },
        source_rate: 48_000,
        sample_rate: 48_000,
    };
    let VoiceDone::Found(voice) = listen(&PhraseStore, &ask, &AtomicBool::new(false)) else {
        panic!("not found");
    };
    assert_eq!(voice.clipped, vec![36_000]);
    assert_eq!(voice.words.len(), 2, "{:?}", voice.words);
    for (&(a, b), (from, to)) in voice.words.iter().zip([(24_000, 48_000), (62_400, 81_600)]) {
        assert!(a.abs_diff(from) <= 480 && b.abs_diff(to) <= 960, "{a}..{b}");
    }
}
