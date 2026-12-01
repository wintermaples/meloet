//! 「歌い直しリスト」 (round 14 R9; docs/architecture.md 27-21): what a sung take does wrong,
//! lyric line by lyric line, against the guide melody of a keys track.
//!
//! Pure: the caller places what was sung in the song's ticks ([`Sung`]: the pitch points,
//! the sung words and the clipped places of a take, only where the take sounds), and
//! [`line_marks`] measures each lyric line ([`line_spans`]) against the guide's notes
//! ([`guide_notes`]):
//!
//! - **Pitch**: for each guide note that starts in the line, the middle (median) of the
//!   voiced points over the note, without its first [`SCOOP_MS`] (at most a third of the
//!   note: the voice slides into a note), each point taken to the octave nearest the guide's
//!   key (a melody written an octave away from the voice is the same melody). At least
//!   [`MEASURED_POINTS`] points are needed. [`OFF_CENTS`] or more away is off.
//! - **Late entries**: a guide note after a rest of the guide of [`ENTRY_REST_MS`] or more
//!   (and the first note of the guide) is an entry. A sung word that starts from
//!   [`EARLY_REACH_MS`] before it to less than [`LATE_MS`] after it, or one held over it, is
//!   in time; else the first word that starts from [`LATE_MS`] after it, before the note ends
//!   and within [`LATE_REACH_MS`], is late by that much. No word: nothing is said.
//! - **Clipped places**: the clipped places in the line, those less than [`CLIP_SPOT_MS`]
//!   after the one before counted with it.
//!
//! Without a guide only the clipped places are found. N1 (the take table) calls
//! [`line_marks`] once for each take.

use crate::instrument::InstrumentGroup;
use crate::lyrics::{LAST_LINE_BARS, Lyric, LyricId};
use crate::song::{ClipTakes, Doc, Track};
use crate::tempo_map::TempoMap;
use crate::{TrackId, TrackKind};

/// A guide note sung this many cents or more away from its key is off.
pub const OFF_CENTS: i32 = 35;
/// The head of a note that is not measured, at most a third of the note.
pub const SCOOP_MS: f64 = 80.0;
/// Voiced points (one every 10 ms) a note needs to be measured.
pub const MEASURED_POINTS: usize = 5;
/// A guide note after a rest of the guide this long or longer is an entry.
pub const ENTRY_REST_MS: f64 = 100.0;
/// A word that starts this much or more after its entry is late.
pub const LATE_MS: f64 = 60.0;
/// A word that starts up to this much before an entry is in time (early).
pub const EARLY_REACH_MS: f64 = 250.0;
/// A word that starts more than this after an entry is not its.
pub const LATE_REACH_MS: f64 = 400.0;
/// Clipped places closer than this to the one before count as one.
pub const CLIP_SPOT_MS: f64 = 100.0;

/// A lyric line and the ticks it lasts: to the next line, the last one [`LAST_LINE_BARS`]
/// bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSpan {
    pub line: LyricId,
    pub start: u64,
    pub end: u64,
}

/// The lines of `lyrics` (in the order of tick) with where each stops.
pub fn line_spans(lyrics: &[Lyric], map: &TempoMap) -> Vec<LineSpan> {
    (lyrics.iter().enumerate())
        .map(|(i, l)| {
            let end = match lyrics.get(i + 1) {
                Some(next) => next.tick,
                None => {
                    let at = map.meter_at(l.tick);
                    map.tick_of_bar(at.bar + LAST_LINE_BARS) + (l.tick - at.bar_tick)
                }
            };
            LineSpan {
                line: l.id,
                start: l.tick,
                end: end.max(l.tick + 1),
            }
        })
        .collect()
}

/// A note of the guide, in ticks of the song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideNote {
    pub start: u64,
    pub end: u64,
    pub key: u8,
}

/// The notes a keys track plays: of each clip the shown take's notes that start inside the
/// clip, cut at the clip's end; in the order of start, then key. Muted or not (a guide is
/// often muted while singing). None for a vocal track.
pub fn guide_notes(track: &Track) -> Vec<GuideNote> {
    let mut out = Vec::new();
    for clip in &track.clips {
        let ClipTakes::Keys(takes) = &clip.takes else {
            continue;
        };
        let Some(shown) = takes.get(clip.active) else {
            continue;
        };
        let zero = clip.zero(shown);
        for note in shown.take.notes.iter() {
            let start = zero + note.start as i64;
            if start < clip.start as i64 || start >= clip.end as i64 {
                continue;
            }
            let end = (zero + note.end() as i64).min(clip.end as i64);
            if end > start {
                out.push(GuideNote {
                    start: start as u64,
                    end: end as u64,
                    key: note.key,
                });
            }
        }
    }
    out.sort_by_key(|n| (n.start, n.key));
    out
}

/// The guide 「自動」 picks: of the keys tracks that are neither drums nor bass, those whose
/// notes sound one at a time at least twice as long as several at a time (a melody), the one
/// whose notes are highest on average (a melody lies above what goes with it); of two as
/// high, the upper track. `None` when no track is a melody.
pub fn auto_guide(doc: &Doc) -> Option<TrackId> {
    pick_melody(doc.tracks.iter().map(|t| (t.id, melody_height(t))))
}

/// How high the notes of a melody track are on average (a MIDI note number); `None` for a track
/// that is no melody, or a vocal, drum or bass track. What [`auto_guide`] weighs, one track at
/// a time, so that a caller can keep it for the tracks that did not change.
pub fn melody_height(track: &Track) -> Option<f64> {
    let skip = matches!(
        track.instrument.group(),
        InstrumentGroup::Drums | InstrumentGroup::Bass
    );
    if !matches!(track.kind, TrackKind::Keys) || skip {
        return None;
    }
    let notes = guide_notes(track);
    let (single, many) = alone_and_together(&notes);
    if single == 0 || single < 2 * many {
        return None;
    }
    let (sum, length) = (notes.iter()).fold((0.0, 0.0), |(s, l), n| {
        let len = (n.end - n.start) as f64;
        (s + f64::from(n.key) * len, l + len)
    });
    Some(sum / length)
}

/// Of the tracks in their order with their [`melody_height`], the one [`auto_guide`] picks.
pub fn pick_melody(heights: impl IntoIterator<Item = (TrackId, Option<f64>)>) -> Option<TrackId> {
    let mut best: Option<(TrackId, f64)> = None;
    for (id, height) in heights {
        if let Some(h) = height
            && best.is_none_or(|(_, b)| h > b)
        {
            best = Some((id, h));
        }
    }
    best.map(|(id, _)| id)
}

/// Ticks during which exactly one of `notes` sounds, and during which several do.
fn alone_and_together(notes: &[GuideNote]) -> (u64, u64) {
    let mut edges: Vec<(u64, i32)> = Vec::with_capacity(2 * notes.len());
    for n in notes {
        edges.push((n.start, 1));
        edges.push((n.end, -1));
    }
    // Ends before starts at one tick: two notes that touch are one after the other.
    edges.sort_unstable();
    let (mut single, mut many, mut sounding, mut at) = (0u64, 0u64, 0i32, 0u64);
    for (tick, step) in edges {
        let d = tick - at;
        match sounding {
            1 => single += d,
            2.. => many += d,
            _ => {}
        }
        sounding += step;
        at = tick;
    }
    (single, many)
}

/// A pitch point of what was sung: a MIDI note number with its fraction, NaN where no pitch
/// was found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SungPoint {
    pub tick: f64,
    pub note: f32,
}

/// What a take (or what a track) sings, placed in the song's ticks, only where it sounds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sung {
    /// In the order of tick.
    pub points: Vec<SungPoint>,
    /// Where each word starts and ends, in order.
    pub words: Vec<(f64, f64)>,
    /// Where the sound was clipped, in order.
    pub clipped: Vec<f64>,
    /// Where the take sounds, in order, not overlapping.
    pub spans: Vec<(u64, u64)>,
}

impl Sung {
    /// `other` added to this; everything stays in order.
    pub fn join(&mut self, other: Sung) {
        self.points.extend(other.points);
        self.words.extend(other.words);
        self.clipped.extend(other.clipped);
        self.spans.extend(other.spans);
        self.points.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        self.words.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.clipped.sort_by(f64::total_cmp);
        self.spans.sort_unstable();
    }

    fn sounds_at(&self, tick: u64) -> bool {
        let i = self.spans.partition_point(|s| s.1 <= tick);
        self.spans.get(i).is_some_and(|s| s.0 <= tick)
    }

    /// Ticks of `from..to` the take sounds in.
    fn covering(&self, from: u64, to: u64) -> u64 {
        (self.spans.iter())
            .map(|&(a, b)| b.min(to).saturating_sub(a.max(from)))
            .sum()
    }
}

/// A guide note sung off its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitchOff {
    /// Where the guide note starts.
    pub tick: u64,
    pub key: u8,
    /// How far the voice was, below 0 when lower.
    pub cents: i32,
}

/// An entry sung late.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LateEntry {
    /// Where the guide note starts.
    pub tick: u64,
    pub key: u8,
    pub ms: u32,
}

/// What [`line_marks`] found in one line.
#[derive(Debug, Clone, PartialEq)]
pub struct LineMarks {
    pub line: LyricId,
    pub start: u64,
    pub end: u64,
    /// The part of the line the take sounds in, 0.0 to 1.0.
    pub covered: f32,
    /// The guide notes of the line whose pitch was measured.
    pub measured: u32,
    /// How far they were off on average, in cents (0 when none was measured).
    pub mean_cents: f32,
    /// The guide notes [`OFF_CENTS`] or more off, the furthest first.
    pub off: Vec<PitchOff>,
    /// The entries [`LATE_MS`] or more late, the latest first.
    pub late: Vec<LateEntry>,
    /// The clipped places, in order.
    pub clipped: Vec<u64>,
}

impl LineMarks {
    /// The line goes on the list: something was found.
    pub fn to_sing_again(&self) -> bool {
        !self.off.is_empty() || !self.late.is_empty() || !self.clipped.is_empty()
    }
}

/// Measures `sung` in each of `lines` against `guide` (in the order of start; empty: no
/// guide). The rules are at the top of this module.
pub fn line_marks(
    lines: &[LineSpan],
    guide: &[GuideNote],
    sung: &Sung,
    map: &TempoMap,
) -> Vec<LineMarks> {
    let seconds = |tick: f64| map.seconds_at(tick);
    let tick_after = |tick: f64, ms: f64| map.tick_at(seconds(tick) + ms / 1000.0);
    let entries = entries_of(guide, map);
    (lines.iter())
        .map(|line| {
            let covered =
                sung.covering(line.start, line.end) as f32 / (line.end - line.start).max(1) as f32;
            let mut marks = LineMarks {
                line: line.line,
                start: line.start,
                end: line.end,
                covered,
                measured: 0,
                mean_cents: 0.0,
                off: Vec::new(),
                late: Vec::new(),
                clipped: clipped_spots(&sung.clipped, line, map),
            };
            if covered == 0.0 {
                return marks;
            }
            let first = guide.partition_point(|n| n.start < line.start);
            let in_line = guide[first..].iter().take_while(|n| n.start < line.end);
            let mut sum = 0.0;
            for (i, note) in in_line.enumerate() {
                if let Some(cents) = sung_cents(note, &sung.points, map) {
                    marks.measured += 1;
                    sum += f64::from(cents.unsigned_abs());
                    if cents.abs() >= OFF_CENTS {
                        marks.off.push(PitchOff {
                            tick: note.start,
                            key: note.key,
                            cents,
                        });
                    }
                }
                if entries[first + i] && sung.sounds_at(note.start) {
                    let entry = note.start as f64;
                    let reach = tick_after(entry, LATE_REACH_MS).min(note.end as f64);
                    if let Some(ms) = late_by(entry, reach, &sung.words, &tick_after, &seconds) {
                        marks.late.push(LateEntry {
                            tick: note.start,
                            key: note.key,
                            ms,
                        });
                    }
                }
            }
            if marks.measured > 0 {
                marks.mean_cents = (sum / f64::from(marks.measured)) as f32;
            }
            marks.off.sort_by_key(|o| std::cmp::Reverse(o.cents.abs()));
            marks.late.sort_by_key(|l| std::cmp::Reverse(l.ms));
            marks
        })
        .collect()
}

/// Whether each note of `guide` is an entry: the first, and each after a rest.
fn entries_of(guide: &[GuideNote], map: &TempoMap) -> Vec<bool> {
    let mut until: Option<u64> = None;
    (guide.iter())
        .map(|n| {
            let entry = until.is_none_or(|end| {
                let rest = map.seconds_at(n.start as f64) - map.seconds_at(end as f64);
                n.start > end && rest * 1000.0 >= ENTRY_REST_MS
            });
            until = Some(until.map_or(n.end, |u| u.max(n.end)));
            entry
        })
        .collect()
}

/// How far the voice was from `note`, in cents; `None` when too little of it has a pitch.
fn sung_cents(note: &GuideNote, points: &[SungPoint], map: &TempoMap) -> Option<i32> {
    let (s, e) = (
        map.seconds_at(note.start as f64),
        map.seconds_at(note.end as f64),
    );
    let skip = (SCOOP_MS / 1000.0).min((e - s) / 3.0);
    let from = map.tick_at(s + skip);
    let to = note.end as f64;
    let first = points.partition_point(|p| p.tick < from);
    let key = f64::from(note.key);
    let mut offs: Vec<f64> = (points[first..].iter())
        .take_while(|p| p.tick < to)
        .filter(|p| !p.note.is_nan())
        .map(|p| {
            let d = f64::from(p.note) - key;
            d - 12.0 * (d / 12.0).round()
        })
        .collect();
    if offs.len() < MEASURED_POINTS {
        return None;
    }
    offs.sort_by(f64::total_cmp);
    let n = offs.len();
    let middle = if n % 2 == 1 {
        offs[n / 2]
    } else {
        (offs[n / 2 - 1] + offs[n / 2]) / 2.0
    };
    Some((middle * 100.0).round() as i32)
}

/// How late the voice came in at `entry`, when [`LATE_MS`] or more; words that start at
/// `reach` or later are not looked at.
fn late_by(
    entry: f64,
    reach: f64,
    words: &[(f64, f64)],
    tick_after: &impl Fn(f64, f64) -> f64,
    seconds: &impl Fn(f64) -> f64,
) -> Option<u32> {
    let early = tick_after(entry, -EARLY_REACH_MS);
    let in_time = tick_after(entry, LATE_MS);
    let held = words.iter().any(|&(a, b)| a < early && b > entry);
    let first = words.partition_point(|w| w.0 < early);
    let next = words.get(first)?;
    if held || next.0 < in_time || next.0 >= reach {
        return None;
    }
    let ms = (seconds(next.0) - seconds(entry)) * 1000.0;
    Some(ms.round() as u32)
}

/// The clipped places of `line`, one for each run of places less than [`CLIP_SPOT_MS`]
/// apart.
fn clipped_spots(clipped: &[f64], line: &LineSpan, map: &TempoMap) -> Vec<u64> {
    let first = clipped.partition_point(|&t| t < line.start as f64);
    let mut out: Vec<u64> = Vec::new();
    let mut last: Option<f64> = None;
    for &t in clipped[first..]
        .iter()
        .take_while(|&&t| t < line.end as f64)
    {
        let apart =
            last.is_none_or(|l| (map.seconds_at(t) - map.seconds_at(l)) * 1000.0 >= CLIP_SPOT_MS);
        if apart {
            out.push(t.max(0.0) as u64);
        }
        last = Some(t);
    }
    out
}

#[cfg(test)]
mod tests;
