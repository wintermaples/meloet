//! Warp of a vocal clip (round 14, E3; docs/architecture.md 27-6): the markers of its shown
//! take, the map they make, and the edits that change them.
//!
//! A marker `{src, at}` says that the audio of file frame `src` sounds at the moment file
//! frame `at` would sound with no warp. "The moment a frame would sound" is what
//! [`FileClock`](super::follow::FileClock) knows, for a clip that follows the song's tempo
//! and for one that does not: warp is laid over it, and the clock itself knows nothing of
//! it. So the place of the audio at a tick of the song is
//! `WarpMap::src_at(FileClock::frame_at(tick))`.
//!
//! A take never changes, so a change of the markers gives the clip a take with a new id in
//! the same place, over the same audio and the same range of it, as `fix_pitch` does.
//! Another clip that shows the old take keeps it.

use std::sync::Arc;

use super::{AudioTake, WarpMarker};
use crate::edit::{Edit, EditError, Ids, clip_index, with_track};
use crate::history::StepKind;
use crate::song::{Clip, ClipId, ClipTake, ClipTakes, Doc, TakeId, Track};

/// The most a stretch between two markers may be faster or slower than the file when an
/// edit makes it: twice or half. The part that stretches keeps places right up to there
/// (docs/architecture.md 22-8).
pub const WARP_SPEED_MOST: u64 = 2;
/// The same for markers that are read from a song file: a little more room, so that a
/// marker an edit rounded by a frame is never thrown away.
const VALID_SPEED_MOST: u64 = 4;
/// The most markers a take has.
pub const WARP_MARKERS_MOST: usize = 8192;

/// Whether `markers` may be the warp of a take: in the order of `src`, the audio never
/// going backwards or standing still, and no stretch between two of them past four times.
pub fn warp_is_valid(markers: &[WarpMarker]) -> bool {
    markers.len() <= WARP_MARKERS_MOST
        && markers.windows(2).all(|w| {
            let (a, b) = (w[0], w[1]);
            a.src < b.src && a.at < b.at && {
                let (ds, da) = (b.src - a.src, b.at - a.at);
                ds <= da.saturating_mul(VALID_SPEED_MOST)
                    && da <= ds.saturating_mul(VALID_SPEED_MOST)
            }
        })
}

/// The markers as a map between "the frame that would sound with no warp" (`at`) and "the
/// frame that sounds" (`src`), both with fractions. Straight lines between the markers; at
/// the file's own speed before the first and after the last. With no markers nothing moves.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WarpMap {
    /// `(at, src)`, in order.
    points: Vec<(f64, f64)>,
}

impl WarpMap {
    /// `scale`: frames of the audio the map is asked about for one frame of the file (1 for
    /// the file itself; the rate of a copy over the rate of the file for the copy).
    pub fn new(markers: &[WarpMarker], scale: f64) -> WarpMap {
        WarpMap {
            points: (markers.iter())
                .map(|m| (m.at as f64 * scale, m.src as f64 * scale))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The frame that sounds at the moment `at` would sound with no warp.
    pub fn src_at(&self, at: f64) -> f64 {
        along(&self.points, at, |p| p.0, |p| p.1)
    }

    /// The moment the audio of frame `src` sounds, as the frame that would sound then with
    /// no warp.
    pub fn at_of(&self, src: f64) -> f64 {
        along(&self.points, src, |p| p.1, |p| p.0)
    }
}

fn along(
    points: &[(f64, f64)],
    x: f64,
    from: impl Fn(&(f64, f64)) -> f64,
    to: impl Fn(&(f64, f64)) -> f64,
) -> f64 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return x;
    };
    if x <= from(first) {
        return to(first) + (x - from(first));
    }
    if x >= from(last) {
        return to(last) + (x - from(last));
    }
    // The first point past `x`: there is one, and one before it.
    let i = points.partition_point(|p| from(p) <= x);
    let (a, b) = (&points[i - 1], &points[i]);
    to(a) + (x - from(a)) * (to(b) - to(a)) / (from(b) - from(a))
}

/// `markers` without those that say nothing: one on the straight line between its
/// neighbours, and one at an end from which the audio runs at its own speed to the next.
/// Markers that move nothing at all come out empty.
pub fn warp_tidied(markers: &[WarpMarker]) -> Vec<WarpMarker> {
    let mut kept: Vec<WarpMarker> = markers.to_vec();
    loop {
        let own_speed = |a: WarpMarker, b: WarpMarker| {
            i128::from(b.src) - i128::from(a.src) == i128::from(b.at) - i128::from(a.at)
        };
        let says_nothing = |i: usize| -> bool {
            let m = kept[i];
            match (i.checked_sub(1).map(|j| kept[j]), kept.get(i + 1).copied()) {
                (None, None) => m.src == m.at,
                (None, Some(next)) => own_speed(m, next),
                (Some(prev), None) => own_speed(prev, m),
                (Some(prev), Some(next)) => {
                    let d = |a: u64, b: u64| i128::from(a) - i128::from(b);
                    d(m.at, prev.at) * d(next.src, prev.src)
                        == d(m.src, prev.src) * d(next.at, prev.at)
                }
            }
        };
        match (0..kept.len()).find(|&i| says_nothing(i)) {
            Some(i) => {
                kept.remove(i);
            }
            None => return kept,
        }
    }
}

/// One marker moved (`move_warp_marker`), in frames of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarpMove {
    /// The audio that is moved: an onset of the take.
    pub src: u64,
    /// Where it is to sound.
    pub at: u64,
    /// What stays where it sounds now on each side: the onsets next to `src`, or the ends
    /// of the take where there is none. `before < src < after`.
    pub before: u64,
    pub after: u64,
}

/// `markers` with a marker at `src` wherever the audio of `src` sounds now: the map stays
/// as it is (but for the rounding to a whole frame).
pub(super) fn pinned(markers: &mut Vec<WarpMarker>, src: u64) {
    let i = markers.partition_point(|m| m.src < src);
    if markers.get(i).is_some_and(|m| m.src == src) {
        return;
    }
    let at = WarpMap::new(markers, 1.0)
        .at_of(src as f64)
        .round()
        .max(0.0) as u64;
    markers.insert(i, WarpMarker { src, at });
}

/// The markers after `mv`, not tidied: `before` and `after` are held where they sound now,
/// and `src` goes to `at`, as far as the audio between it and the markers beside it is
/// stretched to no more than [`WARP_SPEED_MOST`] or its inverse. `None` where the move
/// cannot be (the three frames out of order, markers too near each other to tell apart).
/// The screen draws a drag with the same arithmetic
/// (`ui/src/components/arrange/warp.ts`).
pub fn warp_moved(markers: &[WarpMarker], mv: WarpMove) -> Option<Vec<WarpMarker>> {
    if !(mv.before < mv.src && mv.src < mv.after) {
        return None;
    }
    let mut out = markers.to_vec();
    for src in [mv.before, mv.src, mv.after] {
        pinned(&mut out, src);
    }
    let i = out.iter().position(|m| m.src == mv.src)?;
    let (prev, next) = (*out.get(i.checked_sub(1)?)?, *out.get(i + 1)?);
    if !(prev.at < out[i].at && out[i].at < next.at) {
        return None;
    }
    let (d1, d2) = (mv.src - prev.src, next.src - mv.src);
    let most = WARP_SPEED_MOST;
    let lo = (prev.at + d1.div_ceil(most)).max(next.at.saturating_sub(d2.saturating_mul(most)));
    let hi = (prev.at.saturating_add(d1.saturating_mul(most)))
        .min(next.at.saturating_sub(d2.div_ceil(most)));
    // A stretch read from a file may be past the edits' limit already: such a marker
    // moves only towards the limit.
    let (lo, hi) = (lo.min(out[i].at), hi.max(out[i].at));
    out[i].at = mv.at.clamp(lo, hi);
    Some(out)
}

/// Where an onset is to go (`warp_snapped`), in frames of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpTarget {
    pub src: u64,
    pub at: u64,
    /// How strong the onset is: the stronger one wins where two cannot both be moved.
    pub strength: f32,
}

/// The markers after 「頭を拍に寄せる」 over the audio `from..to` (frames of the file: what
/// the clip sounds of it now), not tidied. The two ends are held where they sound now, so
/// what the clip starts and ends with stays; the markers inside the range give way to the
/// targets; those outside stay. The targets are taken strongest first, and one that would
/// stretch the audio beside it past [`WARP_SPEED_MOST`], or pass a marker already there,
/// is left out: its audio goes with its neighbours.
pub fn warp_snapped(
    markers: &[WarpMarker],
    from: u64,
    to: u64,
    targets: &[WarpTarget],
) -> Vec<WarpMarker> {
    if from >= to {
        return markers.to_vec();
    }
    let mut ends = markers.to_vec();
    pinned(&mut ends, from);
    pinned(&mut ends, to);
    let mut out: Vec<WarpMarker> = (ends.into_iter())
        .filter(|m| m.src <= from || m.src >= to)
        .collect();
    let mut order: Vec<&WarpTarget> = (targets.iter())
        .filter(|t| from < t.src && t.src < to)
        .collect();
    order.sort_by(|a, b| b.strength.total_cmp(&a.strength).then(a.src.cmp(&b.src)));
    let most = WARP_SPEED_MOST;
    let fits = |a: WarpMarker, b: WarpMarker| {
        a.at < b.at && {
            let (ds, da) = (b.src - a.src, b.at - a.at);
            ds <= da.saturating_mul(most) && da <= ds.saturating_mul(most)
        }
    };
    for t in order {
        if out.len() >= WARP_MARKERS_MOST {
            break;
        }
        let i = out.partition_point(|m| m.src < t.src);
        let new = WarpMarker {
            src: t.src,
            at: t.at,
        };
        // Both ends are in `out`, so a target inside the range has a marker on each side.
        let (Some(&prev), Some(&next)) = (i.checked_sub(1).and_then(|j| out.get(j)), out.get(i))
        else {
            continue;
        };
        if next.src != t.src && fits(prev, new) && fits(new, next) {
            out.insert(i, new);
        }
    }
    out
}

/// The shown take of `clip` gets `markers` (tidied here), as the step `step`. `take`: the
/// take the markers were made for; when the clip shows another one by now, nothing happens
/// (`NoSuchTake`). Returns the new take's id. `Unchanged` for the markers it has; `BadTake`
/// for markers that cannot be.
pub fn set_warp(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    markers: &[WarpMarker],
    step: StepKind,
) -> Result<(Edit, TakeId), EditError> {
    let (ti, ci) = clip_index(doc, clip)?;
    let track = &doc.tracks[ti];
    let c = &track.clips[ci];
    let ClipTakes::Vocal { takes, shape } = &c.takes else {
        return Err(EditError::WrongKind);
    };
    let shown = &takes[c.active];
    if shown.take.id != take {
        return Err(EditError::NoSuchTake(c.active));
    }
    if !warp_is_valid(markers) {
        return Err(EditError::BadTake(c.active));
    }
    let warp = warp_tidied(markers);
    if shown.take.warp == warp {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = TakeId(ids.next()?);
    let mut takes = takes.clone();
    takes[c.active] = ClipTake {
        take: Arc::new(AudioTake {
            id,
            warp,
            ..AudioTake::clone(&shown.take)
        }),
        offset: shown.offset,
    };
    let mut clips = track.clips.clone();
    clips[ci] = Arc::new(Clip {
        takes: ClipTakes::Vocal {
            takes,
            shape: *shape,
        },
        ..Clip::clone(c)
    });
    let mut new = with_track(
        doc,
        ti,
        Track {
            clips,
            ..Track::clone(track)
        },
    );
    new.next_id = ids.0;
    Ok((Edit { doc: new, step }, id))
}

/// One marker of the shown take of `clip` is dragged ([`warp_moved`]). One step.
pub fn move_warp_marker(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    mv: WarpMove,
) -> Result<(Edit, TakeId), EditError> {
    let shown = shown_take(doc, clip)?;
    let moved = warp_moved(&shown.warp, mv).ok_or(EditError::Unchanged)?;
    set_warp(doc, clip, take, &moved, StepKind::WarpAudio { clip })
}

/// 「頭を拍に寄せる」 of the shown take of `clip` ([`warp_snapped`]). One step.
pub fn snap_warp(
    doc: &Doc,
    clip: ClipId,
    take: TakeId,
    from: u64,
    to: u64,
    targets: &[WarpTarget],
) -> Result<(Edit, TakeId), EditError> {
    let shown = shown_take(doc, clip)?;
    let snapped = warp_snapped(&shown.warp, from, to, targets);
    set_warp(doc, clip, take, &snapped, StepKind::SnapOnsets { clip })
}

/// The shown take of `clip` loses its markers: the audio is as it was. One step.
pub fn clear_warp(doc: &Doc, clip: ClipId, take: TakeId) -> Result<(Edit, TakeId), EditError> {
    set_warp(doc, clip, take, &[], StepKind::ClearWarp { clip })
}

fn shown_take(doc: &Doc, clip: ClipId) -> Result<&Arc<AudioTake>, EditError> {
    let (_, c) = doc.clip(clip).ok_or(EditError::NoSuchClip(clip))?;
    (c.active_audio().map(|t| &t.take)).ok_or(EditError::WrongKind)
}

#[cfg(test)]
mod tests;
