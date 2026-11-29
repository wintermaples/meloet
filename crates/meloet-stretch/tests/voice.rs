//! The voice's own pitch engine (`render_voice`) end to end on a made voice: how near the pitch
//! lands, what stays the file's own samples, the seams, loudness and character, and speed. The
//! measured values are printed (`-- --nocapture`).

mod common;

use common::voice::{Sound, band_db, hz_of, rms_db, sing};
use common::*;
use meloet_stretch::{
    Fix, PitchTrack, Preset, RenderError, Stretcher, Tune, render_fixed, render_voice, track_pitch,
};
use std::convert::Infallible;
use std::sync::atomic::AtomicBool;

const RATE: u32 = 48_000;

/// Seconds → frames.
fn at(seconds: f64) -> usize {
    (seconds * SR) as usize
}

/// A (57) with a vibrato from 0.2 s, B (59) right after it from 1.0 s with a slide of 40 ms,
/// an "s" from 1.8 s, silence from 1.95 s, C (60) from 2.05 s to 2.85 s.
fn song(t: f64) -> Sound {
    let vibrato = 0.25 * (std::f64::consts::TAU * 5.5 * t).sin();
    match t {
        t if t < 0.2 => Sound::Silence,
        t if t < 1.0 => Sound::Note(57.0 + vibrato),
        t if t < 1.8 => Sound::Note(57.0 + 2.0 * ((t - 1.0) / 0.04).min(1.0) + vibrato * 0.5),
        t if t < 1.95 => Sound::Noise,
        t if t < 2.05 => Sound::Silence,
        t if t < 2.85 => Sound::Note(60.0),
        _ => Sound::Silence,
    }
}

fn voice() -> Vec<f32> {
    sing(SR, at(3.3), song)
}

const NOTE_A: (f64, f64) = (0.2, 1.0);
const NOTE_B: (f64, f64) = (1.0, 1.8);
const NOTE_C: (f64, f64) = (2.05, 2.85);

fn fix((from, to): (f64, f64), semitones: f32) -> Fix {
    Fix {
        from: from * SR,
        to: to * SR,
        semitones,
        flatten: 0.0,
    }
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

/// The mean note between two moments, over the points that have one.
fn mean_note(track: &PitchTrack, from: f64, to: f64) -> f64 {
    let notes: Vec<f64> = (at(from) / track.hop..at(to) / track.hop)
        .map(|i| f64::from(track.notes[i]))
        .filter(|n| !n.is_nan())
        .collect();
    assert!(!notes.is_empty(), "no pitch between {from} and {to}");
    notes.iter().sum::<f64>() / notes.len() as f64
}

/// The clip made, moved as a whole by `transpose` semitones.
fn made_whole(
    file: &[Vec<f32>],
    fixes: &[Fix],
    tune: Option<&Tune>,
    transpose: f32,
) -> Vec<Vec<f32>> {
    let frames = file[0].len() as u64;
    let mut out = vec![Vec::with_capacity(frames as usize); file.len()];
    let write = |block: &[&[f32]]| {
        assert!(block[0].len() <= meloet_stretch::RENDER_STEP);
        for (o, b) in out.iter_mut().zip(block) {
            o.extend_from_slice(b);
        }
        Ok(())
    };
    let done: Result<(), RenderError<Infallible>> = render_voice(
        file.len(),
        frames,
        0,
        RATE,
        fixes,
        tune,
        transpose,
        read_from(file),
        write,
        |_| {},
        &AtomicBool::new(false),
    );
    done.expect("render");
    out
}

fn made(file: &[Vec<f32>], fixes: &[Fix], tune: Option<&Tune>) -> Vec<Vec<f32>> {
    made_whole(file, fixes, tune, 0.0)
}

fn fixed(file: &[f32], fixes: &[Fix]) -> Vec<f32> {
    made_whole(&[file.to_vec()], fixes, None, 0.0).remove(0)
}

/// How alike the wave around frame `t` is with the wave near `lag` frames on (the best
/// within 6 %), over half of `lag` each way: 1.0 the same wave.
fn alike(x: &[f32], t: usize, lag: f64) -> f64 {
    let half = (lag / 2.0).round() as usize;
    let a = &x[t - half..=t + half];
    let own: f64 = a.iter().map(|v| f64::from(*v).powi(2)).sum();
    let mut best = -1.0f64;
    for d in (lag * 0.94).floor() as usize..=(lag * 1.06).ceil() as usize {
        let b = &x[t + d - half..=t + d + half];
        let (xy, yy) = (a.iter().zip(b)).fold((0.0, 0.0), |(xy, yy), (p, q)| {
            (
                xy + f64::from(*p) * f64::from(*q),
                yy + f64::from(*q).powi(2),
            )
        });
        best = best.max(xy / (own * yy).sqrt().max(1e-30));
    }
    best
}

/// The same through the stretcher, as a clip that is also stretched or transposed is made.
fn stretched(file: &[f32], fixes: &[Fix]) -> Vec<f32> {
    let file = [file.to_vec()];
    let frames = file[0].len() as u64;
    let mut st = Stretcher::new(1, RATE as f32, Preset::for_tuning(RATE as f32)).unwrap();
    st.set_formant_factor(1.0, true);
    let mut out = Vec::new();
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

/// The largest step from one sample to the next.
fn steepest(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

fn first_difference(a: &[f32], b: &[f32]) -> Option<usize> {
    a.iter().zip(b).position(|(x, y)| x != y)
}

#[test]
fn a_moved_note_lands_within_a_few_cents() {
    let file = voice();
    let before = pitch_of(&file);
    for note in [NOTE_A, NOTE_C] {
        let was = mean_note(&before, note.0 + 0.15, note.1 - 0.15);
        for cents in [100.0f32, -100.0, 200.0, -200.0, -500.0, -1200.0] {
            let out = fixed(&file, &[fix(note, cents / 100.0)]);
            assert!(out.iter().all(|s| s.is_finite()));
            let is = mean_note(&pitch_of(&out), note.0 + 0.15, note.1 - 0.15);
            let off = (is - was) * 100.0 - f64::from(cents);
            println!(
                "note at {:.2} s, {cents:+} cents: off by {off:+.2} cents",
                note.0
            );
            assert!(off.abs() < 3.0, "{cents}: off by {off}");
        }
    }
}

#[test]
fn the_stretcher_lands_within_a_few_cents_too() {
    let file = voice();
    let before = pitch_of(&file);
    let was = mean_note(&before, 2.2, 2.7);
    for cents in [100.0f32, -200.0, -500.0, -1200.0] {
        let out = stretched(&file, &[fix(NOTE_C, cents / 100.0)]);
        let is = mean_note(&pitch_of(&out), 2.2, 2.7);
        let off = (is - was) * 100.0 - f64::from(cents);
        println!("stretcher, {cents:+} cents: off by {off:+.2} cents");
        assert!(off.abs() < 10.0, "{cents}: off by {off}");
    }
}

#[test]
fn nothing_to_move_gives_the_file_back() {
    let file = voice();
    assert_eq!(fixed(&file, &[]), file);
    assert_eq!(fixed(&file, &[fix(NOTE_B, 0.0)]), file);
    // A voice already on the notes of the scale: 「音程を寄せる」 has nothing to do.
    let straight = sing(SR, at(1.5), |t| match t {
        t if t < 0.2 || t > 1.2 => Sound::Silence,
        _ => Sound::Note(60.0),
    });
    let tune = Tune {
        scale: [true; 12],
        strength: 1.0,
        transpose: 0.0,
    };
    let out = made(std::slice::from_ref(&straight), &[], Some(&tune)).remove(0);
    // The detector is a fraction of a cent off the note, so a few periods may be laid a
    // little beside where they were: the same voice still.
    let (was, is) = (
        mean_note(&pitch_of(&straight), 0.4, 1.0),
        mean_note(&pitch_of(&out), 0.4, 1.0),
    );
    assert!((is - was).abs() < 0.01, "{was} {is}");
    assert!((rms_db(&out) - rms_db(&straight)).abs() < 0.05);
}

#[test]
fn the_neighbours_of_a_moved_note_keep_their_samples() {
    let file = voice();
    // The last note, alone between silences: only it changes.
    let out = fixed(&file, &[fix(NOTE_C, 2.0)]);
    assert_eq!(out[..at(2.0)], file[..at(2.0)]);
    assert_eq!(out[at(2.95)..], file[at(2.95)..]);
    assert_ne!(out[at(2.2)..at(2.7)], file[at(2.2)..at(2.7)]);

    // The middle note: the note sung right before it is the file's until the slide, and
    // the "s" and the note after it are the file's.
    let out = fixed(&file, &[fix(NOTE_B, -2.0)]);
    let from = first_difference(&out, &file).unwrap();
    println!(
        "the first sample that differs is at {:.3} s",
        from as f64 / SR
    );
    assert!(from > at(0.85), "{from}");
    assert_eq!(out[at(1.83)..], file[at(1.83)..]);

    // The first note: the note sung right after it comes back to the file's samples as soon
    // as the slide between the two can take up the part of a period that is left over (here
    // right after the slide for a semitone); until then it is the same voice a part of a
    // period early or late, at most to the end of the breath.
    let sung = mean_note(&pitch_of(&file), 1.3, 1.7);
    for semitones in [1.0f32, -1.0, 2.0, -2.0, -5.0, -12.0] {
        let out = fixed(&file, &[fix(NOTE_A, semitones)]);
        assert_eq!(out[..at(0.19)], file[..at(0.19)]);
        assert_eq!(out[at(1.83)..], file[at(1.83)..]);
        let last = (at(1.0)..at(1.83)).rev().find(|&i| out[i] != file[i]);
        let back = last.map_or(1.0, |i| i as f64 / SR);
        let off = (mean_note(&pitch_of(&out), 1.3, 1.7) - sung) * 100.0;
        println!(
            "{semitones:+}: the file's own samples again from {back:.3} s; the next note is {off:+.2} cents off"
        );
        assert!(off.abs() < 1.0, "{semitones}: {off}");
        if semitones.abs() <= 1.0 {
            assert!(back < 1.06, "{semitones}: {back}");
        }
    }
}

/// How far the pitch of `out` is from the pitch of the file plus `cents`, at most, over the
/// points between two moments (every 10 ms; those with a pitch in both).
fn furthest_off(before: &PitchTrack, out: &[f32], from: f64, to: f64, cents: f64) -> f64 {
    let after = pitch_of(out);
    let points = at(from).div_ceil(before.hop)..=at(to) / before.hop;
    let off: Vec<f64> = points
        .map(|i| (before.notes[i], after.notes[i]))
        .filter(|(was, is)| !was.is_nan() && !is.is_nan())
        .map(|(was, is)| (f64::from(is - was) * 100.0 - cents).abs())
        .collect();
    assert!(
        off.len() as f64 > (to - from) * 90.0,
        "{} points",
        off.len()
    );
    off.into_iter().fold(0.0, f64::max)
}

/// A large move does not slide into the note: between silences a note has its new pitch
/// from its first moment on (its last two periods fade into the file's), and a note that
/// touches the next one up to 40 ms before their edge; from 40 ms after it the next one is
/// the file's again.
#[test]
fn a_moved_note_is_at_its_pitch_for_its_whole_length() {
    let file = voice();
    let before = pitch_of(&file);
    for semitones in [2.0f32, -5.0, -12.0] {
        let cents = f64::from(semitones) * 100.0;
        let out = fixed(&file, &[fix(NOTE_C, semitones)]);
        let alone = furthest_off(&before, &out, NOTE_C.0 + 0.03, NOTE_C.1 - 0.05, cents);
        // The note before the next: the slide between them is 80 ms, and the detector
        // hears over 25 ms.
        let out = fixed(&file, &[fix(NOTE_A, semitones)]);
        let moved = furthest_off(&before, &out, NOTE_A.0 + 0.03, NOTE_A.1 - 0.06, cents);
        let next = furthest_off(&before, &out, NOTE_B.0 + 0.06, NOTE_B.1 - 0.03, 0.0);
        println!(
            "{semitones:+}: alone {alone:.1} cents off at most, before the next {moved:.1}, the next {next:.1}"
        );
        assert!(alone < 10.0, "{semitones}: {alone}");
        assert!(moved < 10.0, "{semitones}: {moved}");
        assert!(next < 10.0, "{semitones}: {next}");
    }
}

#[test]
fn no_clicks_at_the_seams() {
    let file = voice();
    let steep = steepest(&file[at(0.2)..at(2.9)]);
    for (note, semitones) in [
        (NOTE_A, 2.0f32),
        (NOTE_A, -5.0),
        (NOTE_B, 1.0),
        (NOTE_B, -12.0),
        (NOTE_C, -2.0),
        (NOTE_C, 12.0),
    ] {
        let out = fixed(&file, &[fix(note, semitones)]);
        assert!(out.iter().all(|s| s.is_finite()));
        // Around the ends of the note, where the made samples meet the file's.
        for edge in [note.0, note.1] {
            let got = steepest(&out[at(edge - 0.15)..at(edge + 0.15)]);
            println!(
                "{semitones:+} at {edge:.2} s: steepest step {got:.4} (the file's {steep:.4})"
            );
            assert!(
                got < steep * 1.6,
                "{semitones} at {edge}: {got} over {steep}"
            );
        }
    }
}

/// How loud a moved note is against the note as sung, and how much of it is around each of
/// the three resonances against the made voice singing the moved note itself. The mean over
/// six low notes: the resonances of the made voice are narrow, and one note alone says more
/// about where its partials fall than about the engine.
#[test]
fn a_moved_note_keeps_its_loudness_and_its_character() {
    let low = |note: f64| {
        sing(SR, at(1.2), move |t| match t {
            t if t < 0.2 || t > 1.0 => Sound::Silence,
            _ => Sound::Note(note),
        })
    };
    let span = at(0.5)..at(0.7);
    let bands = [700.0, 1150.0, 2600.0];
    for semitones in [1.0f32, 2.0, -2.0, -5.0, -12.0] {
        // Loudness, then each band: the engine's, then the stretcher's.
        let mut off = [[0.0f64; 2]; 4];
        let mut truly = 0.0;
        let notes = [47.3, 48.9, 50.0, 51.6, 53.1, 54.5];
        for note in notes {
            let file = low(note);
            let sung = &low(note + f64::from(semitones))[span.clone()];
            let moved = [fix((0.15, 1.05), semitones)];
            let made = [fixed(&file, &moved), stretched(&file, &moved)];
            truly += rms_db(sung) - rms_db(&file[span.clone()]);
            for (which, made) in made.iter().enumerate() {
                let made = &made[span.clone()];
                off[0][which] += rms_db(made) - rms_db(&file[span.clone()]);
                for (band, hz) in bands.iter().enumerate() {
                    let rel = |x: &[f32]| band_db(x, SR, *hz) - rms_db(x);
                    off[band + 1][which] += (rel(made) - rel(sung)).abs();
                }
            }
        }
        let mean = off.map(|pair| pair.map(|sum| sum / notes.len() as f64));
        println!(
            "{semitones:+}: loudness {:+.2} dB (the stretcher {:+.2} dB, the voice itself {:+.2} dB)",
            mean[0][0],
            mean[0][1],
            truly / notes.len() as f64
        );
        assert!(mean[0][0].abs() < 1.5, "{semitones}: {}", mean[0][0]);
        for (band, hz) in bands.iter().enumerate() {
            let [p, s] = mean[band + 1];
            println!("{semitones:+}: band {hz} Hz off by {p:.2} dB (the stretcher {s:.2} dB)");
            if semitones.abs() <= 5.0 {
                assert!(p < 4.0, "{semitones} at {hz}: {p}");
            }
        }
    }
}

/// Two notes of one breath are moved, with a long note between them that is not: everything
/// that moves is made, wherever in a run of pitch it is.
#[test]
fn two_moved_notes_in_one_breath_both_move() {
    let file = sing(SR, at(4.4), |t| match t {
        t if t < 0.2 || t > 4.2 => Sound::Silence,
        t if t < 1.0 => Sound::Note(57.0),
        t if t < 3.4 => Sound::Note(59.0),
        _ => Sound::Note(60.0),
    });
    let before = pitch_of(&file);
    let out = fixed(&file, &[fix((0.2, 1.0), 1.0), fix((3.4, 4.2), -2.0)]);
    let after = pitch_of(&out);
    for (from, to, cents) in [(0.4, 0.8, 100.0), (1.5, 2.9, 0.0), (3.6, 4.0, -200.0)] {
        let off = (mean_note(&after, from, to) - mean_note(&before, from, to)) * 100.0 - cents;
        println!("from {from} s: off by {off:+.2} cents");
        assert!(off.abs() < 3.0, "{from}: {off}");
    }
    // The middle of the long note is the file's.
    assert_eq!(out[at(1.6)..at(2.8)], file[at(1.6)..at(2.8)]);
}

#[test]
fn both_channels_move_together() {
    let left = voice();
    let right: Vec<f32> = left.iter().map(|s| s * 0.5).collect();
    let out = made(&[left.clone(), right], &[fix(NOTE_C, -3.0)], None);
    let alone = fixed(&left, &[fix(NOTE_C, -3.0)]);
    for (i, (l, r)) in out[0].iter().zip(&out[1]).enumerate() {
        assert!((l * 0.5 - r).abs() < 1e-6, "frame {i}");
    }
    // The marks are found on the two mixed to one, which here is the same wave.
    let worst = (out[0].iter().zip(&alone))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1e-3, "{worst}");
}

#[test]
fn a_tuned_voice_comes_to_the_scale() {
    // 30 cents under C, with a little vibrato.
    let file = sing(SR, at(1.6), |t| match t {
        t if t < 0.2 || t > 1.4 => Sound::Silence,
        _ => Sound::Note(59.7 + 0.1 * (std::f64::consts::TAU * 5.0 * t).sin()),
    });
    let tune = Tune {
        scale: [
            true, false, true, false, true, true, false, true, false, true, false, true,
        ],
        strength: 1.0,
        transpose: 0.0,
    };
    let out = made(std::slice::from_ref(&file), &[], Some(&tune)).remove(0);
    let (was, is) = (
        mean_note(&pitch_of(&file), 0.4, 1.2),
        mean_note(&pitch_of(&out), 0.4, 1.2),
    );
    println!("tuned: from {was:.3} to {is:.3}");
    assert!((was - 59.7).abs() < 0.03 && (is - 60.0).abs() < 0.03);
    assert_eq!(out[..at(0.18)], file[..at(0.18)]);
    assert_eq!(out[at(1.5)..], file[at(1.5)..]);
}

/// The second partial of a note a little above E (64.7) lies on the first resonance of the
/// made voice (700 Hz):
/// the wave nearly comes again after half a period, and the detector hears the note an
/// octave up. With marks half a period apart the two halves of each period keep taking
/// turns at the pace of the file while the grains are laid at the new one: only what the
/// halves have in common moves, the note's own partial stays where it was sung, and the two
/// beat against each other.
#[test]
fn a_note_heard_an_octave_up_is_not_broken_up() {
    let file = sing(SR, at(1.6), |t| match t {
        t if t < 0.2 || t > 1.4 => Sound::Silence,
        _ => Sound::Note(64.7),
    });
    // If the detector ever hears this note where it is, this test says nothing any more.
    let heard = mean_note(&pitch_of(&file), 0.4, 1.2);
    assert!((heard - 76.7).abs() < 0.1, "{heard}");
    let period = SR / hz_of(64.7);
    let moments = || (at(0.45)..at(1.15)).step_by(120);
    let sung = (moments().map(|t| alike(&file, t, period))).fold(1.0, f64::min);
    assert!(sung > 0.99, "{sung}");
    for semitones in [1.0f32, 2.0, -2.0, -5.0] {
        let ratio = 2f64.powf(f64::from(semitones) / 12.0);
        let out = fixed(&file, &[fix((0.15, 1.45), semitones)]);
        // One period on, at every moment of the note: the same wave.
        let least = (moments().map(|t| alike(&out, t, period / ratio))).fold(1.0, f64::min);
        // The note itself, not its second partial alone.
        let hz = peak_freq(&out[at(0.5)..at(1.1)], 250.0, 420.0);
        let off = 1200.0 * (hz / (hz_of(64.7) * ratio)).log2();
        println!("{semitones:+}: least alike {least:.3}, {off:+.1} cents");
        assert!(least > 0.99, "{semitones}: {least}");
        assert!(off.abs() < 2.0, "{semitones}: {off}");
    }
}

/// A clip moved as a whole: every voiced part moves by that much (and by its fixes and its
/// tune), and what has no pitch is the file's samples.
#[test]
fn a_clip_moved_as_a_whole_moves_its_voice_and_keeps_the_rest() {
    let file = voice();
    let before = pitch_of(&file);
    let notes = [(0.35, 0.85), (1.3, 1.7), (2.2, 2.7)];
    for transpose in [3.0f32, -4.0] {
        let out = made_whole(std::slice::from_ref(&file), &[], None, transpose).remove(0);
        assert!(out.iter().all(|s| s.is_finite()));
        let after = pitch_of(&out);
        for (from, to) in notes {
            let moved = (mean_note(&after, from, to) - mean_note(&before, from, to)) * 100.0;
            let off = moved - f64::from(transpose) * 100.0;
            println!("{transpose:+}: the note at {from} s is off by {off:+.2} cents");
            assert!(off.abs() < 4.0, "{transpose} at {from}: {off}");
        }
        // The silences and the "s".
        assert_eq!(out[..at(0.18)], file[..at(0.18)]);
        assert_eq!(out[at(1.84)..at(2.0)], file[at(1.84)..at(2.0)]);
        assert_eq!(out[at(2.95)..], file[at(2.95)..]);
    }
    // A fix on top of it.
    let out = made_whole(std::slice::from_ref(&file), &[fix(NOTE_C, 1.0)], None, 3.0);
    let after = pitch_of(&out[0]);
    for ((from, to), cents) in notes.iter().zip([300.0, 300.0, 400.0]) {
        let moved = (mean_note(&after, *from, *to) - mean_note(&before, *from, *to)) * 100.0;
        assert!(
            (moved - cents).abs() < 4.0,
            "at {from}: {moved} for {cents}"
        );
    }
    // A tune on top of it: 30 cents under C, two semitones up, is 30 cents under D.
    let flat = sing(SR, at(1.6), |t| match t {
        t if t < 0.2 || t > 1.4 => Sound::Silence,
        _ => Sound::Note(59.7),
    });
    let tune = Tune {
        scale: [
            true, false, true, false, true, true, false, true, false, true, false, true,
        ],
        strength: 1.0,
        transpose: 2.0,
    };
    let out = made_whole(&[flat], &[], Some(&tune), 2.0).remove(0);
    let is = mean_note(&pitch_of(&out), 0.4, 1.2);
    assert!((is - 62.0).abs() < 0.03, "{is}");
}

/// Three minutes of singing with a fix on every other note. `--release -- --ignored --nocapture`.
#[test]
#[ignore]
fn three_minutes_are_made_in_a_moment() {
    let file = [sing(SR, at(180.0), |t| {
        let beat = (t / 0.5) as usize;
        let inside = t - beat as f64 * 0.5;
        match beat % 8 {
            7 => Sound::Silence,
            6 if inside > 0.35 => Sound::Noise,
            _ if inside < 0.03 && beat.is_multiple_of(4) => Sound::Silence,
            n => Sound::Note(
                55.0 + [0.0, 2.0, 4.0, 5.0, 7.0, 5.0, 4.0][n % 7]
                    + 0.2 * (std::f64::consts::TAU * 5.5 * t).sin(),
            ),
        }
    })];
    let fixes: Vec<Fix> = (0..360)
        .filter(|b| b % 8 < 6 && b % 2 == 0)
        .map(|b| {
            fix(
                (b as f64 * 0.5 + 0.03, b as f64 * 0.5 + 0.5),
                [1.0, -2.0, 0.5][b % 3],
            )
        })
        .collect();
    let started = std::time::Instant::now();
    pitch_of(&file[0]);
    let listened = started.elapsed();
    let frames = file[0].len() as u64;
    let run = |fixes: &[Fix], tune: Option<&Tune>| {
        let started = std::time::Instant::now();
        let mut frames_out = 0usize;
        let done: Result<(), RenderError<Infallible>> = render_voice(
            1,
            frames,
            0,
            RATE,
            fixes,
            tune,
            0.0,
            read_from(&file),
            |block: &[&[f32]]| {
                frames_out += block[0].len();
                Ok(())
            },
            |_| {},
            &AtomicBool::new(false),
        );
        done.unwrap();
        assert_eq!(frames_out as u64, frames);
        started.elapsed()
    };
    let all = run(&fixes, None);
    let one = run(&fixes[40..41], None);
    let tune = Tune {
        scale: [
            true, false, true, false, true, true, false, true, false, true, false, true,
        ],
        strength: 1.0,
        transpose: 0.0,
    };
    let tuned = run(&[], Some(&tune));
    println!(
        "180 s: the pitch of all of it {listened:.2?}; {} fixes {all:.2?}; one fix {one:.2?}; tuned {tuned:.2?}",
        fixes.len()
    );
    let started = std::time::Instant::now();
    stretched(&file[0], &fixes);
    println!("the stretcher, the same: {:.2?}", started.elapsed());
    assert!(
        all.as_secs_f64() < 5.0 && tuned.as_secs_f64() < 5.0,
        "{all:?} {tuned:?}"
    );
    assert!(one.as_secs_f64() < 0.5, "{one:?}");
}
