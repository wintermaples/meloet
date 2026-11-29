use std::convert::Infallible;

use super::*;

const RATE: u32 = 48_000;

/// A small deterministic noise source.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

/// A plucked note: a sine that starts at once and dies away.
fn pluck(into: &mut [f32], at: usize, hz: f32, level: f32) {
    for (i, s) in into[at..].iter_mut().take(RATE as usize / 4).enumerate() {
        let t = i as f32 / RATE as f32;
        *s += level * (-t * 18.0).exp() * (std::f32::consts::TAU * hz * t).sin();
    }
}

/// A drum-like hit: a burst of noise that dies away fast.
fn hit(into: &mut [f32], at: usize, level: f32, noise: &mut Noise) {
    for (i, s) in into[at..].iter_mut().take(RATE as usize / 10).enumerate() {
        let t = i as f32 / RATE as f32;
        *s += level * (-t * 60.0).exp() * noise.next();
    }
}

fn frames_of(onsets: &[Onset]) -> Vec<i64> {
    onsets.iter().map(|o| o.frame).collect()
}

/// Each of `want` is found within `ms`, and nothing else is.
fn assert_found(onsets: &[Onset], want: &[usize], ms: f64) {
    let near = (f64::from(RATE) * ms / 1000.0) as i64;
    assert_eq!(onsets.len(), want.len(), "{:?} {want:?}", frames_of(onsets));
    for (o, &w) in onsets.iter().zip(want) {
        assert!((o.frame - w as i64).abs() <= near, "{} for {w}", o.frame);
        assert!(o.strength > 0.0 && o.strength <= 1.0);
    }
}

#[test]
fn hits_and_plucks_are_found_where_they_begin() {
    let mut noise = Noise(7);
    let mut audio = vec![0.0f32; 4 * RATE as usize];
    let at: Vec<usize> = vec![4_800, 30_000, 52_345, 80_000, 101_111, 150_000];
    for (i, &a) in at.iter().enumerate() {
        match i % 2 {
            0 => hit(&mut audio, a, 0.5, &mut noise),
            _ => pluck(&mut audio, a, 220.0 * (1 + i) as f32, 0.4),
        }
    }
    let found = onsets_of(&audio, RATE);
    assert_found(&found, &at, 2.0);
    // In order, and the strongest has strength 1.
    assert!(found.windows(2).all(|w| w[0].frame < w[1].frame));
    assert!(found.iter().any(|o| o.strength == 1.0));
}

#[test]
fn a_sound_that_starts_with_the_audio_is_an_onset() {
    let mut audio = vec![0.0f32; RATE as usize];
    pluck(&mut audio, 0, 330.0, 0.5);
    pluck(&mut audio, 24_000, 440.0, 0.5);
    assert_found(&onsets_of(&audio, RATE), &[0, 24_000], 2.0);
}

#[test]
fn silence_a_steady_tone_and_steady_noise_have_none_after_their_start() {
    assert_eq!(onsets_of(&vec![0.0; 2 * RATE as usize], RATE), []);
    assert_eq!(onsets_of(&[], RATE), []);
    assert_eq!(onsets_of(&[0.5; 100], RATE), []);

    let tone: Vec<f32> = (0..2 * RATE)
        .map(|i| 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin())
        .collect();
    assert_found(&onsets_of(&tone, RATE), &[0], 2.0);

    let mut noise = Noise(99);
    for level in [0.02, 0.2, 0.7] {
        for _ in 0..8 {
            let hiss: Vec<f32> = (0..4 * RATE).map(|_| level * noise.next()).collect();
            assert_found(&onsets_of(&hiss, RATE), &[0], 2.0);
        }
    }

    // Rustle far below the knee is not a sound.
    let quiet: Vec<f32> = (0..2 * RATE).map(|_| 0.0005 * noise.next()).collect();
    assert_eq!(onsets_of(&quiet, RATE), []);
}

#[test]
fn a_hit_over_a_held_note_is_found_and_samples_that_are_no_numbers_are_silence() {
    let mut noise = Noise(3);
    let mut audio: Vec<f32> = (0..2 * RATE)
        .map(|i| 0.1 * (std::f32::consts::TAU * 110.0 * i as f32 / RATE as f32).sin())
        .collect();
    hit(&mut audio, 48_000, 0.6, &mut noise);
    audio[70_000] = f32::NAN;
    audio[70_001] = f32::INFINITY;
    let found = onsets_of(&audio, RATE);
    assert_found(&found, &[0, 48_000], 2.0);
    assert!(found.iter().all(|o| o.strength.is_finite()));
}

#[test]
fn two_hits_nearer_than_forty_ms_are_one() {
    let mut noise = Noise(5);
    let mut audio = vec![0.0f32; RATE as usize];
    hit(&mut audio, 10_000, 0.5, &mut noise);
    hit(&mut audio, 10_000 + 960, 0.5, &mut noise);
    hit(&mut audio, 30_000, 0.5, &mut noise);
    let found = onsets_of(&audio, RATE);
    assert_eq!(found.len(), 2, "{:?}", frames_of(&found));
    assert!((found[0].frame - 10_000).abs() <= 96 || (found[0].frame - 10_960).abs() <= 96);
}

#[test]
fn pieces_of_any_length_give_what_the_whole_gives() {
    let mut noise = Noise(11);
    let mut audio = vec![0.0f32; 2 * RATE as usize];
    for a in [1_000, 20_000, 44_000, 70_001] {
        hit(&mut audio, a, 0.4, &mut noise);
    }
    let whole = onsets_of(&audio, RATE);
    assert_eq!(whole.len(), 4);
    for piece in [1, 7, 480, 4096, 50_000] {
        let mut finder = OnsetFinder::new(RATE);
        for chunk in audio.chunks(piece) {
            finder.push(chunk);
        }
        assert_eq!(finder.finish(), whole, "{piece}");
    }
}

#[test]
fn a_range_of_a_file_in_stereo_and_a_cancel() {
    let mut noise = Noise(21);
    let mut audio = vec![0.0f32; 3 * RATE as usize];
    for a in [10_000, 60_000, 100_000, 130_000] {
        hit(&mut audio, a, 0.5, &mut noise);
    }
    // The left channel only: half as loud once mixed.
    let read = |start: i64, into: &mut [&mut [f32]]| -> Result<(), Infallible> {
        for (c, channel) in into.iter_mut().enumerate() {
            for (i, s) in channel.iter_mut().enumerate() {
                let at = start + i as i64;
                let inside = c == 0 && at >= 0 && (at as usize) < audio.len();
                *s = if inside { audio[at as usize] } else { 0.0 };
            }
        }
        Ok(())
    };
    let never = AtomicBool::new(false);
    let mut parts = Vec::new();
    let found = find_onsets(RATE, 2, 40_000, 120_000, read, |p| parts.push(p), &never).unwrap();
    assert_found(&found, &[60_000, 100_000], 2.0);
    assert_eq!(parts.last(), Some(&1.0));
    assert!(parts.windows(2).all(|w| w[0] <= w[1]));

    let stop = AtomicBool::new(true);
    let got = find_onsets(RATE, 2, 0, 120_000, read, |_| {}, &stop);
    assert_eq!(got, Err(RenderError::Cancelled));
    // Nothing to look at.
    assert_eq!(
        find_onsets(RATE, 2, 500, 500, read, |_| {}, &never),
        Ok(vec![])
    );
    assert_eq!(
        find_onsets(RATE, 0, 0, 500, read, |_| {}, &never),
        Ok(vec![])
    );
}

/// Onsets every `steps[i]` sixteenths at `bpm`, from `first` seconds on.
fn pattern(bpm: f64, first: f64, steps: &[u32], count: usize) -> Vec<Onset> {
    let sixteenth = 60.0 / bpm / 4.0;
    let mut n = 0u32;
    (0..count)
        .map(|i| {
            let frame = ((first + f64::from(n) * sixteenth) * f64::from(RATE)).round() as i64;
            n += steps[i % steps.len()];
            Onset {
                frame,
                strength: if i % 4 == 0 { 1.0 } else { 0.6 },
            }
        })
        .collect()
}

#[test]
fn the_tempo_of_a_steady_pattern_is_guessed() {
    // Quarter notes, eighths, a pattern with gaps: each at a tempo of the octave.
    for (bpm, steps) in [
        (92.4, &[4u32][..]),
        (100.0, &[2][..]),
        (75.5, &[4, 2, 2, 4, 4][..]),
        (119.0, &[2, 2, 4][..]),
        (61.0, &[4, 4, 2, 6][..]),
    ] {
        let got = guess_tempo(&pattern(bpm, 0.37, steps, 48), RATE).unwrap();
        assert!((got - bpm).abs() < 0.05, "{got} for {bpm}");
    }
    // Twice or half as fast is the same answer.
    let fast = guess_tempo(&pattern(184.8, 0.0, &[4], 64), RATE).unwrap();
    assert!((fast - 92.4).abs() < 0.05, "{fast}");
    let slow = guess_tempo(&pattern(46.2, 0.0, &[4], 24), RATE).unwrap();
    assert!((slow - 92.4).abs() < 0.05, "{slow}");
}

#[test]
fn a_played_pattern_a_little_off_the_grid_still_has_its_tempo() {
    let mut noise = Noise(42);
    let mut onsets = pattern(96.0, 1.0, &[2, 2, 4, 2, 6], 80);
    for o in &mut onsets {
        // Up to 12 ms early or late.
        o.frame += (noise.next() * 0.012 * RATE as f32) as i64;
    }
    let got = guess_tempo(&onsets, RATE).unwrap();
    assert!((got - 96.0).abs() < 0.3, "{got}");
}

#[test]
fn no_tempo_from_few_onsets_or_from_onsets_with_no_beat() {
    assert_eq!(guess_tempo(&[], RATE), None);
    assert_eq!(guess_tempo(&pattern(100.0, 0.0, &[4], 3), RATE), None);
    assert_eq!(guess_tempo(&pattern(100.0, 0.0, &[4], 16), 0), None);
    let mut noise = Noise(1234);
    let mut at = 0.0f64;
    let scattered: Vec<Onset> = (0..60)
        .map(|_| {
            at += 0.11 + 0.9 * f64::from(noise.next().abs());
            Onset {
                frame: (at * f64::from(RATE)) as i64,
                strength: 1.0,
            }
        })
        .collect();
    assert_eq!(guess_tempo(&scattered, RATE), None);
}

#[test]
fn the_tempo_of_audio_found_from_its_own_onsets() {
    let mut noise = Noise(8);
    let bpm = 92.4;
    let beat = 60.0 / bpm * f64::from(RATE);
    let mut audio = vec![0.0f32; (beat * 17.0) as usize];
    for i in 0..32 {
        let at = (f64::from(i) * beat / 2.0).round() as usize;
        match i % 2 {
            0 => hit(&mut audio, at, 0.6, &mut noise),
            _ => pluck(&mut audio, at, 196.0, 0.3),
        }
    }
    let found = onsets_of(&audio, RATE);
    assert_eq!(found.len(), 32);
    let got = guess_tempo(&found, RATE).unwrap();
    assert!((got - bpm).abs() < 0.1, "{got}");
}
