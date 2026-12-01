//! The take table (round 14 N1; docs/architecture.md 27-33): the rows of 「歌詞の行 × テイク」
//! of a vocal clip, and which take a row is filled with.
//!
//! Pure: the caller places the sung words of every take of the clip in the song's ticks
//! (`Sung::words`, each list in order).
//!
//! - **Rows**: the lyric lines that reach into the clip ([`table_rows`]). Together they cover
//!   the clip: the first from its start, the last to its end. When no line reaches into the
//!   clip, the rows are phrases: what the takes sing, split where all of them are silent for
//!   [`PHRASE_GAP_MS`] or longer.
//! - **Cuts**: a row ends where the next line starts, moved to the nearest place where the
//!   fewest takes sing (a breath, a silence), looked for from [`CUT_BACK_MS`] before the
//!   line's start to [`CUT_AHEAD_MS`] after it, and never further than half of the line on
//!   that side, so the cuts stay in order. A word counts [`CUT_MARGIN_MS`] longer at both
//!   ends, so a cut keeps that far from every word it can. Of two places as near, the
//!   earlier. The cuts are the same for every take and do not depend on what is chosen: a
//!   cell means the same ticks whatever the other rows play.
//! - **Sung**: a take sings a row when its words in the row last at least half as long as
//!   those of the take that sings longest there ([`sung_there`]); a take that only makes a
//!   noise there is not offered.
//! - **The take to fill a row with** ([`best_take`]): of the takes that sing the row, the one
//!   with the fewest marks; then one whose pitch was measured before one whose was not; then
//!   the one nearer its notes on average (whole cents); then the one the row plays already;
//!   then the newest.

use super::CompPiece;
use crate::lyrics::LyricId;
use crate::retake::LineSpan;
use crate::tempo_map::TempoMap;

/// How far before a line's start its cut may go.
pub const CUT_BACK_MS: f64 = 500.0;
/// How far after a line's start its cut may go.
pub const CUT_AHEAD_MS: f64 = 150.0;
/// A cut keeps this far from a sung word.
pub const CUT_MARGIN_MS: f64 = 30.0;
/// Without lyric lines, a silence of every take this long or longer parts two phrases.
pub const PHRASE_GAP_MS: f64 = 600.0;

/// A row of the table, in ticks of the song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableRow {
    /// The lyric line; `None` for a phrase.
    pub line: Option<LyricId>,
    /// Where the line starts (inside the clip); a phrase: where its first word starts.
    pub start: u64,
    /// The ticks every take is cut at for this row: `from..to`.
    pub from: u64,
    pub to: u64,
}

/// The rows of the table of a clip over `start..end`, for takes that sing `words` (one list
/// for each take). `lines` are the song's lines in order ([`crate::retake::line_spans`]).
/// The rules are at the top of this module. No rows for a clip with no length.
pub fn table_rows(
    lines: &[LineSpan],
    (start, end): (u64, u64),
    words: &[&[(f64, f64)]],
    map: &TempoMap,
) -> Vec<TableRow> {
    if end <= start {
        return Vec::new();
    }
    let inside: Vec<&LineSpan> = (lines.iter())
        .filter(|l| l.start < end && l.end > start)
        .collect();
    if inside.is_empty() {
        return phrase_rows((start, end), words, map);
    }
    // The cut before each line but the first.
    let cuts: Vec<u64> = (1..inside.len())
        .map(|i| {
            let at = inside[i].start;
            let before = inside[i - 1].start.max(start);
            let after = inside[i].end.min(end);
            let ms = |ms: f64| map.tick_at(map.seconds_at(at as f64) + ms / 1000.0) - at as f64;
            let back = (-ms(-CUT_BACK_MS)).min(((at - before) / 2) as f64);
            let ahead = ms(CUT_AHEAD_MS).min(((after - at) / 2) as f64);
            let low = at - back.max(0.0).floor() as u64;
            let high = at + ahead.max(0.0).floor() as u64;
            cut_near(at, (low, high), ms(CUT_MARGIN_MS), words)
        })
        .collect();
    (inside.iter().enumerate())
        .map(|(i, l)| TableRow {
            line: Some(l.line),
            start: l.start.max(start),
            from: i.checked_sub(1).map_or(start, |b| cuts[b]),
            to: cuts.get(i).copied().unwrap_or(end),
        })
        .collect()
}

/// The place in `low..=high` nearest to `at` where the fewest takes sing, each word taken
/// `margin` ticks longer at both ends.
fn cut_near(at: u64, (low, high): (u64, u64), margin: f64, words: &[&[(f64, f64)]]) -> u64 {
    let (lo, hi) = (low as f64, high as f64);
    // The padded words that reach into the window.
    let near: Vec<(f64, f64)> = (words.iter())
        .flat_map(|take| {
            let first = take.partition_point(|w| w.1 + margin <= lo);
            (take[first..].iter())
                .take_while(|w| w.0 - margin < hi)
                .map(|w| (w.0 - margin, w.1 + margin))
        })
        .collect();
    let mut edges: Vec<f64> = vec![lo, hi];
    edges.extend(
        (near.iter())
            .flat_map(|w| [w.0, w.1])
            .filter(|e| (lo..=hi).contains(e)),
    );
    edges.sort_by(f64::total_cmp);
    // (takes singing, distance, place): the least wins, so of two as near the earlier.
    let mut best: Option<(usize, u64, u64)> = None;
    for pair in edges.windows(2) {
        let (a, b) = (pair[0].ceil(), pair[1].floor());
        if a > b {
            continue;
        }
        let middle = (pair[0] + pair[1]) / 2.0;
        let singing = near.iter().filter(|w| w.0 < middle && middle < w.1).count();
        let place = (at as f64).clamp(a, b) as u64;
        let found = (singing, place.abs_diff(at), place);
        if best.is_none_or(|b| found < b) {
            best = Some(found);
        }
    }
    best.map_or(at, |(_, _, place)| place)
}

/// The rows of a clip no lyric line reaches into: its phrases.
fn phrase_rows((start, end): (u64, u64), words: &[&[(f64, f64)]], map: &TempoMap) -> Vec<TableRow> {
    let (lo, hi) = (start as f64, end as f64);
    let mut all: Vec<(f64, f64)> = (words.iter())
        .flat_map(|take| take.iter())
        .map(|w| (w.0.max(lo), w.1.min(hi)))
        .filter(|w| w.0 < w.1)
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    // What any take sings, as runs; a run starts a phrase when the silence before it is long.
    let mut rows: Vec<TableRow> = Vec::new();
    let mut until: Option<f64> = None;
    for (a, b) in all {
        let parted = until.is_some_and(|u| {
            a > u && (map.seconds_at(a) - map.seconds_at(u)) * 1000.0 >= PHRASE_GAP_MS
        });
        match (until, parted) {
            (None, _) => rows.push(TableRow {
                line: None,
                start: a.floor() as u64,
                from: start,
                to: end,
            }),
            (Some(u), true) => {
                let cut = (((u + a) / 2.0).round() as u64).clamp(start + 1, end - 1);
                let last = rows.last_mut().expect("a run came before");
                if cut > last.from {
                    last.to = cut;
                    rows.push(TableRow {
                        line: None,
                        start: (a.floor() as u64).max(cut),
                        from: cut,
                        to: end,
                    });
                }
            }
            _ => {}
        }
        until = Some(until.map_or(b, |u| u.max(b)));
    }
    if rows.is_empty() {
        rows.push(TableRow {
            line: None,
            start,
            from: start,
            to: end,
        });
    }
    rows
}

/// Whether each take sings in `from..to`: its words there last at least half as long as
/// those of the take that sings longest there.
pub fn sung_there(words: &[&[(f64, f64)]], from: u64, to: u64) -> Vec<bool> {
    let (lo, hi) = (from as f64, to as f64);
    let lengths: Vec<f64> = (words.iter())
        .map(|take| {
            let first = take.partition_point(|w| w.1 <= lo);
            (take[first..].iter())
                .take_while(|w| w.0 < hi)
                .map(|w| (w.1.min(hi) - w.0.max(lo)).max(0.0))
                .sum()
        })
        .collect();
    let most = lengths.iter().copied().fold(0.0, f64::max);
    (lengths.iter())
        .map(|&l| l > 0.0 && 2.0 * l >= most)
        .collect()
}

/// The take that sounds all along `from..to` (ticks from the clip's start) in a clip that
/// plays `comp`, or its take `active` whole when that is empty; `None` when more than one
/// take sounds there, and for a range with no length.
pub fn take_over(comp: &[CompPiece], active: usize, from: u64, to: u64) -> Option<usize> {
    if to <= from {
        return None;
    }
    if comp.is_empty() {
        return Some(active);
    }
    // The piece `from` is in, when the next one starts at `to` or later.
    let at = comp.partition_point(|p| p.from <= from).checked_sub(1)?;
    (comp.get(at + 1).is_none_or(|next| next.from >= to)).then_some(comp[at].take)
}

/// What a clip `length` ticks long that plays `pieces` plays with take `take` from `from` to
/// `to` (ticks from the clip's start, put inside the clip): what was there before and after
/// stays, a piece left with no length goes, and neighbours of one take become one piece. A
/// range with no length changes nothing. The screen's `chooseTake` is the same rule.
pub fn comp_with(
    pieces: &[CompPiece],
    length: u64,
    from: u64,
    to: u64,
    take: usize,
) -> Vec<CompPiece> {
    let (a, b) = (from.min(to), from.max(to).min(length));
    if b <= a || pieces.is_empty() {
        return pieces.to_vec();
    }
    let mut cut: Vec<CompPiece> = Vec::with_capacity(pieces.len() + 2);
    for (i, p) in pieces.iter().enumerate() {
        let end = pieces.get(i + 1).map_or(length, |next| next.from);
        // What is left of the piece before the range and after it.
        if p.from < a {
            cut.push(*p);
        }
        if end > b {
            cut.push(CompPiece {
                from: p.from.max(b),
                take: p.take,
            });
        }
    }
    cut.push(CompPiece { from: a, take });
    cut.sort_by_key(|p| p.from);
    let mut out: Vec<CompPiece> = Vec::with_capacity(cut.len());
    for p in cut {
        if out.last().is_none_or(|last| last.take != p.take) {
            out.push(p);
        }
    }
    out
}

/// What a take does in a row, for [`best_take`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellScore {
    /// The take sings the row ([`sung_there`]).
    pub sung: bool,
    /// How many marks it has there: notes off, late entries, clipped places.
    pub marks: usize,
    /// As `LineMarks::measured` and `LineMarks::mean_cents`.
    pub measured: u32,
    pub mean_cents: f32,
}

/// The take to fill a row with, of `cells` (one for each take, the oldest first); the row
/// plays `chosen` now. `None` when no take sings the row.
pub fn best_take(cells: &[CellScore], chosen: Option<usize>) -> Option<usize> {
    (cells.iter().enumerate())
        .filter(|(_, c)| c.sung)
        .min_by_key(|&(i, c)| {
            let cents = match c.measured {
                0 => 0,
                _ => c.mean_cents.round().max(0.0) as u32,
            };
            (
                c.marks,
                c.measured == 0,
                cents,
                chosen != Some(i),
                std::cmp::Reverse(i),
            )
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests;
