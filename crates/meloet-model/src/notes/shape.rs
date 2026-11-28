//! The tools of 「ノートを加工する」 (round 13, W5) on the picked notes: 「ストラム」, 「ゆれ」,
//! 「移調」, 「上下を反対に」 and 「後ろから」. Each is one step that keeps the picked notes
//! selected; no change at all is [`EditError::Unchanged`].
//!
//! A start moved by these stays inside the clip (a note already outside only cannot go
//! further out), and keys stay in 0..=127.

use super::bulk::change_picked_in;
use super::*;

/// The ms of [`strum`].
pub const STRUM_MS: std::ops::RangeInclusive<u16> = 5..=200;
/// The ± ms of [`jitter_starts`].
pub const JITTER_MS: std::ops::RangeInclusive<u8> = 1..=50;
/// Notes whose starts are less than this after the first start of a chord are one chord for
/// [`strum`] (a 64th note): played chords are never quite together.
pub const STRUM_TOGETHER: u64 = crate::time::TICKS_PER_QUARTER / 16;

/// Which note of a chord [`strum`] keeps first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrumFrom {
    /// 「上から」: the highest first.
    Top,
    /// 「下から」: the lowest first.
    Bottom,
}

/// The tick (of the [`lifted`] clip at lift `l`) `ms` after `tick`, through the tempo map.
fn later_by_ms(map: &TempoMap, l: u64, tick: u64, ms: f64) -> i64 {
    let song = tick.saturating_sub(l) as f64;
    let seconds = map.seconds_at(song) + ms / 1000.0;
    if seconds <= 0.0 {
        return l as i64;
    }
    map.tick_at(seconds).round() as i64 + l as i64
}

/// `start` put inside the clip, unless the note was outside already: then it does not go
/// further out.
fn inside(clip: &Clip, old: u64, start: i64) -> u64 {
    let low = old.min(clip.start) as i64;
    let high = old.max(clip.end.saturating_sub(1)) as i64;
    start.clamp(low, high) as u64
}

/// 「ストラム」: in each chord of the picked notes (starts less than [`STRUM_TOGETHER`]
/// after its first start), the notes start one after another `ms` apart from the chord's
/// first start, the highest or the lowest first. Each note's end stays where it was; a note
/// whose start would reach its end keeps its length instead.
pub fn strum(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
    ms: u16,
    from: StrumFrom,
) -> Result<NotesEdited, EditError> {
    let ms = f64::from(ms.clamp(*STRUM_MS.start(), *STRUM_MS.end()));
    let map = TempoMap::new(&doc.timeline);
    change_picked_in(
        doc,
        clip,
        indexes,
        |count| StepKind::Strum { clip, count },
        |c, l, picked| {
            let mut order: Vec<usize> = (0..picked.len()).collect();
            order.sort_by_key(|&i| (picked[i].1.start, picked[i].1.key));
            let mut rest = &order[..];
            while let Some(&head) = rest.first() {
                let first = picked[head].1.start;
                let n = rest
                    .iter()
                    .take_while(|&&i| picked[i].1.start < first + STRUM_TOGETHER)
                    .count();
                let mut chord = rest[..n].to_vec();
                rest = &rest[n..];
                match from {
                    StrumFrom::Top => chord.sort_by_key(|&i| std::cmp::Reverse(picked[i].1.key)),
                    StrumFrom::Bottom => chord.sort_by_key(|&i| picked[i].1.key),
                }
                for (k, &i) in chord.iter().enumerate() {
                    let note = &mut picked[i].1;
                    let at = if k == 0 {
                        first as i64
                    } else {
                        later_by_ms(&map, l, first, ms * k as f64)
                    };
                    let start = inside(c, note.start, at);
                    let end = note.end();
                    if start < end {
                        note.length = end - start;
                    }
                    note.start = start;
                }
            }
        },
    )
}

/// 「ゆれ」: each picked start moves by a whole number of ms from −`ms` to +`ms`, through the
/// tempo map at the note's start. The number comes from (`seed`, the note's index in the
/// take), as [`random_velocity`]'s. Lengths stay.
pub fn jitter_starts(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
    ms: u8,
    seed: u32,
) -> Result<NotesEdited, EditError> {
    let ms = ms.clamp(*JITTER_MS.start(), *JITTER_MS.end());
    let map = TempoMap::new(&doc.timeline);
    change_picked_in(
        doc,
        clip,
        indexes,
        |count| StepKind::JitterStarts { clip, count },
        |c, l, picked| {
            for (i, n) in picked {
                let delta = random_delta(seed, *i, ms);
                if delta != 0 && n.start >= l {
                    n.start = inside(c, n.start, later_by_ms(&map, l, n.start, delta as f64));
                }
            }
        },
    )
}

/// 「移調」: the picked keys move by `semitones` together, stopping where the first of them
/// would leave 0..=127 (as moving notes up and down does).
pub fn transpose(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
    semitones: i8,
) -> Result<NotesEdited, EditError> {
    change_picked_in(
        doc,
        clip,
        indexes,
        |count| StepKind::Transpose { clip, count },
        |_, _, picked| {
            let low = picked.iter().map(|(_, n)| n.key).min().unwrap_or(0);
            let high = picked.iter().map(|(_, n)| n.key).max().unwrap_or(127);
            let by = i32::from(semitones).clamp(-i32::from(low), 127 - i32::from(high));
            for (_, n) in picked {
                n.key = (i32::from(n.key) + by) as u8;
            }
        },
    )
}

/// 「上下を反対に」: each picked key mirrored around the middle of the lowest and the highest
/// picked keys.
pub fn mirror_keys(doc: &Doc, clip: ClipId, indexes: &[usize]) -> Result<NotesEdited, EditError> {
    change_picked_in(
        doc,
        clip,
        indexes,
        |count| StepKind::MirrorKeys { clip, count },
        |_, _, picked| {
            let low = picked.iter().map(|(_, n)| n.key).min().unwrap_or(0);
            let high = picked.iter().map(|(_, n)| n.key).max().unwrap_or(0);
            for (_, n) in picked {
                n.key = low + high - n.key;
            }
        },
    )
}

/// 「後ろから」: each picked start mirrored around the middle of the earliest and the latest
/// picked starts, so the order of the starts is reversed and chords stay together. Lengths
/// stay.
pub fn reverse_starts(
    doc: &Doc,
    clip: ClipId,
    indexes: &[usize],
) -> Result<NotesEdited, EditError> {
    change_picked_in(
        doc,
        clip,
        indexes,
        |count| StepKind::ReverseStarts { clip, count },
        |_, _, picked| {
            let first = picked.iter().map(|(_, n)| n.start).min().unwrap_or(0);
            let last = picked.iter().map(|(_, n)| n.start).max().unwrap_or(0);
            for (_, n) in picked {
                n.start = first + last - n.start;
            }
        },
    )
}

#[cfg(test)]
mod tests;
