//! Timing of a sung line (round 14, R4; docs/architecture.md 27-15): the blobs of a vocal
//! take moved left and right, their heads put on the beat or on the heads of another voice.
//!
//! There is one model of "this audio sounds at another moment": the warp markers of the
//! take ([`super::warp`]). Every edit here only makes markers, at the edges of blobs, and
//! the clip gets a take with a new id through [`set_warp`].
//!
//! The rules, for blobs `from..to` in frames of the file (in order, none over another):
//!
//! - What is moved is a frame of the file: the head of a blob (`from`), its end (`to`), or
//!   both by the same distance, with every marker between them (the blob keeps its length).
//! - What holds is the head of the blob before the first moved frame and the head of the
//!   blob after the last one (and every marker that is there already): they stay where they
//!   sound now, and the audio between them and the moved frame is stretched evenly. The ends
//!   of the take do not hold: before the first marker and after the last the audio runs at
//!   its own speed, so it moves along.
//! - No stretch an edit makes is past [`WARP_SPEED_MOST`] or its inverse: the distance is
//!   cut back to what fits, the same for everything that moves together.

use super::WarpMarker;
use super::warp::{WARP_SPEED_MOST, pinned, set_warp};
use crate::edit::{Edit, EditError};
use crate::history::StepKind;
use crate::song::{ClipId, Doc, TakeId};

/// The frames `from..to` of a blob, in frames of the file.
pub type BlobSpan = (u64, u64);

/// What of a blob a drag holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobPart {
    /// Head and end by the same distance: the blob keeps its length.
    Whole,
    /// Only the head: the blob and what follows it up to the next head get longer or shorter.
    Head,
    /// Only the end.
    End,
}

/// Whether `blobs` are in order, none empty, none over another.
fn spans_are_valid(blobs: &[BlobSpan]) -> bool {
    blobs.iter().all(|b| b.0 < b.1) && blobs.windows(2).all(|w| w[0].1 <= w[1].0)
}

/// `markers` with every marker whose `src` lies in one of `ranges` (both ends counted)
/// moved by `d` frames, as far as it fits; returns the distance that was moved too. The
/// ends of the ranges and the frames `pins` get a marker where they sound now first.
pub fn warp_shifted(
    markers: &[WarpMarker],
    ranges: &[(u64, u64)],
    pins: &[u64],
    d: i64,
) -> (Vec<WarpMarker>, i64) {
    let mut out = markers.to_vec();
    for src in (ranges.iter().flat_map(|r| [r.0, r.1])).chain(pins.iter().copied()) {
        pinned(&mut out, src);
    }
    let moves = |m: &WarpMarker| ranges.iter().any(|r| r.0 <= m.src && m.src <= r.1);
    let most = i128::from(WARP_SPEED_MOST);
    let (mut lo, mut hi) = (i128::MIN, i128::MAX);
    for m in out.iter().filter(|m| moves(m)) {
        lo = lo.max(-i128::from(m.at));
    }
    for w in out.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ds = i128::from(b.src) - i128::from(a.src);
        let da = i128::from(b.at) - i128::from(a.at);
        // The shortest and the longest the audio between the two may sound.
        let (least, longest) = ((ds + most - 1) / most, ds * most);
        match (moves(&a), moves(&b)) {
            (false, true) => {
                lo = lo.max(least - da);
                hi = hi.min(longest - da);
            }
            (true, false) => {
                lo = lo.max(da - longest);
                hi = hi.min(da - least);
            }
            _ => {}
        }
    }
    // A stretch read from a file may be past the limit already: it moves only towards it.
    let d = i128::from(d).clamp(lo.min(0), hi.max(0)) as i64;
    for m in out.iter_mut().filter(|m| moves(m)) {
        m.at = m.at.saturating_add_signed(d);
    }
    (out, d)
}

/// The heads that hold beside the frames `first..=last`: of the nearest blob that starts
/// before them and of the nearest that starts after them.
fn heads_beside(blobs: &[BlobSpan], first: u64, last: u64) -> impl Iterator<Item = u64> + '_ {
    let before = blobs.iter().rev().map(|b| b.0).find(|&h| h < first);
    let after = blobs.iter().map(|b| b.0).find(|&h| h > last);
    before.into_iter().chain(after)
}

/// The ranges that move and the frames that hold when the blobs `chosen` (indexes into
/// `blobs`, in order) are dragged by `part`.
fn drag_plan(blobs: &[BlobSpan], chosen: &[usize], part: BlobPart) -> (Vec<(u64, u64)>, Vec<u64>) {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut last: Option<usize> = None;
    for &i in chosen {
        let b = blobs[i];
        match part {
            // Chosen blobs next to each other move as one piece, with what lies between.
            BlobPart::Whole if last.is_some_and(|l| l + 1 == i) => {
                if let Some(r) = ranges.last_mut() {
                    r.1 = b.1;
                }
            }
            BlobPart::Whole => ranges.push(b),
            BlobPart::Head => ranges.push((b.0, b.0)),
            BlobPart::End => ranges.push((b.1, b.1)),
        }
        last = Some(i);
    }
    let mut pins: Vec<u64> = Vec::new();
    for r in &ranges {
        pins.extend(heads_beside(blobs, r.0, r.1));
    }
    pins.retain(|&p| !ranges.iter().any(|r| r.0 <= p && p <= r.1));
    (ranges, pins)
}

/// The markers after the blobs `chosen` of `blobs` are dragged by `d` frames (to the right
/// for more than 0), not tidied, and how far they went. `None` for blobs that cannot be
/// blobs and for an index that names none. The screen draws a drag with the same arithmetic
/// (`ui/src/components/pianoroll/voiceTime.ts`).
pub fn blobs_shifted(
    markers: &[WarpMarker],
    blobs: &[BlobSpan],
    chosen: &[usize],
    part: BlobPart,
    d: i64,
) -> Option<(Vec<WarpMarker>, i64)> {
    let in_order = chosen.windows(2).all(|w| w[0] < w[1]);
    if !spans_are_valid(blobs) || !in_order || chosen.last().is_some_and(|&i| i >= blobs.len()) {
        return None;
    }
    let (ranges, pins) = drag_plan(blobs, chosen, part);
    Some(warp_shifted(markers, &ranges, &pins, d))
}

/// How many times [`heads_placed`] goes over its heads: one that did not fit beside a
/// neighbour that had not moved yet fits the next time round.
const PLACE_ROUNDS: usize = 8;

/// The markers after the heads of some blobs are put where `targets` say (the index of a
/// blob and the frame its head is to sound at, as a marker's `at`), not tidied. The heads
/// of the other blobs stay where they sound. A blob goes as a whole, keeping its length,
/// when what follows it up to the next head can take that up; else only its head goes and
/// the blob gets longer or shorter. A head that cannot go all the way goes as far as it
/// fits. `None` as for [`blobs_shifted`].
pub fn heads_placed(
    markers: &[WarpMarker],
    blobs: &[BlobSpan],
    targets: &[(usize, u64)],
) -> Option<Vec<WarpMarker>> {
    if !spans_are_valid(blobs) || targets.iter().any(|t| t.0 >= blobs.len()) {
        return None;
    }
    let mut out = markers.to_vec();
    for _ in 0..PLACE_ROUNDS {
        let mut moved = false;
        for &(i, goal) in targets {
            let b = blobs[i];
            pinned(&mut out, b.0);
            let Some(now) = out.iter().find(|m| m.src == b.0).map(|m| m.at) else {
                continue;
            };
            let d = i128::from(goal) - i128::from(now);
            let d = d.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
            if d == 0 {
                continue;
            }
            let pins: Vec<u64> = heads_beside(blobs, b.0, b.0).collect();
            let head = warp_shifted(&out, &[(b.0, b.0)], &pins, d);
            // The end is the next blob's head when the two touch: it is not this blob's to
            // move.
            let touches = blobs.get(i + 1).is_some_and(|n| n.0 == b.1);
            let whole = (!touches).then(|| warp_shifted(&out, &[b], &pins, d));
            let (next, went) = match whole {
                Some(whole) if whole.1.abs() >= head.1.abs() => whole,
                _ => head,
            };
            if went != 0 {
                out = next;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    Some(out)
}

/// For each of `double` (moments, in order) the index of the one of `lead` (in order) it
/// is matched to. The pairs keep the order of both, no two share a partner, and none is
/// further apart than `reach`; among those the matching that costs least is taken, where a
/// pair costs how far apart the two are and a head of `double` with no partner `reach`.
pub fn match_heads(double: &[f64], lead: &[f64], reach: f64) -> Vec<Option<usize>> {
    let (n, m) = (double.len(), lead.len());
    let mut matched = vec![None; n];
    if n == 0 || m == 0 || reach.is_nan() || reach < 0.0 {
        return matched;
    }
    // `step[i][j]`: how the best way for the first `i` of `double` and `j` of `lead` ends.
    const SKIP_LEAD: u8 = 0;
    const SKIP_DOUBLE: u8 = 1;
    const PAIR: u8 = 2;
    let mut step = vec![SKIP_LEAD; (n + 1) * (m + 1)];
    let mut prev: Vec<f64> = vec![0.0; m + 1];
    let mut row: Vec<f64> = vec![0.0; m + 1];
    for i in 1..=n {
        row[0] = prev[0] + reach;
        step[i * (m + 1)] = SKIP_DOUBLE;
        for j in 1..=m {
            let apart = (double[i - 1] - lead[j - 1]).abs();
            let mut best = (row[j - 1], SKIP_LEAD);
            if prev[j] + reach < best.0 {
                best = (prev[j] + reach, SKIP_DOUBLE);
            }
            if apart <= reach && prev[j - 1] + apart <= best.0 {
                best = (prev[j - 1] + apart, PAIR);
            }
            row[j] = best.0;
            step[i * (m + 1) + j] = best.1;
        }
        std::mem::swap(&mut prev, &mut row);
    }
    let (mut i, mut j) = (n, m);
    while i > 0 {
        match step[i * (m + 1) + j] {
            PAIR => {
                matched[i - 1] = Some(j - 1);
                i -= 1;
                j -= 1;
            }
            SKIP_DOUBLE => i -= 1,
            _ => j -= 1,
        }
    }
    matched
}

/// The blobs `chosen` of the shown take of `clip` are dragged ([`blobs_shifted`]). One
/// step. `Unchanged` where nothing can move.
pub fn move_blobs(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    blobs: &[BlobSpan],
    chosen: &[usize],
    part: BlobPart,
    d: i64,
) -> Result<(Edit, TakeId), EditError> {
    let (_, c) = doc.clip(clip).ok_or(EditError::NoSuchClip(clip))?;
    let shown = &c.active_audio().ok_or(EditError::WrongKind)?.take;
    let (moved, _) =
        blobs_shifted(&shown.warp, blobs, chosen, part, d).ok_or(EditError::Unchanged)?;
    set_warp(doc, clip, take, &moved, StepKind::MoveVoiceTime { clip })
}

/// Which step [`place_heads`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsTo {
    /// 「頭を拍に寄せる」 of the chosen blobs.
    Beat,
    /// 「主旋律にそろえる」.
    Lead,
}

/// The heads of some blobs of the shown take of `clip` are put where `targets` say
/// ([`heads_placed`]). One step.
pub fn place_heads(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    blobs: &[BlobSpan],
    targets: &[(usize, u64)],
    to: HeadsTo,
) -> Result<(Edit, TakeId), EditError> {
    let (_, c) = doc.clip(clip).ok_or(EditError::NoSuchClip(clip))?;
    let shown = &c.active_audio().ok_or(EditError::WrongKind)?.take;
    let placed = heads_placed(&shown.warp, blobs, targets).ok_or(EditError::Unchanged)?;
    let step = match to {
        HeadsTo::Beat => StepKind::SnapVoice { clip },
        HeadsTo::Lead => StepKind::AlignVoice { clip },
    };
    set_warp(doc, clip, take, &placed, step)
}

#[cfg(test)]
mod tests;
