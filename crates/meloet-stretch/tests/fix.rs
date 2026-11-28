//! 「音程を直す」 end to end on made signals: the pitch is looked for, cut into blobs, a blob is
//! moved or made flat, and the stretcher follows the curve. The measured values are printed
//! (`-- --nocapture`).

mod common;

use common::*;
use meloet_stretch::{
    Blob, Fix, PitchTrack, Preset, RenderError, Stretcher, blobs, render_fixed, track_pitch,
};
use std::convert::Infallible;
use std::f64::consts::TAU;
use std::sync::atomic::AtomicBool;

const RATE: u32 = 48_000;

fn hz_of(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

/// A voice-like tone (harmonics falling by 1/n, none above 5 kHz) whose note at frame `i` is
/// `note(i)`; silence where it is `None`.
fn voice(frames: usize, note: impl Fn(usize) -> Option<f64>) -> Vec<f32> {
    let mut phase = 0.0f64;
    (0..frames)
        .map(|i| {
            let Some(note) = note(i) else { return 0.0 };
            let hz = hz_of(note);
            phase += hz / SR;
            let harmonics = ((5000.0 / hz) as usize).clamp(1, 12);
            let s: f64 = (1..=harmonics)
                .map(|h| (TAU * phase * h as f64).sin() / h as f64)
                .sum();
            (s * 0.25) as f32
        })
        .collect()
}

fn pitch_of(x: &[f32]) -> PitchTrack {
    let file = [x.to_vec()];
    let got: Result<_, RenderError<Infallible>> = track_pitch(
        RATE,
        1,
        0,
        x.len() as i64,
        read_from(&file),
        |_| {},
        &AtomicBool::new(false),
    );
    got.unwrap()
}

fn fix_of(track: &PitchTrack, blob: &Blob, semitones: f32, flatten: f32) -> Fix {
    let (from, to) = blob.frames(track);
    Fix {
        from: from as f64,
        to: to as f64,
        semitones,
        flatten,
    }
}

fn fixed(file: &[f32], fixes: &[Fix]) -> Vec<f32> {
    let file = [file.to_vec()];
    let frames = file[0].len() as u64;
    let mut st = Stretcher::new(1, RATE as f32, Preset::for_tuning(RATE as f32)).unwrap();
    let mut out = Vec::with_capacity(frames as usize);
    let write = |block: &[&[f32]]| {
        out.extend_from_slice(block[0]);
        Ok(())
    };
    let done: Result<(), RenderError<Infallible>> = render_fixed(
        &mut st,
        frames,
        |j| j as f64,
        RATE,
        fixes,
        None,
        0.0,
        read_from(&file),
        write,
        |_| {},
        &AtomicBool::new(false),
    );
    done.expect("render");
    out
}

/// The notes of the points from `from` to `to` seconds that have one.
fn notes_between(track: &PitchTrack, from: f64, to: f64) -> Vec<f32> {
    let at = |s: f64| (s * SR / track.hop as f64) as usize;
    track.notes[at(from)..at(to).min(track.notes.len())]
        .iter()
        .copied()
        .filter(|n| !n.is_nan())
        .collect()
}

fn mean(x: &[f32]) -> f32 {
    assert!(!x.is_empty());
    x.iter().sum::<f32>() / x.len() as f32
}

fn spread(x: &[f32]) -> f32 {
    let m = mean(x);
    (x.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / x.len() as f32).sqrt()
}

/// Three notes with a short silence between the second and the third: 60 for 0.8 s, 62 for
/// 0.8 s (no gap), 0.2 s of silence, 64 for 0.8 s.
fn three_notes() -> Vec<f32> {
    voice(3 * 48_000, |i| match i as f64 / SR {
        t if t < 0.2 => None,
        t if t < 1.0 => Some(60.0),
        t if t < 1.8 => Some(62.0),
        t if t < 2.0 => None,
        t if t < 2.8 => Some(64.0),
        _ => None,
    })
}

#[test]
fn sung_notes_are_found_as_blobs() {
    let track = pitch_of(&three_notes());
    let found = blobs(&track);
    println!("{found:?}");
    assert_eq!(found.len(), 3);
    for (blob, (note, from, to)) in
        found
            .iter()
            .zip([(60.0, 0.2, 1.0), (62.0, 1.0, 1.8), (64.0, 2.0, 2.8)])
    {
        assert!((blob.note - note).abs() < 0.05, "{blob:?}");
        let (a, b) = blob.frames(&track);
        assert!((a as f64 / SR - from).abs() < 0.03, "{blob:?} from {a}");
        assert!((b as f64 / SR - to).abs() < 0.03, "{blob:?} to {b}");
    }

    // A slide from 57 to 60 over 1.5 s and a note with a vibrato of ±50 cents.
    let slide = voice(2 * 48_000, |i| {
        let t = i as f64 / SR;
        (0.2..1.7)
            .contains(&t)
            .then(|| 57.0 + 3.0 * (t - 0.2) / 1.5)
    });
    let track = pitch_of(&slide);
    let found = blobs(&track);
    println!("slide: {found:?}");
    assert!((2..=4).contains(&found.len()));
    assert!(found.windows(2).all(|w| w[0].end == w[1].first));

    let wobble = voice(2 * 48_000, |i| {
        let t = i as f64 / SR;
        (0.2..1.8)
            .contains(&t)
            .then(|| 67.0 + 0.5 * (TAU * 5.5 * t).sin())
    });
    let found = blobs(&pitch_of(&wobble));
    println!("vibrato: {found:?}");
    assert_eq!(found.len(), 1);
    assert!((found[0].note - 67.0).abs() < 0.1);
}

#[test]
fn a_moved_blob_sounds_at_its_new_pitch_and_the_others_where_they_were() {
    let file = three_notes();
    let track = pitch_of(&file);
    let found = blobs(&track);
    for semitones in [-2.0f32, -0.1, 1.0, 3.0] {
        let out = fixed(&file, &[fix_of(&track, &found[1], semitones, 0.0)]);
        let after = pitch_of(&out);
        let first = mean(&notes_between(&after, 0.35, 0.85));
        let second = mean(&notes_between(&after, 1.15, 1.65));
        let third = mean(&notes_between(&after, 2.15, 2.65));
        println!("moved {semitones}: {first:.3} {second:.3} {third:.3}");
        assert!((first - 60.0).abs() < 0.05, "{first}");
        assert!((second - (62.0 + semitones)).abs() < 0.08, "{second}");
        assert!((third - 64.0).abs() < 0.05, "{third}");
        // As loud as before, and as long.
        assert_eq!(out.len(), file.len());
        let level = rms(&out[57_600..76_800]) / rms(&file[57_600..76_800]);
        assert!((level - 1.0).abs() < 0.15, "level {level}");
    }
}

#[test]
fn a_flattened_blob_keeps_its_mean_and_loses_most_of_its_wobble() {
    // 1.6 s around 66.8 with a vibrato of ±40 cents at 5 Hz.
    let file = voice(2 * 48_000, |i| {
        let t = i as f64 / SR;
        (0.2..1.8)
            .contains(&t)
            .then(|| 66.8 + 0.4 * (TAU * 5.0 * t).sin())
    });
    let track = pitch_of(&file);
    let found = blobs(&track);
    assert_eq!(found.len(), 1);
    let before = notes_between(&track, 0.4, 1.6);
    let mut last = spread(&before);
    println!("as sung: mean {:.3}, spread {:.3}", mean(&before), last);
    for amount in [0.5f32, 1.0] {
        let out = fixed(&file, &[fix_of(&track, &found[0], 0.0, amount)]);
        let after = notes_between(&pitch_of(&out), 0.4, 1.6);
        let now = spread(&after);
        println!(
            "flattened {amount}: mean {:.3}, spread {now:.3}",
            mean(&after)
        );
        assert!((mean(&after) - mean(&before)).abs() < 0.05);
        assert!(now < last * 0.8, "{now} after {last}");
        last = now;
    }
    // At 100 % less than a third of the wobble is left.
    assert!(last < spread(&before) / 3.0, "{last}");
}

#[test]
fn nothing_fixed_is_the_clip_as_it_is_without() {
    let file = three_notes();
    let plain = {
        let mut st = Stretcher::new(1, RATE as f32, Preset::for_tuning(RATE as f32)).unwrap();
        st.set_transpose_semitones(0.0, None);
        render_all(
            &mut st,
            std::slice::from_ref(&file),
            file.len() as u64,
            |j| j as f64,
        )
    };
    assert!(fixed(&file, &[]) == plain[0]);
}

/// How long a take of three minutes takes: looking for its pitch, cutting it into blobs, and
/// making its sound with every fourth blob moved and flattened. Not a check:
/// `cargo test -p meloet-stretch --release --test fix -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn three_minutes_how_long() {
    use std::time::Instant;
    let frames = 180 * 48_000usize;
    // Notes of 0.6 s with a vibrato, a breath of 0.2 s after each, up and down a scale.
    let line = [57.0, 59.0, 60.0, 62.0, 64.0, 62.0, 60.0, 59.0];
    let file = voice(frames, |i| {
        let t = i as f64 / SR;
        let n = (t / 0.8) as usize;
        let within = t - n as f64 * 0.8;
        (within < 0.6).then(|| line[n % line.len()] - 0.2 + 0.3 * (TAU * 5.5 * within).sin())
    });
    let at = Instant::now();
    let track = pitch_of(&file);
    let listened = at.elapsed();
    let at = Instant::now();
    let found = blobs(&track);
    let cut = at.elapsed();
    let fixes: Vec<Fix> = (found.iter().step_by(4))
        .map(|b| fix_of(&track, b, 0.2, 0.6))
        .collect();
    let at = Instant::now();
    let out = fixed(&file, &fixes);
    let made = at.elapsed();
    assert_eq!(out.len(), frames);
    println!(
        "3 minutes at 48 kHz, mono: pitch {listened:.2?} ({} points), blobs {cut:.2?} ({} blobs), \
         sound with {} fixes {made:.2?} (its own look for the pitch included)",
        track.notes.len(),
        found.len(),
        fixes.len()
    );
}
