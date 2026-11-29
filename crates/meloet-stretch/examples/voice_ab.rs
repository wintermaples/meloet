//! Writes the listening set of 「音程を直す」: every voice with its notes moved by +1, +2, −2,
//! −5 and −12 semitones, made each way, and writes what was measured on each to
//! `measured.txt` in the same folder.
//!
//! - `stretch`: the stretcher as a clip that is also stretched in time is made
//!   (`render_fixed`);
//! - `psola`: the voice's own engine as it first was (`VoiceWay::First`);
//! - `v1` … `v5`: the other ways of the voice's own engine (`VoiceWay`), in the order of
//!   `VoiceWay::ALL`.
//!
//! For each: `all` moves every note, `alt` every second note (the seams between a moved note
//! and one that stayed).
//!
//! Each voice is also written moved as a whole by +2, −2 and −5 semitones, as a clip with
//! semitones of its own that is fixed or tuned too is made (`<voice>-whole-…`): by the
//! stretcher, as it was until now, and by the product's way of the voice's own engine, which
//! moves the voiced parts and leaves the rest.
//!
//! ```text
//! cargo run -p meloet-stretch --release --example voice_ab -- <out folder> [folder of 48 kHz wav files]
//! ```
//!
//! Without a folder only a made voice is written.
//!
//! What is measured, over the moved notes (the middle half of each):
//!
//! - `off`: how far the pitch is from where it was asked to be, in cents. Whole octaves are
//!   not counted: the detector takes a point an octave away now and then, in the file or in
//!   what was made (that a move of an octave is one is checked in `tests/voice.rs`);
//! - `louder`: how much louder the note is than it was sung, in dB;
//! - `breaks` and `unlike`: the wave around a moment is laid over the wave two periods on,
//!   in the file and in the made voice, every 2.5 ms where the file comes again well (0.9
//!   and more of 1.0). Where the made voice is less alike with itself than the file was,
//!   something was broken there: `unlike` is the mean of that loss (in percent of a wave
//!   that is all the same), `breaks` how many times a second it is more than 3 %;
//! - `env`: how much more the loudness of a long note (0.3 s and more) wobbles between 5 and
//!   40 times a second than in the file, in dB;
//! - `air`: the same for the top of the sound alone (above about 6 kHz: the breath of a
//!   voice more than its tone);
//! - `tone`: how far the levels of eight bands from 200 Hz to 8 kHz are from the file's,
//!   once the change of loudness is taken out, in dB;
//! - `made in`: the time the making took, in ms.

#[path = "../tests/common/voice.rs"]
mod voice;

use meloet_stretch::{
    Blob, Fix, PitchTrack, Preset, RenderError, Stretcher, VoiceWay, blobs, render_fixed,
    render_voice_as, track_pitch,
};
use std::convert::Infallible;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use voice::{Sound, rms_db, sing};

const SR: u32 = 48_000;
const MOVES: [f32; 5] = [1.0, 2.0, -2.0, -5.0, -12.0];
const WHOLE_MOVES: [f32; 3] = [2.0, -2.0, -5.0];
/// Frames between two moments the likeness is looked at (2.5 ms).
const GRID: usize = 120;
/// A loss of likeness above this is a break.
const BREAK: f64 = 0.03;
/// The likeness of the file under which a moment says nothing: the voice is rough or on
/// its way to another sound there, or the detector heard another pitch than it has.
const CLEAN: f64 = 0.9;
/// A note this long is a long note, in frames.
const LONG_NOTE: i64 = SR as i64 * 3 / 10;
const FFT: usize = 4096;
const BAND_EDGES: [f64; 9] = [
    200.0, 315.0, 500.0, 800.0, 1250.0, 2000.0, 3150.0, 5000.0, 8000.0,
];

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
    Stretch,
    Voice(VoiceWay),
}

/// The ways in the order they are written, with the name each has in the file names.
fn ways() -> Vec<(Way, String)> {
    let mut ways = vec![(Way::Stretch, "stretch".to_string())];
    let mut number = 0;
    for way in VoiceWay::ALL {
        let label = match way {
            VoiceWay::First => "psola".to_string(),
            _ => {
                number += 1;
                format!("v{number}")
            }
        };
        ways.push((Way::Voice(way), label));
    }
    ways
}

/// The voice with `fixes`, and moved as a whole by `transpose` semitones.
fn made(file: &[Vec<f32>], fixes: &[Fix], transpose: f32, way: Way) -> Vec<Vec<f32>> {
    let frames = file[0].len() as u64;
    let mut out = vec![Vec::with_capacity(frames as usize); file.len()];
    let write = |block: &[&[f32]]| {
        for (o, b) in out.iter_mut().zip(block) {
            o.extend_from_slice(b);
        }
        Ok(())
    };
    let stop = AtomicBool::new(false);
    let done: Result<(), RenderError<Infallible>> = match way {
        Way::Stretch => {
            let mut stretcher =
                Stretcher::new(file.len(), SR as f32, Preset::for_tuning(SR as f32))
                    .expect("stretcher");
            stretcher.set_formant_factor(1.0, true);
            render_fixed(
                &mut stretcher,
                frames,
                |j| j as f64,
                SR,
                fixes,
                None,
                transpose,
                read_from(file),
                write,
                |_| {},
                &stop,
            )
        }
        Way::Voice(way) => render_voice_as(
            way,
            file.len(),
            frames,
            0,
            SR,
            fixes,
            None,
            transpose,
            read_from(file),
            write,
            |_| {},
            &stop,
        ),
    };
    done.expect("render");
    out
}

fn period_of(note: f64) -> f64 {
    f64::from(SR) / (440.0 * 2f64.powf((note - 69.0) / 12.0))
}

/// How alike the wave around frame `t` is with the wave two periods on (the best near
/// there), over two periods each way: 1.0 the same wave. `None` where the wave ends.
fn likeness(x: &[f32], t: usize, period: f64) -> Option<f64> {
    let half = period.round() as usize;
    let (low, high) = (
        (2.0 * period * 0.94).floor() as usize,
        (2.0 * period * 1.06).ceil() as usize,
    );
    if t < half || t + high + half >= x.len() {
        return None;
    }
    let a = &x[t - half..=t + half];
    let own: f64 = a.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
    let mut best = -1.0f64;
    for d in low..=high {
        let b = &x[t + d - half..=t + d + half];
        let (mut xy, mut yy) = (0.0f64, 0.0f64);
        for (p, q) in a.iter().zip(b) {
            xy += f64::from(*p) * f64::from(*q);
            yy += f64::from(*q) * f64::from(*q);
        }
        let scale = (own * yy).sqrt();
        if scale > 0.0 {
            best = best.max(xy / scale);
        }
    }
    (best > -1.0).then_some(best)
}

/// The middle half of a blob, in frames.
fn middle(blob: &Blob, track: &PitchTrack) -> (usize, usize) {
    let (from, to) = blob.frames(track);
    let edge = (to - from) / 4;
    ((from + edge).max(0) as usize, (to - edge).max(0) as usize)
}

/// The moments the likeness is looked at: the frame, and the period the detector heard there.
fn moments(track: &PitchTrack, blob: &Blob) -> Vec<(usize, f64)> {
    let (a, b) = middle(blob, track);
    (a..b)
        .step_by(GRID)
        .filter_map(|t| Some((t, period_of(f64::from(track.note_at(t as f64)?)))))
        .collect()
}

/// In-place FFT of `re` and `im` (a power of two long).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -TAU / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = ((angle * k as f64).cos(), (angle * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        len <<= 1;
    }
}

/// Adds the power of `x[from..to]` in each band to `bands`.
fn add_bands(x: &[f32], from: usize, to: usize, bands: &mut [f64; 8]) {
    let to = to.min(x.len());
    let mut at = from;
    while at < to {
        let (mut re, mut im) = (vec![0.0f64; FFT], vec![0.0f64; FFT]);
        for (i, v) in re.iter_mut().enumerate() {
            let window = 0.5 - 0.5 * (TAU * i as f64 / FFT as f64).cos();
            *v = x
                .get(at + i)
                .filter(|_| at + i < to)
                .map_or(0.0, |s| f64::from(*s) * window);
        }
        fft(&mut re, &mut im);
        for (band, edges) in bands.iter_mut().zip(BAND_EDGES.windows(2)) {
            let bin = |hz: f64| (hz * FFT as f64 / f64::from(SR)).round() as usize;
            *band += (bin(edges[0])..bin(edges[1]))
                .map(|k| re[k] * re[k] + im[k] * im[k])
                .sum::<f64>();
        }
        at += FFT / 2;
    }
}

/// How much the loudness of `x[from..to]` wobbles between 5 and 40 times a second, in dB
/// (the root of the mean square of that part of the loudness in dB). The loudness is taken
/// over two periods every millisecond.
fn wobble(x: &[f32], from: usize, to: usize, period: f64) -> Option<f64> {
    let step = SR as usize / 1000;
    let half = period.round() as usize;
    if from < half || to + half >= x.len() || to <= from + 200 * step {
        return None;
    }
    let level: Vec<f64> = (from..to)
        .step_by(step)
        .map(|t| rms_db(&x[t - half..t + half]))
        .collect();
    let n = level.len();
    let mean = level.iter().sum::<f64>() / n as f64;
    let window: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())
        .collect();
    let all: f64 = window.iter().sum();
    let mut power = 0.0;
    let seconds = n as f64 / 1000.0;
    let (low, high) = ((5.0 * seconds).ceil() as usize, (40.0 * seconds) as usize);
    for k in low.max(2)..=high {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, (v, w)) in level.iter().zip(&window).enumerate() {
            let angle = TAU * (k * i) as f64 / n as f64;
            re += (v - mean) * w * angle.cos();
            im += (v - mean) * w * angle.sin();
        }
        // A wave of height 1 at this place gives `all / 2`; a Hann window lets each wave
        // into one and a half places.
        power += 2.0 * (re * re + im * im) / (all * all) / 1.5;
    }
    Some(power.sqrt())
}

/// The top of `x`: what is left after the difference of neighbours is taken four times
/// (under 3 kHz less than a fortieth, from 8 kHz on more than it was).
fn top_of(x: &[f32]) -> Vec<f32> {
    let mut y = x.to_vec();
    for _ in 0..4 {
        for i in (1..y.len()).rev() {
            y[i] -= y[i - 1];
        }
    }
    y
}

/// What was measured on one made voice.
#[derive(Clone, Copy, Default)]
struct Measured {
    cents: f64,
    loud: f64,
    notes: usize,
    breaks: f64,
    unlike: f64,
    wobble: f64,
    air: f64,
    tone: f64,
}

/// The likeness of the file at the moments of every blob, and the wobble of its long notes:
/// the same for every move.
struct Before {
    track: PitchTrack,
    likeness: Vec<Vec<Option<f64>>>,
    /// Of the whole sound, and of its top.
    wobble: Vec<Option<[f64; 2]>>,
}

/// The frames of a long note without its ends, and its period; `None` for a short one.
fn long_note(blob: &Blob, track: &PitchTrack) -> Option<(usize, usize, f64)> {
    let (from, to) = blob.frames(track);
    let inner = SR as i64 * 6 / 100;
    (to - from >= LONG_NOTE).then_some(())?;
    Some((
        (from + inner) as usize,
        (to - inner) as usize,
        period_of(f64::from(blob.note)),
    ))
}

fn before(file: &[Vec<f32>], track: &PitchTrack, notes: &[Blob]) -> Before {
    let x = &file[0];
    let two_on: Vec<Vec<Option<f64>>> = (notes.iter())
        .map(|blob| {
            (moments(track, blob).iter())
                .map(|&(t, period)| likeness(x, t, period))
                .collect()
        })
        .collect();
    let top = top_of(x);
    let wobble = (notes.iter())
        .map(|blob| {
            let (from, to, period) = long_note(blob, track)?;
            Some([
                wobble(x, from, to, period)?,
                wobble(&top, from, to, period)?,
            ])
        })
        .collect();
    Before {
        track: track.clone(),
        likeness: two_on,
        wobble,
    }
}

fn measured(
    file: &[Vec<f32>],
    out: &[Vec<f32>],
    was: &Before,
    notes: &[Blob],
    moved: &[(usize, Fix)],
) -> Measured {
    let (x, y) = (&file[0], &out[0]);
    let track = &was.track;
    let after = pitch_of(out);
    let top = top_of(y);
    let mut m = Measured::default();
    let (mut moments_seen, mut lost, mut broke) = (0usize, 0.0f64, 0usize);
    let (mut wobbles, mut long_notes) = ([0.0f64; 2], 0usize);
    let (mut bands_was, mut bands_is) = ([0.0f64; 8], [0.0f64; 8]);
    for &(index, fix) in moved {
        let blob = &notes[index];
        let ratio = 2f64.powf(f64::from(fix.semitones) / 12.0);
        let (a, b) = middle(blob, track);
        add_bands(x, a, b, &mut bands_was);
        add_bands(y, a, b, &mut bands_is);
        let mut breaking = false;
        for (&(t, period), base) in moments(track, blob).iter().zip(&was.likeness[index]) {
            let now = likeness(y, t, period / ratio);
            let (Some(base), Some(now)) = (base.filter(|b| *b >= CLEAN), now) else {
                breaking = false;
                continue;
            };
            let loss = (base - now).max(0.0);
            moments_seen += 1;
            lost += loss;
            if loss > BREAK && !breaking {
                broke += 1;
            }
            breaking = loss > BREAK;
        }
        if let (Some(base), Some((from, to, period))) = (was.wobble[index], long_note(blob, track))
        {
            let period = period / ratio;
            if let (Some(all), Some(air)) =
                (wobble(y, from, to, period), wobble(&top, from, to, period))
            {
                wobbles[0] += all - base[0];
                wobbles[1] += air - base[1];
                long_notes += 1;
            }
        }
        let asked = f64::from(fix.semitones) * 100.0;
        // Point by point, each at the octave it is nearest to.
        let off: Vec<f64> = (a / track.hop..b / track.hop)
            .filter_map(|i| Some((track.notes.get(i)?, after.notes.get(i)?)))
            .filter(|(was, is)| !was.is_nan() && !is.is_nan())
            .map(|(was, is)| f64::from(is - was) * 100.0 - asked)
            .map(|cents| cents - 1200.0 * (cents / 1200.0).round())
            .collect();
        if off.is_empty() {
            continue;
        }
        m.cents += (off.iter().sum::<f64>() / off.len() as f64).abs();
        let span = a..b.min(x.len());
        m.loud += rms_db(&y[span.clone()]) - rms_db(&x[span]);
        m.notes += 1;
    }
    let n = m.notes.max(1) as f64;
    (m.cents, m.loud) = (m.cents / n, m.loud / n);
    let seconds = (moments_seen * GRID) as f64 / f64::from(SR);
    m.breaks = broke as f64 / seconds.max(1e-9);
    m.unlike = 100.0 * lost / moments_seen.max(1) as f64;
    [m.wobble, m.air] = wobbles.map(|sum| sum / long_notes.max(1) as f64);
    let change: Vec<f64> = (bands_was.iter().zip(&bands_is))
        .map(|(was, is)| 10.0 * (is.max(1e-30) / was.max(1e-30)).log10())
        .collect();
    let mean = change.iter().sum::<f64>() / change.len() as f64;
    m.tone = change.iter().map(|c| (c - mean).abs()).sum::<f64>() / change.len() as f64;
    m
}

fn made_voice() -> Vec<Vec<f32>> {
    let melody = [57.0, 59.0, 60.0, 62.0, 64.0, 62.0, 60.0, 57.0];
    let one = sing(f64::from(SR), SR as usize * 9, |t| {
        let beat = (t / 1.0) as usize;
        let inside = t - beat as f64;
        if beat >= melody.len() {
            return Sound::Silence;
        }
        let vibrato = 0.25 * (TAU * 5.5 * t).sin() * (inside * 2.0).min(1.0);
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
    let ways = ways();
    // For each move and way: the sums of every row, and how many rows.
    let mut sums = vec![vec![(Measured::default(), 0.0f64, 0usize); ways.len()]; MOVES.len()];
    let mut table = String::from(
        "voice | notes | move | way | off (cents) | louder (dB) | breaks (/s) | unlike (%) | env (dB) | air (dB) | tone (dB) | made in (ms)\n",
    );
    for (name, file) in &voices {
        write_wav(&out_dir.join(format!("{name}-original.wav")), file).expect("write");
        let track = pitch_of(file);
        let notes = blobs(&track);
        let was = before(file, &track, &notes);
        for (step, semitones) in MOVES.into_iter().enumerate() {
            for (which, every) in [("all", 1), ("alt", 2)] {
                let moved: Vec<(usize, Fix)> = (notes.iter().enumerate().step_by(every))
                    .map(|(index, blob)| {
                        let (from, to) = blob.frames(&track);
                        let fix = Fix {
                            from: from as f64,
                            to: to as f64,
                            semitones,
                            flatten: 0.0,
                        };
                        (index, fix)
                    })
                    .collect();
                let fixes: Vec<Fix> = moved.iter().map(|(_, f)| *f).collect();
                for (w, (way, label)) in ways.iter().enumerate() {
                    let started = Instant::now();
                    let out = made(file, &fixes, 0.0, *way);
                    let took = started.elapsed().as_secs_f64() * 1000.0;
                    let m = measured(file, &out, &was, &notes, &moved);
                    let row = format!(
                        "{name} | {which} ({} of {}) | {semitones:+} | {label} | {:.1} | {:+.2} | {:.1} | {:.2} | {:+.2} | {:+.2} | {:.2} | {took:.0}",
                        m.notes,
                        moved.len(),
                        m.cents,
                        m.loud,
                        m.breaks,
                        m.unlike,
                        m.wobble,
                        m.air,
                        m.tone,
                    );
                    println!("{row}");
                    let _ = writeln!(table, "{row}");
                    let sum = &mut sums[step][w];
                    sum.0.cents += m.cents;
                    sum.0.loud += m.loud.abs();
                    sum.0.breaks += m.breaks;
                    sum.0.unlike += m.unlike;
                    sum.0.wobble += m.wobble;
                    sum.0.air += m.air;
                    sum.0.tone += m.tone;
                    sum.1 += took;
                    sum.2 += 1;
                    let file_name = format!("{name}-{semitones:+}-{which}-{label}.wav");
                    write_wav(&out_dir.join(file_name), &out).expect("write");
                }
            }
        }
        // Moved as a whole: no fixes, and every note is to be that much higher or lower.
        write_wav(&out_dir.join(format!("{name}-whole-original.wav")), file).expect("write");
        let product = Way::Voice(VoiceWay::PRODUCT);
        for semitones in WHOLE_MOVES {
            let moved: Vec<(usize, Fix)> = (notes.iter().enumerate())
                .map(|(index, blob)| {
                    let (from, to) = blob.frames(&track);
                    let fix = Fix {
                        from: from as f64,
                        to: to as f64,
                        semitones,
                        flatten: 0.0,
                    };
                    (index, fix)
                })
                .collect();
            let both = (ways.iter()).filter(|(way, _)| *way == Way::Stretch || *way == product);
            for (way, label) in both {
                let started = Instant::now();
                let out = made(file, &[], semitones, *way);
                let took = started.elapsed().as_secs_f64() * 1000.0;
                let m = measured(file, &out, &was, &notes, &moved);
                let row = format!(
                    "{name}-whole | all ({} of {}) | {semitones:+} | {label} | {:.1} | {:+.2} | {:.1} | {:.2} | {:+.2} | {:+.2} | {:.2} | {took:.0}",
                    m.notes,
                    moved.len(),
                    m.cents,
                    m.loud,
                    m.breaks,
                    m.unlike,
                    m.wobble,
                    m.air,
                    m.tone,
                );
                println!("{row}");
                let _ = writeln!(table, "{row}");
                let file_name = format!("{name}-whole-{semitones:+}-all-{label}.wav");
                write_wav(&out_dir.join(file_name), &out).expect("write");
            }
        }
    }
    let mut all = String::from(
        "The mean over every voice (all and alt; not the rows moved as a whole), for each move and way (louder: the mean of how far from 0):\n\
         move | way | off (cents) | louder (dB) | breaks (/s) | unlike (%) | env (dB) | air (dB) | tone (dB) | made in (ms)\n",
    );
    for (semitones, sums) in MOVES.iter().zip(&sums) {
        for ((_, label), (sum, took, rows)) in ways.iter().zip(sums) {
            let n = (*rows).max(1) as f64;
            let _ = writeln!(
                all,
                "{semitones:+} | {label} | {:.1} | {:.2} | {:.1} | {:.2} | {:+.2} | {:+.2} | {:.2} | {:.0}",
                sum.cents / n,
                sum.loud / n,
                sum.breaks / n,
                sum.unlike / n,
                sum.wobble / n,
                sum.air / n,
                sum.tone / n,
                took / n,
            );
        }
    }
    println!("\n{all}");
    fs::write(out_dir.join("measured.txt"), format!("{all}\n{table}")).expect("measured.txt");
}
