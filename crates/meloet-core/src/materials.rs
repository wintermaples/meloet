//! The materials of the shelf, off the core thread (docs/architecture.md 27-13):
//! looking through the person's folders for audio files (the thread `meloet-materials`),
//! the tempo and the key a file's name gives, and a trial made ready (the thread
//! `meloet-material`): the head of the file read, brought to the engine's rate and, when it
//! has a tempo, to the song's, its pitch kept, as audio clips are stretched.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use meloet_model::{Meter, Tempo, pick_onset_guess, source_tempo_guesses};
use meloet_protocol::{AUDIO_EXTENSIONS, MATERIAL_TRIAL_MAX_S, MaterialKey};
use meloet_sound::material::MaterialSound;
use meloet_stretch::{Preset, RenderError, Stretcher, guess_tempo, onsets_of, render};

use crate::audiofiles::decode::Decoder;
use crate::audiofiles::resample::Resample;
use crate::audiofiles::wav::WavPcm;
use crate::pcm::PcmFile;

/// How deep under a folder files are looked for.
pub const SCAN_DEPTH_MAX: usize = 12;
/// The most entries of folders read in one folder's look, files and folders together: a
/// folder as large as a whole disk ends there.
pub const SCAN_ENTRIES_MAX: usize = 200_000;
/// Files found are told in bundles of this many.
const BUNDLE: usize = 200;
/// A trial that was cut short ends in this long a fade.
const CUT_FADE_S: f64 = 0.01;
/// A tempo nearer than this to the song's (as a ratio) is heard as it is.
const SAME_TEMPO: f64 = 1.001;

/// A file found in a folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    /// The place inside the folder, with "/".
    pub rel: String,
    /// Frames at `rate`, when the file says so in its head.
    pub frames: Option<u64>,
    /// 0 when it is not known (`online_only`).
    pub rate: u32,
    /// Its bytes are not on this PC ([`meloet_os::fs::online_only`]): it was not opened, as
    /// reading its head would have made Windows fetch it.
    pub online_only: bool,
}

/// What the thread that looks through the folders says.
#[derive(Debug, Clone, PartialEq)]
pub enum ScanNews {
    /// Files found in `folder`; `done`: the folder was looked through (`missing`: it is not
    /// there, or cannot be read).
    Found {
        ticket: u64,
        folder: PathBuf,
        files: Vec<Found>,
        done: bool,
        missing: bool,
    },
    /// Every folder was looked through; `cut`: there were more files than the room.
    Over { ticket: u64, cut: bool },
}

fn is_audio(path: &Path) -> bool {
    (path.extension().and_then(|e| e.to_str()))
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

/// The length and the rate a file says in its head, without decoding it; `None` for one
/// that does not open as audio.
fn probe(path: &Path) -> Option<(Option<u64>, u32)> {
    if let Ok(wav) = WavPcm::open(path) {
        return Some((Some(wav.frames()), wav.sample_rate()));
    }
    let decoder = Decoder::open(path).ok()?;
    let frames = decoder.header_frames().filter(|&f| f > 0);
    Some((frames, decoder.sample_rate()))
}

/// Looks through `folder` and the folders under it (not those whose names start with a
/// dot, nor links to folders), at most `room` files. Each bundle goes to `each` as it is
/// found. Returns whether the folder is missing and whether files were left out. A file whose
/// bytes are not on this PC is listed without being opened.
pub fn scan_folder(
    folder: &Path,
    room: usize,
    stop: &dyn Fn() -> bool,
    each: &mut dyn FnMut(Vec<Found>),
) -> (bool, bool) {
    let elsewhere = |_: &Path, meta: &std::fs::Metadata| meloet_os::fs::online_only(meta);
    scan_folder_with(folder, room, stop, &elsewhere, each)
}

/// [`scan_folder`], with `elsewhere` saying of a file (its path, and the facts of its entry
/// in the folder, or of the file a link leads to) whether its bytes are not on this PC.
pub(crate) fn scan_folder_with(
    folder: &Path,
    room: usize,
    stop: &dyn Fn() -> bool,
    elsewhere: &dyn Fn(&Path, &std::fs::Metadata) -> bool,
    each: &mut dyn FnMut(Vec<Found>),
) -> (bool, bool) {
    if !folder.is_dir() {
        return (true, false);
    }
    let mut stack = vec![(folder.to_path_buf(), 0usize)];
    let mut bundle = Vec::new();
    let (mut found, mut entries, mut cut) = (0usize, 0usize, false);
    'walk: while let Some((dir, depth)) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut here: Vec<_> = read.flatten().collect();
        here.sort_by_key(|e| e.file_name());
        let mut below = Vec::new();
        for entry in here {
            entries += 1;
            if entries > SCAN_ENTRIES_MAX || stop() {
                cut |= entries > SCAN_ENTRIES_MAX;
                break 'walk;
            }
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < SCAN_DEPTH_MAX {
                    below.push((path, depth + 1));
                }
                continue;
            }
            if !(kind.is_file() || kind.is_symlink()) || !is_audio(&path) {
                continue;
            }
            // The facts of a plain file come with the folder's entry; a link to a file is
            // taken, one to a folder is not followed. Neither fetches a file's bytes.
            let meta = if kind.is_file() {
                entry.metadata()
            } else {
                std::fs::metadata(&path)
            };
            let Some(meta) = meta.ok().filter(|m| m.is_file()) else {
                continue;
            };
            if found >= room {
                cut = true;
                break 'walk;
            }
            let online_only = elsewhere(&path, &meta);
            let (frames, rate) = if online_only {
                (None, 0)
            } else {
                let Some(head) = probe(&path) else {
                    continue;
                };
                head
            };
            let rel = (path.strip_prefix(folder).unwrap_or(&path))
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            bundle.push(Found {
                path,
                rel,
                frames,
                rate,
                online_only,
            });
            found += 1;
            if bundle.len() >= BUNDLE {
                each(std::mem::take(&mut bundle));
            }
        }
        // Popped in the order of their names.
        stack.extend(below.into_iter().rev());
    }
    if !bundle.is_empty() {
        each(bundle);
    }
    (false, cut)
}

/// The parts of a name: what lies between spaces, `_`, `-`, brackets and the like.
fn tokens(stem: &str) -> impl Iterator<Item = &str> {
    stem.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '_' | '-' | '(' | ')' | '[' | ']' | ',' | '+' | '=' | '・'
            )
    })
    .filter(|t| !t.is_empty())
}

fn bpm_of(number: &str) -> Option<Tempo> {
    let bpm: f64 = number.parse().ok()?;
    (40.0..=300.0)
        .contains(&bpm)
        .then(|| Tempo::from_bpm(bpm))
        .flatten()
}

/// The tempo in a file's name: 「120bpm」, 「120 BPM」, 「bpm120」 (marked, taken as it is);
/// else a plain number of 60 to 200 (「loop_96_Am」), taken only when the file is a whole
/// number of beats long at it (two at least, within 2 %), so that a number that only counts
/// files is not read as a tempo.
pub fn name_tempo(stem: &str, seconds: Option<f64>) -> Option<Tempo> {
    let parts: Vec<&str> = tokens(stem).collect();
    let marked = |p: &str| p.eq_ignore_ascii_case("bpm");
    for (i, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        if let Some(number) = lower.strip_suffix("bpm").filter(|n| !n.is_empty())
            && let Some(t) = bpm_of(number)
        {
            return Some(t);
        }
        if let Some(number) = lower.strip_prefix("bpm").filter(|n| !n.is_empty())
            && let Some(t) = bpm_of(number)
        {
            return Some(t);
        }
        if marked(part) {
            let next = parts.get(i + 1).and_then(|n| bpm_of(n));
            let before = i.checked_sub(1).and_then(|b| bpm_of(parts[b]));
            if let Some(t) = before.or(next) {
                return Some(t);
            }
        }
    }
    let seconds = seconds.filter(|s| *s > 0.0)?;
    parts.iter().rev().find_map(|part| {
        if !(2..=3).contains(&part.len()) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let bpm: f64 = part.parse().ok()?;
        if !(60.0..=200.0).contains(&bpm) {
            return None;
        }
        let beats = seconds * bpm / 60.0;
        let whole = beats.round();
        (whole >= 2.0 && ((beats - whole) / whole).abs() < 0.02)
            .then(|| Tempo::from_bpm(bpm))
            .flatten()
    })
}

/// The key in a file's name: a part that is a capital note letter, a sharp or a flat, and
/// 「m」, 「min」, 「minor」, 「maj」, 「major」 or 「M」 (「Am」, 「F#」, 「Bbmin」). Of
/// several, the last.
pub fn name_key(stem: &str) -> Option<MaterialKey> {
    tokens(stem).filter_map(key_of).last()
}

fn key_of(part: &str) -> Option<MaterialKey> {
    let mut chars = part.chars();
    let letter = chars.next()?;
    let natural = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, rest) = match rest.chars().next() {
        Some(c @ ('#' | '♯')) => (1, &rest[c.len_utf8()..]),
        Some('♭') => (11, &rest['♭'.len_utf8()..]),
        // 「Bb」 is B flat; 「Bbm」 B flat minor.
        Some('b') => (11, &rest[1..]),
        _ => (0, rest),
    };
    let minor = match rest {
        "" | "M" | "maj" | "Maj" | "major" | "Major" => false,
        "m" | "min" | "Min" | "minor" | "Minor" => true,
        _ => return None,
    };
    Some(MaterialKey {
        root: (natural + shift) % 12,
        minor,
    })
}

/// `tempo`, or twice or half as fast as many times as brings it nearest to `song` (as a
/// ratio): a loop of 174 in a song of 87 sounds at its own speed, two of its beats to one.
pub fn fold_tempo(tempo: f64, song: f64) -> f64 {
    if !(tempo > 0.0 && song > 0.0 && tempo.is_finite() && song.is_finite()) {
        return tempo;
    }
    let mut t = tempo;
    while t / song > std::f64::consts::SQRT_2 {
        t /= 2.0;
    }
    while song / t > std::f64::consts::SQRT_2 {
        t *= 2.0;
    }
    t
}

/// What a trial is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct TrialAsk {
    pub path: PathBuf,
    /// The engine's rate.
    pub rate: u32,
    /// The song's tempo where the trial is heard, and its meter there.
    pub song_bpm: f64,
    pub meter: Meter,
    /// The tempo the material has (its name's), before it is folded to the song's.
    pub tempo: Option<f64>,
    /// Its onsets are to say its tempo (it has none from its name, and none was found yet).
    pub guess: bool,
    /// A sound is to be made; else only the tempo is looked for.
    pub play: bool,
}

/// A trial made ready.
#[derive(Debug, Clone)]
pub struct Trial {
    /// At the engine's rate and the song's tempo; `None` when only the tempo was asked.
    pub sound: Option<Arc<MaterialSound>>,
    /// The file's frames at its own rate, when all of it was read.
    pub frames: Option<u64>,
    pub file_rate: u32,
    /// `TrialAsk::guess`: the tempo the onsets give, near the song's (`None`: they keep no
    /// beat).
    pub guessed: Option<Option<Tempo>>,
}

impl PartialEq for Trial {
    fn eq(&self, other: &Trial) -> bool {
        let same_sound = match (&self.sound, &other.sound) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_sound
            && (self.frames, self.file_rate, self.guessed)
                == (other.frames, other.file_rate, other.guessed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Missing,
    Unreadable,
    /// Given up: a later trial was asked.
    Stopped,
}

/// The head of the file, at most [`MATERIAL_TRIAL_MAX_S`] seconds, as one or two channels.
/// Returns the channels, the rate, whether all of the file was read.
fn read_head(path: &Path, stop: &dyn Fn() -> bool) -> Result<(Vec<Vec<f32>>, u32, bool), Problem> {
    if !path.is_file() {
        return Err(Problem::Missing);
    }
    let mut decoder = Decoder::open(path).map_err(|_| Problem::Unreadable)?;
    let rate = decoder.sample_rate();
    let most = u64::from(MATERIAL_TRIAL_MAX_S) * u64::from(rate);
    let mut planes: Vec<Vec<f32>> = Vec::new();
    let mut whole = true;
    let mut frames = 0u64;
    loop {
        if stop() {
            return Err(Problem::Stopped);
        }
        let Some((channels, block)) = decoder.next_block().map_err(|_| Problem::Unreadable)? else {
            break;
        };
        let width = usize::from(channels);
        if planes.is_empty() {
            planes = vec![Vec::new(); width];
        }
        for frame in block.chunks_exact(width) {
            if frames >= most {
                whole = false;
                break;
            }
            for (plane, &s) in planes.iter_mut().zip(frame) {
                plane.push(if s.is_finite() { s } else { 0.0 });
            }
            frames += 1;
        }
        if !whole {
            break;
        }
    }
    if planes.first().is_none_or(|p| p.is_empty()) {
        return Err(Problem::Unreadable);
    }
    Ok((planes, rate, whole))
}

fn resampled(planes: Vec<Vec<f32>>, from: u32, to: u32) -> Result<Vec<Vec<f32>>, Problem> {
    if from == to {
        return Ok(planes);
    }
    let width = planes.len();
    let mut resample = Resample::new(from, to, width as u8).map_err(|_| Problem::Unreadable)?;
    let mut out: Vec<Vec<f32>> = vec![Vec::new(); width];
    let mut sink = |interleaved: &[f32]| -> std::io::Result<()> {
        for frame in interleaved.chunks_exact(width) {
            for (plane, &s) in out.iter_mut().zip(frame) {
                plane.push(s);
            }
        }
        Ok(())
    };
    let frames = planes[0].len();
    let mut block = Vec::with_capacity(4_096 * width);
    for start in (0..frames).step_by(4_096) {
        block.clear();
        for i in start..(start + 4_096).min(frames) {
            block.extend(planes.iter().map(|p| p[i]));
        }
        resample
            .push(&block, &mut sink)
            .map_err(|_| Problem::Unreadable)?;
    }
    resample
        .finish(&mut sink)
        .map_err(|_| Problem::Unreadable)?;
    Ok(out)
}

/// `planes` (at `rate`) heard `speed` times as fast, the pitch kept.
pub(crate) fn stretched(
    planes: &[Vec<f32>],
    rate: u32,
    speed: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Vec<f32>>, Problem> {
    let width = planes.len();
    let frames = planes[0].len();
    let mut stretcher =
        Stretcher::new(width, rate as f32, Preset::Cheaper).map_err(|_| Problem::Unreadable)?;
    let out_frames = (frames as f64 / speed).round() as u64;
    let mut out: Vec<Vec<f32>> = vec![Vec::with_capacity(out_frames as usize); width];
    let read = |start: i64, channels: &mut [&mut [f32]]| -> Result<(), ()> {
        if stop() {
            return Err(());
        }
        for (channel, plane) in channels.iter_mut().zip(planes) {
            for (k, s) in channel.iter_mut().enumerate() {
                let at = start + k as i64;
                *s = usize::try_from(at)
                    .ok()
                    .and_then(|i| plane.get(i))
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        Ok(())
    };
    let write = |channels: &[&[f32]]| -> Result<(), ()> {
        for (plane, channel) in out.iter_mut().zip(channels) {
            plane.extend_from_slice(channel);
        }
        Ok(())
    };
    let cancel = AtomicBool::new(false);
    let p = |j: u64| j as f64 * speed;
    match render(&mut stretcher, out_frames, p, read, write, |_| {}, &cancel) {
        Ok(()) => Ok(out),
        Err(RenderError::Io(())) if stop() => Err(Problem::Stopped),
        Err(_) => Err(Problem::Unreadable),
    }
}

/// Makes the trial `ask` names. `stop` is asked between pieces of the work.
pub fn prepare_trial(ask: &TrialAsk, stop: &dyn Fn() -> bool) -> Result<Trial, Problem> {
    let (planes, file_rate, whole) = read_head(&ask.path, stop)?;
    let read = planes[0].len() as u64;
    let frames = whole.then_some(read);
    let guessed = ask.guess.then(|| {
        let mono: Vec<f32> = match &planes[..] {
            [one] => one.clone(),
            [l, r, ..] => l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect(),
            [] => Vec::new(),
        };
        let onsets = onsets_of(&mono, file_rate);
        let by_length = frames
            .map(|f| source_tempo_guesses(f, file_rate, ask.meter))
            .unwrap_or_default();
        guess_tempo(&onsets, file_rate)
            .and_then(|bpm| pick_onset_guess(bpm, &by_length, ask.song_bpm))
            .map(|g| g.tempo)
    });
    if !ask.play {
        return Ok(Trial {
            sound: None,
            frames,
            file_rate,
            guessed,
        });
    }
    let tempo = ask
        .tempo
        .or_else(|| guessed.flatten().map(Tempo::bpm))
        .map(|t| fold_tempo(t, ask.song_bpm));
    let mut planes = resampled(planes, file_rate, ask.rate)?;
    if let Some(tempo) = tempo {
        let speed = ask.song_bpm / tempo;
        if !(1.0 / SAME_TEMPO..=SAME_TEMPO).contains(&speed) {
            planes = stretched(&planes, ask.rate, speed, stop)?;
        }
    }
    if !whole {
        let fade = ((CUT_FADE_S * f64::from(ask.rate)) as usize).max(1);
        for plane in &mut planes {
            let n = plane.len();
            for (k, s) in plane[n.saturating_sub(fade)..].iter_mut().enumerate() {
                *s *= 1.0 - (k + 1) as f32 / fade as f32;
            }
        }
    }
    let mut planes = planes.into_iter();
    let left = planes.next().unwrap_or_default();
    let right = planes.next().unwrap_or_else(|| left.clone());
    Ok(Trial {
        sound: Some(Arc::new(MaterialSound::new(left, right))),
        frames,
        file_rate,
        guessed,
    })
}

#[cfg(test)]
mod tests;
