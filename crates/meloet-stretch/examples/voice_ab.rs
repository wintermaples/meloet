//! Writes the listening set of 「音程を直す」: every voice with its notes moved by +1, +2, −2,
//! −5 and −12 semitones, made three ways, and prints what was measured on each.
//!
//! - `old`: the stretcher as meloet 0.7.0 drove it (no tonality limit, the stretcher's own
//!   guess of the pitch for the formant step);
//! - `stretch`: the stretcher as a clip that is also stretched or transposed is made now
//!   (`render_fixed`);
//! - `psola`: the voice's own engine (`render_voice`).
//!
//! For each: `all` moves every note, `alt` every second note (the seams between a moved note
//! and one that stayed).
//!
//! ```text
//! cargo run -p meloet-stretch --release --example voice_ab -- <out folder> [folder of 48 kHz wav files]
//! ```
//!
//! Without a folder only a made voice is written.

#[path = "../tests/common/voice.rs"]
mod voice;

use meloet_stretch::{
    Blob, Fix, PitchTrack, Preset, RenderError, Stretcher, blobs, fix_curve, mean_note,
    render_bent, render_fixed, render_voice, track_pitch,
};
use std::convert::Infallible;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use voice::{Sound, rms_db, sing};

const SR: u32 = 48_000;
const MOVES: [f32; 5] = [1.0, 2.0, -2.0, -5.0, -12.0];

fn read_wav(path: &Path) -> Result<Vec<Vec<f32>>, String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let u32_at =
        |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let (mut format, mut channels, mut rate, mut bits) = (0u16, 0usize, 0u32, 0usize);
    let mut at = 12;
    while at + 8 <= data.len() {
        let (id, len) = (&data[at..at + 4], u32_at(at + 4) as usize);
        let body = at + 8;
        let end = (body + len).min(data.len());
        if id == b"fmt " {
            format = u16_at(body);
            channels = u16_at(body + 2) as usize;
            rate = u32_at(body + 4);
            bits = u16_at(body + 14) as usize;
            if format == 0xfffe {
                format = u16_at(body + 24);
            }
        } else if id == b"data" {
            if rate != SR || channels == 0 {
                return Err(format!("want {SR} Hz, got {rate} Hz, {channels} channels"));
            }
            let width = bits / 8;
            let mut out = vec![Vec::new(); channels];
            for frame in data[body..end].chunks_exact(width * channels) {
                for (c, b) in frame.chunks_exact(width).enumerate() {
                    out[c].push(match (format, bits) {
                        (1, 16) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0,
                        (1, 24) => {
                            (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0
                        }
                        (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        _ => return Err(format!("format {format} with {bits} bits")),
                    });
                }
            }
            return Ok(out);
        }
        at = body + len + (len & 1);
    }
    Err("no data".into())
}

fn write_wav(path: &Path, channels: &[Vec<f32>]) -> std::io::Result<()> {
    let frames = channels[0].len();
    let bytes = frames * channels.len() * 3;
    let mut out = Vec::with_capacity(44 + bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(channels.len() as u16).to_le_bytes());
    out.extend_from_slice(&SR.to_le_bytes());
    out.extend_from_slice(&(SR * channels.len() as u32 * 3).to_le_bytes());
    out.extend_from_slice(&(channels.len() as u16 * 3).to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(bytes as u32).to_le_bytes());
    for i in 0..frames {
        for c in channels {
            let v = (c[i].clamp(-1.0, 1.0) as f64 * 8_388_607.0).round() as i32;
            out.extend_from_slice(&v.to_le_bytes()[..3]);
        }
    }
    fs::write(path, out)
}

fn read_from(
    file: &[Vec<f32>],
) -> impl FnMut(i64, &mut [&mut [f32]]) -> Result<(), Infallible> + '_ {
    move |start, channels| {
        for (c, out) in channels.iter_mut().enumerate() {
            for (i, v) in out.iter_mut().enumerate() {
                let at = start + i as i64;
                *v = usize::try_from(at)
                    .ok()
                    .and_then(|at| file[c].get(at))
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        Ok(())
    }
}

fn pitch_of(file: &[Vec<f32>]) -> PitchTrack {
    let got: Result<_, RenderError<Infallible>> = track_pitch(
        SR,
        file.len(),
        0,
        file[0].len() as i64,
        read_from(file),
        |_| {},
        &AtomicBool::new(false),
    );
    got.expect("pitch")
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Old,
    Stretch,
    Psola,
}

fn made(file: &[Vec<f32>], fixes: &[Fix], way: Way) -> Vec<Vec<f32>> {
    let frames = file[0].len() as u64;
    let mut out = vec![Vec::with_capacity(frames as usize); file.len()];
    let write = |block: &[&[f32]]| {
        for (o, b) in out.iter_mut().zip(block) {
            o.extend_from_slice(b);
        }
        Ok(())
    };
    let stop = AtomicBool::new(false);
    let stretcher = || {
        let mut st = Stretcher::new(file.len(), SR as f32, Preset::for_tuning(SR as f32))
            .expect("stretcher");
        st.set_formant_factor(1.0, true);
        st
    };
    let done: Result<(), RenderError<Infallible>> = match way {
        Way::Old => {
            let track = pitch_of(file);
            let curve = fix_curve(&track, fixes, None, SR, frames, |j| j as f64);
            let mut st = stretcher();
            st.set_transpose_semitones(0.0, None);
            render_bent(
                &mut st,
                frames,
                |j| j as f64,
                |st, frame| st.set_transpose_semitones(curve.at(frame), None),
                read_from(file),
                write,
                |_| {},
                &stop,
            )
        }
        Way::Stretch => render_fixed(
            &mut stretcher(),
            frames,
            |j| j as f64,
            SR,
            fixes,
            None,
            0.0,
            read_from(file),
            write,
            |_| {},
            &stop,
        ),
        Way::Psola => render_voice(
            file.len(),
            frames,
            0,
            SR,
            fixes,
            None,
            read_from(file),
            write,
            |_| {},
            &stop,
        ),
    };
    done.expect("render");
    out
}

/// Over the moved notes: the mean of how far the pitch is from where it was asked to be, in
/// cents (the middle of each note), and of how much louder the note is, in dB.
fn measured(
    file: &[Vec<f32>],
    out: &[Vec<f32>],
    before: &PitchTrack,
    moved: &[(Blob, Fix)],
) -> (f64, f64, usize) {
    let after = pitch_of(out);
    let (mut cents, mut loud, mut count) = (0.0, 0.0, 0usize);
    for (blob, fix) in moved {
        let (from, to) = blob.frames(before);
        let edge = (to - from) as f64 * 0.25;
        let (a, b) = (from as f64 + edge, to as f64 - edge);
        let (Some(was), Some(is)) = (mean_note(before, a, b), mean_note(&after, a, b)) else {
            continue;
        };
        // An octave down may be under what the detector looks for.
        cents += (f64::from(is - was) * 100.0 - f64::from(fix.semitones) * 100.0).abs();
        let span = a as usize..(b as usize).min(file[0].len());
        loud += rms_db(&out[0][span.clone()]) - rms_db(&file[0][span]);
        count += 1;
    }
    let n = count.max(1) as f64;
    (cents / n, loud / n, count)
}

fn made_voice() -> Vec<Vec<f32>> {
    let melody = [57.0, 59.0, 60.0, 62.0, 64.0, 62.0, 60.0, 57.0];
    let one = sing(f64::from(SR), SR as usize * 9, |t| {
        let beat = (t / 1.0) as usize;
        let inside = t - beat as f64;
        if beat >= melody.len() {
            return Sound::Silence;
        }
        let vibrato = 0.25 * (std::f64::consts::TAU * 5.5 * t).sin() * (inside * 2.0).min(1.0);
        match beat % 4 {
            // Sung right after the note before it, with a slide.
            1 | 2 => {
                let from = melody[beat - 1];
                let slide = (inside / 0.05).min(1.0);
                Sound::Note(from + (melody[beat] - from) * slide + vibrato)
            }
            3 if inside > 0.8 => Sound::Silence,
            0 if inside < 0.12 => Sound::Noise,
            _ => Sound::Note(melody[beat] + vibrato),
        }
    });
    vec![one]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out_dir = args
        .next()
        .expect("usage: voice_ab <out folder> [wav folder]");
    let out_dir = Path::new(&out_dir);
    fs::create_dir_all(out_dir).expect("out folder");
    let mut voices: Vec<(String, Vec<Vec<f32>>)> = vec![("made-voice".into(), made_voice())];
    if let Some(folder) = args.next() {
        let mut paths: Vec<_> = fs::read_dir(&folder)
            .expect("wav folder")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "wav"))
            .collect();
        paths.sort();
        for path in paths {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            match read_wav(&path) {
                Ok(file) => voices.push((name, file)),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
    }

    println!("voice | notes | move | way | off (cents) | louder (dB) | made in (ms)");
    for (name, file) in &voices {
        write_wav(&out_dir.join(format!("{name}-original.wav")), file).expect("write");
        let track = pitch_of(file);
        let notes = blobs(&track);
        for semitones in MOVES {
            for (which, every) in [("all", 1), ("alt", 2)] {
                let moved: Vec<(Blob, Fix)> = (notes.iter().step_by(every))
                    .map(|blob| {
                        let (from, to) = blob.frames(&track);
                        let fix = Fix {
                            from: from as f64,
                            to: to as f64,
                            semitones,
                            flatten: 0.0,
                        };
                        (*blob, fix)
                    })
                    .collect();
                let fixes: Vec<Fix> = moved.iter().map(|(_, f)| *f).collect();
                for (way, label) in [
                    (Way::Old, "old"),
                    (Way::Stretch, "stretch"),
                    (Way::Psola, "psola"),
                ] {
                    let started = Instant::now();
                    let out = made(file, &fixes, way);
                    let took = started.elapsed().as_secs_f64() * 1000.0;
                    let (cents, loud, count) = measured(file, &out, &track, &moved);
                    println!(
                        "{name} | {which} ({count} of {}) | {semitones:+} | {label} | {cents:.1} | {loud:+.2} | {took:.0}",
                        moved.len()
                    );
                    let file_name = format!("{name}-{semitones:+}-{which}-{label}.wav");
                    write_wav(&out_dir.join(file_name), &out).expect("write");
                }
            }
        }
    }
}
