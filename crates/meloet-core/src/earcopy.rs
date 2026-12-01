//! Round 14 E12, the ear-copy desk, off the core thread (the thread `meloet-earcopy`): the
//! part of the song a source has, read as the song plays it, the focus laid on it, the notes
//! found in it ([`meloet_stretch::ear_notes`]), and the part heard slower with its pitch kept
//! (Signalsmith Stretch, as a material's trial). The rules are in `state/earcopy.rs`.
//!
//! Everything is in frames of the song at the rate the engine runs at: the reference's frame
//! `f` sounds at the song's frame `f` (it plays from the song's head), and a track's audio is
//! read through the same [`FeedClip`]s the read-ahead thread plays (made audio where it is
//! there), without the clips' volume and fades.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use meloet_model::song::Clip;
use meloet_sound::material::MaterialSound;
use meloet_stretch::{EarNote, Focus, ear_notes, ear_pitch, focus_on};

use crate::audiofiles::wav::WavPcm;
use crate::pcm::{FeedClip, PcmFile, PcmStore};

/// Frames read at a time.
const CHUNK: usize = 8_192;
/// The ends of the part heard fade in and out over this, so that the loop's seam does not
/// click (seconds).
const SEAM_FADE_S: f64 = 0.005;

/// Where the part is read from, as the rules name it.
#[derive(Debug, Clone, PartialEq)]
pub enum EarFrom {
    /// The reference made ready (`reference::Prepared::pcm`): a wav at the engine's rate.
    Reference { pcm: PathBuf },
    /// The audio clips of a vocal track that lie over the part.
    Clips(Vec<Arc<Clip>>),
}

/// What `Effect::EarCopy` asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct EarAsk {
    pub from_audio: EarFrom,
    /// The engine's rate.
    pub rate: u32,
    /// The part, in song frames at `rate`.
    pub from: u64,
    pub to: u64,
    pub focus: Focus,
    /// Find the notes.
    pub find: bool,
    /// Make the part heard at this speed, in percent.
    pub speed: Option<u8>,
    /// What the part heard is multiplied by (the reference's match gain).
    pub gain: f32,
}

/// The audio of [`EarAsk::from_audio`] as the thread reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum EarAudio {
    Reference { pcm: PathBuf },
    Clips(Vec<FeedClip>),
}

/// What the thread made.
#[derive(Debug, Clone, PartialEq)]
pub struct EarMade {
    /// The notes found, their frames counted from the part's head; `None` when not asked.
    pub notes: Option<Vec<EarNote>>,
    /// The part heard at the speed asked; `None` when not asked.
    pub sound: Option<Arc<MaterialSound>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarProblem {
    /// Not one of the files the part needs opens or reads.
    Unreadable,
    /// Given up: something else was asked since.
    Stopped,
}

/// The answer to `Effect::EarCopy`, with the ticket it was asked under.
#[derive(Debug, Clone, PartialEq)]
pub struct EarNews {
    pub ticket: u64,
    pub result: Result<EarMade, EarProblem>,
}

/// The song frames `from..to` of `audio` at `rate`, as two channels (one channel is put in
/// both).
pub fn read_part(
    store: &dyn PcmStore,
    audio: &EarAudio,
    rate: u32,
    from: u64,
    to: u64,
    cancel: &AtomicBool,
) -> Result<[Vec<f32>; 2], EarProblem> {
    let frames = to.saturating_sub(from) as usize;
    let mut planes = [vec![0.0f32; frames], vec![0.0f32; frames]];
    let whole;
    let (feeds, reference) = match audio {
        EarAudio::Reference { pcm } => {
            let wav = WavPcm::open(pcm).map_err(|_| EarProblem::Unreadable)?;
            if wav.sample_rate() != rate {
                return Err(EarProblem::Unreadable);
            }
            let end = PcmFile::frames(&wav);
            whole = [FeedClip {
                start: 0,
                end,
                uid: [0; 16],
                made: None,
                file_frame: 0,
                file_end: end as i64,
                lead: 0,
                tail: 0,
            }];
            (&whole[..], Some(pcm))
        }
        EarAudio::Clips(feeds) => (&feeds[..], None),
    };
    let mut opened = 0;
    let mut wanted = 0;
    let mut raw = Vec::new();
    for feed in feeds {
        let (a, b) = (feed.start.max(from), feed.end.min(to));
        if a >= b {
            continue;
        }
        wanted += 1;
        let file: Option<Box<dyn PcmFile>> = match (reference, feed.made) {
            (Some(pcm), _) => WavPcm::open(pcm)
                .ok()
                .map(|w| Box::new(w) as Box<dyn PcmFile>),
            (None, Some(key)) => store.open_made(&key, rate),
            (None, None) => store.open(&feed.uid, rate),
        };
        let Some(mut file) = file else {
            continue;
        };
        opened += 1;
        let channels = usize::from(file.channels().clamp(1, 2));
        let end = (feed.file_end.max(0) as u64).min(file.frames());
        let mut at = a;
        while at < b {
            if cancel.load(Relaxed) {
                return Err(EarProblem::Stopped);
            }
            let file_frame = feed.file_frame + (at - feed.start) as i64;
            if file_frame < 0 {
                at += (file_frame.unsigned_abs()).min(b - at);
                continue;
            }
            let file_frame = file_frame as u64;
            if file_frame >= end {
                break;
            }
            let n = (CHUNK as u64).min(b - at).min(end - file_frame) as usize;
            raw.resize(n * channels, 0.0);
            let got = file
                .read(file_frame, &mut raw)
                .map_err(|_| EarProblem::Unreadable)?;
            for k in 0..got {
                let gain = feed.seam_gain(at + k as u64);
                let i = (at - from) as usize + k;
                let (l, r) = (raw[k * channels], raw[k * channels + channels - 1]);
                planes[0][i] += if l.is_finite() { l * gain } else { 0.0 };
                planes[1][i] += if r.is_finite() { r * gain } else { 0.0 };
            }
            if got < n {
                break;
            }
            at += n as u64;
        }
    }
    if wanted > 0 && opened == 0 {
        return Err(EarProblem::Unreadable);
    }
    Ok(planes)
}

/// Does what `ask` asks for with the audio `audio` (what the service made of
/// `ask.from_audio`). Not for the core thread: a part of 30 seconds takes a moment.
pub fn make(
    store: &dyn PcmStore,
    audio: &EarAudio,
    ask: &EarAsk,
    cancel: &AtomicBool,
) -> Result<EarMade, EarProblem> {
    let mut planes = read_part(store, audio, ask.rate, ask.from, ask.to, cancel)?;
    for plane in &mut planes {
        focus_on(plane, ask.rate, ask.focus);
    }
    let notes = if ask.find {
        let mono: Vec<f32> = (planes[0].iter().zip(&planes[1]))
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        let track = ear_pitch(&mono, ask.rate, ask.focus, cancel).ok_or_else(|| {
            if cancel.load(Relaxed) {
                EarProblem::Stopped
            } else {
                EarProblem::Unreadable
            }
        })?;
        Some(ear_notes(&track, &mono, ask.rate))
    } else {
        None
    };
    if cancel.load(Relaxed) {
        return Err(EarProblem::Stopped);
    }
    let sound = match ask.speed {
        Some(percent) => Some(Arc::new(heard(planes, ask, percent, cancel)?)),
        None => None,
    };
    Ok(EarMade { notes, sound })
}

/// The part at `percent` of its speed, its pitch kept, with `ask.gain` and its ends faded.
fn heard(
    planes: [Vec<f32>; 2],
    ask: &EarAsk,
    percent: u8,
    cancel: &AtomicBool,
) -> Result<MaterialSound, EarProblem> {
    let mut planes: Vec<Vec<f32>> = planes.into();
    if percent < 100 && !planes[0].is_empty() {
        let stop = || cancel.load(Relaxed);
        let speed = f64::from(percent.max(1)) / 100.0;
        planes = crate::materials::stretched(&planes, ask.rate, speed, &stop).map_err(|_| {
            if cancel.load(Relaxed) {
                EarProblem::Stopped
            } else {
                EarProblem::Unreadable
            }
        })?;
    }
    let fade = ((SEAM_FADE_S * f64::from(ask.rate)) as usize).max(1);
    for plane in &mut planes {
        let n = plane.len();
        let fade = fade.min(n / 2);
        for (k, s) in plane.iter_mut().enumerate() {
            let edge = k.min(n - 1 - k);
            let shape = if edge < fade {
                (edge as f32 + 0.5) / fade as f32
            } else {
                1.0
            };
            *s *= ask.gain * shape;
        }
    }
    let mut planes = planes.into_iter();
    let left = planes.next().unwrap_or_default();
    let right = planes.next().unwrap_or_default();
    Ok(MaterialSound::new(left, right))
}

#[cfg(test)]
mod tests;
