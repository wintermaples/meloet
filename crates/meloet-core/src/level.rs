//! 「大きさをそろえる」 (round 14, R5; docs/architecture.md 27-16): the sung words of a
//! take's audio and how loud each is, and the line that evens them.
//!
//! A word is a stretch of the voice between two pauses: the audio is K-weighted (as
//! ITU-R BS.1770 hears loudness) and its power taken every 10 ms; where it stays more than
//! 30 dB under the loud parts of the take for 60 ms or longer, a word ends. So the line
//! moves where the voice rests, never in the middle of a sound. (The lyric lines of the
//! song say only where a line begins, not where its words are; the blobs of 「音程を直す」
//! end at every change of note, also inside a held word.) A word's loudness is the mean
//! power of its parts within 10 dB of its loudest, so a long soft ending does not make a
//! word quiet.
//!
//! The words are found on a thread of their own ([`listen`], asked for by
//! `Effect::ListenLevel`), once for a range of a file, and kept by [`LevelKey`]: a file
//! never changes. They are in frames of the file at its own rate.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use meloet_model::{ClipGain, LevelPoint};
use meloet_protocol::{EvenLevelAsk, LEVEL_MOST_DB_MAX, LEVEL_MOST_DB_MIN, LevelInto};

use crate::export::analysis::k_weighting;
use crate::pcm::PcmStore;

/// The audio words are found in: a range of a file, in frames at the file's own rate (the
/// range of a take).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LevelKey {
    pub uid: [u8; 16],
    pub first_frame: u64,
    pub frames: u64,
}

/// What `Effect::ListenLevel` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelFileAsk {
    pub key: LevelKey,
    /// Of the file.
    pub source_rate: u32,
    /// The rate the audio is opened at (the one the engine runs at, which the store has).
    pub sample_rate: u32,
}

/// One sung word: the frames `from..to` of the file at its own rate, and its loudness in
/// dB (LUFS as one block of BS.1770 would read it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Word {
    pub from: u64,
    pub to: u64,
    pub db: f32,
}

/// How [`listen`] ended.
#[derive(Debug, Clone, PartialEq)]
pub enum LevelDone {
    Found(Vec<Word>),
    /// The store does not have the audio, or it does not read.
    Unreadable,
    /// Given up: the song went, or meloet ends.
    GivenUp,
}

/// Points of the power every this long.
pub const HOP_S: f64 = 0.010;
/// A word ends where the voice is this far under the loud parts of the take…
const QUIET_DB: f64 = 30.0;
/// …for this many points or more.
const PAUSE_HOPS: usize = 6;
/// A word is this many points long at least.
const WORD_HOPS: usize = 8;
/// A word's loudness counts its points within this of its loudest.
const TOP_DB: f64 = 10.0;
/// Quieter than this is no voice, whatever the take.
const FLOOR_DB: f64 = -80.0;
/// BS.1770: loudness is this plus 10·log10 of the K-weighted power.
const OFFSET_DB: f64 = -0.691;
/// Filter states below this are set to 0.
const TINY: f64 = 1e-30;

/// The K-weighted power of the audio for each point of `hop` frames, as loudness in dB
/// (silence is very low, never −∞). The audio comes in a piece at a time.
pub struct HopMeter {
    k: [[f64; 5]; 2],
    /// For each channel and stage of the filter.
    states: Vec<[[f64; 2]; 2]>,
    hop: usize,
    sum: f64,
    n: usize,
    pub levels: Vec<f64>,
}

impl HopMeter {
    pub fn new(rate: f64, channels: usize, hop: usize) -> HopMeter {
        HopMeter {
            k: k_weighting(rate),
            states: vec![[[0.0; 2]; 2]; channels],
            hop: hop.max(1),
            sum: 0.0,
            n: 0,
            levels: Vec::new(),
        }
    }

    /// The next frames, one slice for each channel, all as long.
    pub fn feed(&mut self, channels: &[&[f32]]) {
        let count = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        for i in 0..count {
            for (channel, states) in channels.iter().zip(&mut self.states) {
                let mut x = f64::from(channel[i]);
                if !x.is_finite() {
                    x = 0.0;
                }
                for (k, s) in self.k.iter().zip(states.iter_mut()) {
                    let y = k[0] * x + s[0];
                    s[0] = k[1] * x - k[3] * y + s[1];
                    s[1] = k[2] * x - k[4] * y;
                    for v in s.iter_mut() {
                        if v.abs() < TINY {
                            *v = 0.0;
                        }
                    }
                    x = y;
                }
                self.sum += x * x;
            }
            self.n += 1;
            if self.n == self.hop {
                self.levels.push(loudness(self.sum / self.hop as f64));
                (self.sum, self.n) = (0.0, 0);
            }
        }
    }

    /// The levels, with the last point that is not whole.
    pub fn done(mut self) -> Vec<f64> {
        if self.n > 0 {
            self.levels.push(loudness(self.sum / self.n as f64));
        }
        self.levels
    }
}

fn loudness(power: f64) -> f64 {
    OFFSET_DB + 10.0 * power.max(1e-20).log10()
}

/// The words of the points `levels` (dB, one every hop): `(first point, end point, dB)`.
pub fn words_of(levels: &[f64]) -> Vec<(usize, usize, f64)> {
    let mut heard: Vec<f64> = levels.iter().copied().filter(|&l| l > FLOOR_DB).collect();
    if heard.is_empty() {
        return Vec::new();
    }
    heard.sort_by(f64::total_cmp);
    let loud = heard[((heard.len() - 1) as f64 * 0.95).round() as usize];
    let quiet = (loud - QUIET_DB).max(FLOOR_DB);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < levels.len() {
        if levels[i] < quiet {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i + 1;
        let mut j = end;
        // A pause shorter than `PAUSE_HOPS` does not end the word.
        while j < levels.len() {
            if levels[j] >= quiet {
                end = j + 1;
                j += 1;
            } else if j - end + 1 >= PAUSE_HOPS {
                break;
            } else {
                j += 1;
            }
        }
        runs.push((start, end));
        i = j.max(end);
    }
    (runs.into_iter())
        .filter(|(a, b)| b - a >= WORD_HOPS)
        .map(|(a, b)| {
            let part = &levels[a..b];
            let top = part.iter().copied().fold(f64::MIN, f64::max);
            let (sum, count) = (part.iter())
                .filter(|&&l| l >= top - TOP_DB)
                .fold((0.0, 0usize), |(s, c), &l| {
                    (s + 10f64.powf((l - OFFSET_DB) / 10.0), c + 1)
                });
            (a, b, loudness(sum / count.max(1) as f64))
        })
        .collect()
}

/// Finds the words of `ask` in the audio `store` has. Not for the core thread: a take of
/// three minutes takes a moment.
pub fn listen(store: &dyn PcmStore, ask: &LevelFileAsk, cancel: &AtomicBool) -> LevelDone {
    let Some(mut file) = store.open(&ask.key.uid, ask.sample_rate) else {
        return LevelDone::Unreadable;
    };
    let channels = usize::from(file.channels().clamp(1, 2));
    let rate = f64::from(ask.sample_rate);
    let r = rate / f64::from(ask.source_rate.max(1));
    let end = file.frames().min(i64::MAX as u64) as i64;
    let from = (ask.key.first_frame as f64 * r).round() as i64;
    let to = (((ask.key.first_frame + ask.key.frames) as f64 * r).round() as i64).min(end);
    let hop = ((rate * HOP_S).round() as usize).max(1);
    const CHUNK: usize = 1 << 16;
    let mut raw = Vec::new();
    let mut meter = HopMeter::new(rate, channels, hop);
    let mut bufs = vec![vec![0.0f32; CHUNK]; channels];
    let mut at = from;
    while at < to {
        if cancel.load(Ordering::Relaxed) {
            return LevelDone::GivenUp;
        }
        let frames = CHUNK.min((to - at) as usize);
        let mut into: Vec<&mut [f32]> = bufs.iter_mut().map(|b| &mut b[..frames]).collect();
        let read: io::Result<()> =
            crate::maker::read_frames(&mut *file, at, end, &mut into, &mut raw);
        if let Err(e) = read {
            eprintln!("meloet: the words of a take were not found: {e}");
            return LevelDone::Unreadable;
        }
        let pieces: Vec<&[f32]> = bufs.iter().map(|b| &b[..frames]).collect();
        meter.feed(&pieces);
        at += frames as i64;
    }
    let levels = meter.done();
    let (first, last) = (ask.key.first_frame, ask.key.first_frame + ask.key.frames);
    let back = |point: usize| {
        let frame = from as f64 + (point * hop) as f64;
        ((frame / r).round().max(0.0) as u64).clamp(first, last)
    };
    let words = (words_of(&levels).into_iter())
        .map(|(a, b, db)| Word {
            from: back(a),
            to: back(b),
            db: db as f32,
        })
        .filter(|w| w.from < w.to)
        .collect();
    LevelDone::Found(words)
}

/// One word of a clip, placed: ticks from the clip's start, and its loudness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipWord {
    pub from: f64,
    pub to: f64,
    pub db: f64,
}

/// The middle value of `values` (the lower of the two middle ones); `None` for none.
fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<f64> = values.filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[(v.len() - 1) / 2])
}

/// How far each word is raised (above 0) or lowered, in dB to the hundredth: toward the
/// target by `ask.strength` percent, by no more than `ask.most_db`. `beside`: into the lane,
/// the accompaniment's loudness around each word, which the target follows.
pub fn changes(words: &[ClipWord], ask: &EvenLevelAsk, beside: Option<&[f64]>) -> Vec<f64> {
    let strength = f64::from(ask.strength.min(100)) / 100.0;
    let most = f64::from(ask.most_db.clamp(LEVEL_MOST_DB_MIN, LEVEL_MOST_DB_MAX));
    let target = ask.target_db.map(f64::from).filter(|t| t.is_finite());
    let wanted: Vec<f64> = match (ask.into, beside) {
        (LevelInto::TrackVolume, Some(beside)) if beside.len() == words.len() => {
            let over = target.or_else(|| median(words.iter().zip(beside).map(|(w, a)| w.db - a)));
            beside.iter().map(|a| a + over.unwrap_or(0.0)).collect()
        }
        _ => {
            let middle = target.or_else(|| median(words.iter().map(|w| w.db)));
            vec![middle.unwrap_or(0.0); words.len()]
        }
    };
    (words.iter().zip(wanted))
        .map(|(w, to)| {
            let change = ((to - w.db) * strength).clamp(-most, most);
            if change.is_finite() {
                (change * 100.0).round() / 100.0
            } else {
                0.0
            }
        })
        .collect()
}

/// The accompaniment's loudness around each word (`(from, to)` in seconds of the song):
/// the mean power of the parts of `parts` (`(from, to, power)`, seconds) whose middle lies
/// within `reach` seconds of the word, in dB. Where it is much quieter than at most places
/// (where nothing plays with the voice) it counts as 20 dB under their middle, so the voice
/// is not taken away there.
pub fn beside_words(words: &[(f64, f64)], parts: &[(f64, f64, f64)], reach: f64) -> Vec<f64> {
    let db = |p: f64| 10.0 * p.max(1e-20).log10();
    let floor = median(parts.iter().map(|p| db(p.2))).map_or(f64::MIN, |m| m - 20.0);
    (words.iter())
        .map(|&(from, to)| {
            let (sum, n) = (parts.iter())
                .filter(|p| {
                    let middle = (p.0 + p.1) / 2.0;
                    middle >= from - reach && middle < to + reach
                })
                .fold((0.0, 0usize), |(s, n), p| (s + p.2, n + 1));
            match n {
                0 => floor,
                n => db(sum / n as f64).max(floor),
            }
        })
        .collect()
}

/// The volume line of a clip `length` ticks long that raises and lowers `words` by
/// `changes`: flat over each word, straight from one to the next in the pause between. Two
/// words in a row with the same change make one stretch.
pub fn level_points(words: &[ClipWord], changes: &[f64], length: u64) -> Vec<LevelPoint> {
    let mut out: Vec<LevelPoint> = Vec::with_capacity(words.len() * 2);
    let mut last_change: Option<f64> = None;
    for (w, &change) in words.iter().zip(changes) {
        let gain = ClipGain::from_db(change).unwrap_or(ClipGain::UNITY);
        let from = (w.from.round().max(0.0) as u64).min(length);
        let to = (w.to.round().max(0.0) as u64).min(length);
        let from = match out.last() {
            Some(last) if from <= last.tick => last.tick + 1,
            _ => from,
        };
        if from > to || from > length {
            continue;
        }
        if last_change == Some(change) {
            // The stretch goes on: its end moves to this word's.
            out.pop();
        } else {
            out.push(LevelPoint { tick: from, gain });
        }
        if to > from {
            out.push(LevelPoint { tick: to, gain });
        }
        last_change = Some(change);
    }
    out
}

#[cfg(test)]
mod tests;
