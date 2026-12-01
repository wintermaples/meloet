use super::*;

const RATE: u32 = 48_000;

/// A note with falling harmonics (as a plucked string or a sung vowel, without aliasing),
/// coming in and going out over 10 ms.
fn tone(note: f64, seconds: f64, amp: f64) -> Vec<f32> {
    let hz = 440.0 * 2f64.powf((note - 69.0) / 12.0);
    let n = (f64::from(RATE) * seconds) as usize;
    let fade = (0.01 * f64::from(RATE)) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let edge = (i.min(n - 1 - i) as f64 / fade as f64).min(1.0);
            let s: f64 = (1..=8)
                .filter(|&h| hz * f64::from(h) < 0.45 * f64::from(RATE))
                .map(|h| (2.0 * std::f64::consts::PI * hz * f64::from(h) * t).sin() / f64::from(h))
                .sum();
            (s * amp * edge) as f32
        })
        .collect()
}

fn line(notes: &[f64], seconds: f64, amp: f64) -> Vec<f32> {
    notes.iter().flat_map(|&n| tone(n, seconds, amp)).collect()
}

fn mix(a: &[f32], b: &[f32]) -> Vec<f32> {
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).copied().unwrap_or(0.0) + b.get(i).copied().unwrap_or(0.0))
        .collect()
}

fn found(mono: &[f32], focus: Focus) -> Vec<EarNote> {
    let mut heard = mono.to_vec();
    focus_on(&mut heard, RATE, focus);
    let track = ear_pitch(&heard, RATE, focus, &AtomicBool::new(false)).unwrap();
    ear_notes(&track, &heard, RATE)
}

/// The note heard over most of each `seconds` long stretch, rounded to a key.
fn keys_per_stretch(notes: &[EarNote], count: usize, seconds: f64) -> Vec<Option<i32>> {
    let len = (seconds * f64::from(RATE)) as i64;
    (0..count as i64)
        .map(|k| {
            let (a, b) = (k * len, (k + 1) * len);
            let mut best: Option<(i64, f32)> = None;
            for n in notes {
                let over = n.to.min(b) - n.from.max(a);
                if over > best.map_or(0, |(o, _)| o) {
                    best = Some((over, n.note));
                }
            }
            best.filter(|(o, _)| *o > len / 2)
                .map(|(_, n)| n.round() as i32)
        })
        .collect()
}

const BASS: [f64; 4] = [40.0, 43.0, 45.0, 38.0];
const MELODY: [f64; 4] = [72.0, 76.0, 79.0, 74.0];

#[test]
fn the_low_focus_picks_the_bass_under_a_louder_melody() {
    let song = mix(&line(&BASS, 0.5, 0.3), &line(&MELODY, 0.5, 0.45));
    let notes = found(&song, Focus::Low);
    let keys = keys_per_stretch(&notes, 4, 0.5);
    assert_eq!(
        keys,
        BASS.iter().map(|&n| Some(n as i32)).collect::<Vec<_>>(),
        "{notes:?}"
    );
    // Within a few cents of the key, as the voice's notes are.
    for n in &notes {
        assert!((n.note - n.note.round()).abs() < 0.1, "{n:?}");
    }
}

#[test]
fn the_middle_focus_picks_the_melody_over_the_bass() {
    let song = mix(&line(&BASS, 0.5, 0.3), &line(&MELODY, 0.5, 0.45));
    let notes = found(&song, Focus::Middle);
    let keys = keys_per_stretch(&notes, 4, 0.5);
    assert_eq!(
        keys,
        MELODY.iter().map(|&n| Some(n as i32)).collect::<Vec<_>>(),
        "{notes:?}"
    );
}

#[test]
fn a_bass_under_the_voices_range_is_found_with_the_low_focus() {
    // E1 and A1, under the 70 Hz the voice is looked for from.
    let bass = line(&[28.0, 33.0], 0.6, 0.4);
    let keys = keys_per_stretch(&found(&bass, Focus::Low), 2, 0.6);
    assert_eq!(keys, vec![Some(28), Some(33)]);
}

#[test]
fn a_note_played_again_on_the_same_key_is_two_notes() {
    let bass = line(&[45.0, 45.0, 45.0], 0.4, 0.4);
    let notes = found(&bass, Focus::Low);
    assert_eq!(notes.len(), 3, "{notes:?}");
    let len = (0.4 * f64::from(RATE)) as i64;
    for (k, n) in notes.iter().enumerate() {
        assert_eq!(n.note.round(), 45.0);
        // Each starts within 20 ms of where it was played.
        assert!(
            (n.from - k as i64 * len).abs() < (0.02 * f64::from(RATE)) as i64,
            "{n:?}"
        );
    }
}

#[test]
fn notes_are_where_they_are_heard() {
    // Silence, a note from 0.5 s to 1.0 s, silence: the filters move nothing in time.
    let mut signal = vec![0.0; RATE as usize / 2];
    signal.extend(tone(45.0, 0.5, 0.4));
    signal.extend(vec![0.0; RATE as usize / 2]);
    for focus in [Focus::All, Focus::Low] {
        let notes = found(&signal, focus);
        assert_eq!(notes.len(), 1, "{focus:?}: {notes:?}");
        let n = notes[0];
        let ms = |frames: i64| frames as f64 * 1000.0 / f64::from(RATE);
        assert!((ms(n.from) - 500.0).abs() < 20.0, "{focus:?}: {n:?}");
        assert!((ms(n.to) - 1000.0).abs() < 20.0, "{focus:?}: {n:?}");
    }
}

#[test]
fn silence_and_noise_give_no_notes() {
    assert!(found(&vec![0.0; RATE as usize], Focus::All).is_empty());
    let mut s = 7u64;
    let noise: Vec<f32> = (0..RATE as usize)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.6
        })
        .collect();
    for focus in [Focus::All, Focus::Low, Focus::Middle] {
        assert!(found(&noise, focus).is_empty(), "{focus:?}");
    }
}

fn level_of(signal: &[f32]) -> f64 {
    let inner = &signal[signal.len() / 4..signal.len() * 3 / 4];
    (inner.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / inner.len() as f64).sqrt()
}

fn sine(hz: f64) -> Vec<f32> {
    (0..RATE as usize)
        .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(RATE)).sin() as f32)
        .collect()
}

#[test]
fn the_focus_keeps_its_band_and_takes_the_rest_away() {
    let db = |focus: Focus, hz: f64| {
        let input = sine(hz);
        let mut out = input.clone();
        focus_on(&mut out, RATE, focus);
        20.0 * (level_of(&out) / level_of(&input)).log10()
    };
    assert!(db(Focus::Low, 80.0).abs() < 0.5);
    assert!(db(Focus::Low, 1000.0) < -35.0);
    assert!(db(Focus::Middle, 800.0).abs() < 0.5);
    assert!(db(Focus::Middle, 60.0) < -35.0);
    assert!(db(Focus::Middle, 12_000.0) < -25.0);
    assert!(db(Focus::All, 12_000.0).abs() < 1e-6);
}

#[test]
fn the_focus_does_not_move_the_sound_in_time() {
    let input = sine(100.0);
    let mut out = input.clone();
    focus_on(&mut out, RATE, Focus::Low);
    let inner = RATE as usize / 4..RATE as usize * 3 / 4;
    let most = inner
        .map(|i| (out[i] - input[i]).abs())
        .fold(0.0f32, f32::max);
    assert!(most < 0.05, "{most}");
}

#[test]
fn without_the_focus_the_louder_melody_is_what_is_found() {
    // The strongest single pitch, not a chord: the bass is not looked for under it.
    let song = mix(&line(&BASS, 0.5, 0.2), &line(&MELODY, 0.5, 0.5));
    let keys = keys_per_stretch(&found(&song, Focus::All), 4, 0.5);
    assert_eq!(
        keys,
        MELODY.iter().map(|&n| Some(n as i32)).collect::<Vec<_>>()
    );
}

#[test]
fn a_slip_between_two_notes_is_no_note() {
    let notes = [45.0, 45.0, 45.0, 26.0, 33.0, 45.0, 45.0, 45.0];
    let calm = without_slips(&notes);
    assert!(calm[3].is_nan() && calm[4].is_nan());
    assert_eq!(&calm[..3], &[45.0; 3]);
    assert_eq!(&calm[5..], &[45.0; 3]);
    // A step to another note stays.
    let step = [40.0, 40.0, 40.0, 45.0, 45.0, 45.0];
    assert_eq!(without_slips(&step), step);
}

/// How long the longest part takes to look at (30 s), with each focus.
/// `cargo test -p meloet-stretch --release ear::tests::time_of_30_seconds -- --ignored --nocapture`
#[test]
#[ignore]
fn time_of_30_seconds() {
    let bars: Vec<f64> = (0..60).map(|i| f64::from(i % 12 + 36)).collect();
    let tunes: Vec<f64> = (0..60).map(|i| f64::from(i % 7 + 70)).collect();
    let song = mix(&line(&bars, 0.5, 0.3), &line(&tunes, 0.5, 0.45));
    for focus in [Focus::All, Focus::Low, Focus::Middle] {
        let at = std::time::Instant::now();
        let notes = found(&song, focus);
        eprintln!("{focus:?}: {:?} for {} notes", at.elapsed(), notes.len());
    }
}

#[test]
fn it_stops_when_told() {
    let cancel = AtomicBool::new(true);
    assert_eq!(
        ear_pitch(&vec![0.0; 48_000], RATE, Focus::All, &cancel),
        None
    );
}
