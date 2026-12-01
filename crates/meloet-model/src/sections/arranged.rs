//! Round 14 K1: the sections of the song put in another order (docs/architecture.md 27-19).
//!
//! A section is what [`section_from`] says of a marker: from the marker to the next later
//! one, or to the song's end. The lane shows one box for every tick that has markers (the
//! first of them names it), and what is before the first marker is no section: it stays at
//! the head.
//!
//! Every change here is one rule, [`arranged`]: the new song is a row of pieces of the old
//! one, each from the head of a bar to the head of a bar, and then the old song from `tail`
//! on. A piece may come more than once, or not at all.
//!
//! - a section `[a, b)` moved to `p` before it: `[0, p) [a, b) [p, a)`, tail `b`
//! - the same after it: `[0, a) [b, p) [a, b)`, tail `p`
//! - a copy of it at `p`: `[0, p) [a, b)`, tail `p`
//! - another order: what is before the first box, the boxes in the order asked for, and
//!   the tail from the end of the last box
//!
//! What has a place of its own (clips, markers, lyric lines) is put where its piece goes.
//! What is a line over the song (the lanes, the tempo, the meter, the chords and keys) is
//! made with the seams of the whole-section rule ([`super::Splice`]), one piece after
//! another, so every seam here is a seam as 「区間を複製」 makes it. Clips over an end of a
//! piece are cut there first, as that rule cuts them.
//!
//! Ids: of what comes more than once, the one that stays where it was keeps its id, else the
//! first in the new song that is not the copy of a drag with Alt; the others get new ids.
//! A lane whose points change gets a new id.

use std::sync::Arc;

use super::{Bars, Section, Splice, cut_clips, section_from, song_end, spliced};
use crate::automation::{AutoPoint, Lane, LaneId};
use crate::chords::{ChordId, ChordLane, ChordMark, KeyChange, KeyChangeId};
use crate::chunked::ChunkedVec;
use crate::edit::{Edit, EditError, Ids, MAX_TICK};
use crate::history::StepKind;
use crate::lyrics::LyricId;
use crate::song::{Clip, ClipId, Doc, Marker, MarkerId, Track};
use crate::tempo_map::{TempoMap, Timeline};
use crate::time::TickRange;

/// The most pieces a new order may have.
pub const ORDER_MAX: usize = 256;

/// A stretch of the old song, `from < to`, both heads of bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub from: u64,
    pub to: u64,
    /// A copy beside what it was made of: what it holds gets new ids.
    pub copy: bool,
}

impl Piece {
    pub fn new(from: u64, to: u64) -> Piece {
        Piece {
            from,
            to,
            copy: false,
        }
    }
}

/// The new song: `pieces` one after another, then the old song from `tail` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrangement {
    pub pieces: Vec<Piece>,
    pub tail: u64,
}

/// A piece where it is in the new song.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// Where it starts in the new song.
    pub at: u64,
    pub from: u64,
    /// `u64::MAX`: the tail, which has no end.
    pub to: u64,
    /// [`Piece::copy`].
    pub copy: bool,
}

impl Placed {
    fn holds(self, tick: u64) -> bool {
        self.from <= tick && tick < self.to
    }

    fn stays(self) -> bool {
        self.at == self.from
    }

    fn moved(self, tick: u64) -> Result<u64, EditError> {
        (tick - self.from)
            .checked_add(self.at)
            .filter(|&t| t <= MAX_TICK)
            .ok_or(EditError::OffTheSong)
    }

    /// The tick of the old song that is at `tick` of the new one, when this piece is there.
    pub fn old_tick(self, tick: u64) -> Option<u64> {
        let old = tick.checked_sub(self.at)?.checked_add(self.from)?;
        (old < self.to).then_some(old)
    }
}

impl Arrangement {
    /// The pieces and then the tail, each where it is in the new song.
    pub fn placed(&self) -> Vec<Placed> {
        let mut at = 0;
        let mut out = Vec::with_capacity(self.pieces.len() + 1);
        for p in &self.pieces {
            out.push(Placed {
                at,
                from: p.from,
                to: p.to,
                copy: p.copy,
            });
            at += p.to - p.from;
        }
        out.push(Placed {
            at,
            from: self.tail,
            to: u64::MAX,
            copy: false,
        });
        out
    }

    /// The same song with the pieces that follow each other in the old song as one: a
    /// seam is only where the song is really cut. A copy that follows what it was made
    /// beside is a part of that, and what comes after it is the copy.
    fn joined(&self) -> Arrangement {
        let mut pieces: Vec<Piece> = Vec::with_capacity(self.pieces.len());
        for &p in &self.pieces {
            match pieces.last_mut() {
                Some(last) if last.to == p.from => {
                    last.to = p.to;
                    last.copy &= p.copy;
                }
                _ => pieces.push(p),
            }
        }
        let last = pieces.pop_if(|last| last.to == self.tail);
        let tail = last.map_or(self.tail, |last| last.from);
        Arrangement { pieces, tail }
    }
}

/// A box of the section lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionBox {
    /// The first marker at `from`: the box has its name and color, and is named by it.
    pub marker: MarkerId,
    pub from: u64,
    pub to: u64,
    /// Bars long when both ends are heads of bars: only then it can be moved.
    pub bars: Option<u32>,
}

/// The boxes of the lane, in the order of the song: one for every tick with a marker that
/// has something after it (`section_from`), each up to the next.
pub fn section_boxes(doc: &Doc, map: &TempoMap) -> Vec<SectionBox> {
    let end = song_end(doc, map);
    let mut out: Vec<SectionBox> = Vec::new();
    for m in doc.markers.iter() {
        if out.last().is_some_and(|b| b.from == m.tick) {
            continue;
        }
        let (to, bars) = match section_from(doc, map, m.tick, end) {
            Section::Usable { to, bars, .. } => (to, Some(bars)),
            Section::NotOnBars => {
                let later = doc.markers.iter().map(|n| n.tick).find(|&t| t > m.tick);
                (later.unwrap_or(end), None)
            }
            Section::Empty => continue,
        };
        out.push(SectionBox {
            marker: m.id,
            from: m.tick,
            to,
            bars,
        });
    }
    out
}

fn box_of(boxes: &[SectionBox], marker: MarkerId) -> Result<(SectionBox, u32), EditError> {
    let b = (boxes.iter())
        .find(|b| b.marker == marker)
        .ok_or(EditError::NoSuchPoint)?;
    Ok((*b, b.bars.ok_or(EditError::Unchanged)?))
}

/// The section of `marker` at the head of the section of `before` (`None`: after the last
/// box), moved or copied. `NoSuchPoint` when a marker names no box, `Unchanged` when an end
/// is not the head of a bar or nothing would move.
pub fn section_move(
    doc: &Doc,
    marker: MarkerId,
    before: Option<MarkerId>,
    copy: bool,
) -> Result<(Arrangement, u32), EditError> {
    let map = TempoMap::new(&doc.timeline);
    let boxes = section_boxes(doc, &map);
    let (moved, bars) = box_of(&boxes, marker)?;
    let (a, b) = (moved.from, moved.to);
    let p = match before {
        Some(m) => box_of(&boxes, m)?.0.from,
        None => boxes.last().map_or(b, |last| last.to),
    };
    if map.bar_at_or_after(p) != p {
        return Err(EditError::Unchanged);
    }
    let piece = |from: u64, to: u64| (from < to).then_some(Piece::new(from, to));
    let (pieces, tail) = if copy {
        let copied = Piece {
            copy: true,
            ..Piece::new(a, b)
        };
        ([piece(0, p), Some(copied), None], p)
    } else if p < a {
        ([piece(0, p), piece(a, b), piece(p, a)], b)
    } else if p > b {
        ([piece(0, a), piece(b, p), piece(a, b)], p)
    } else {
        return Err(EditError::Unchanged);
    };
    let pieces = pieces.into_iter().flatten().collect();
    Ok((Arrangement { pieces, tail }, bars))
}

/// The boxes in another order: what is before the first box, the boxes of `order` (each
/// named by its marker; one may come more than once, one not named goes), and what comes
/// after the last box. `Unchanged` when a box of the song cannot be moved, with no order or
/// with more than [`ORDER_MAX`]; `NoSuchPoint` when a marker names no box.
pub fn section_order(doc: &Doc, order: &[MarkerId]) -> Result<Arrangement, EditError> {
    let map = TempoMap::new(&doc.timeline);
    let boxes = section_boxes(doc, &map);
    let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else {
        return Err(EditError::Unchanged);
    };
    if order.is_empty() || order.len() > ORDER_MAX || boxes.iter().any(|b| b.bars.is_none()) {
        return Err(EditError::Unchanged);
    }
    let mut pieces = Vec::with_capacity(order.len() + 1);
    if first.from > 0 {
        pieces.push(Piece::new(0, first.from));
    }
    for &m in order {
        let (b, _) = box_of(&boxes, m)?;
        pieces.push(Piece::new(b.from, b.to));
    }
    Ok(Arrangement {
        pieces,
        tail: last.to,
    })
}

/// A drag of a box of the lane: one step. Errors as [`section_move`] and [`arranged`].
pub fn move_section(
    doc: &Doc,
    marker: MarkerId,
    before: Option<MarkerId>,
    copy: bool,
) -> Result<Edit, EditError> {
    let (to, bars) = section_move(doc, marker, before, copy)?;
    let step = match copy {
        true => StepKind::CopySection { marker, bars },
        false => StepKind::MoveSection { marker, bars },
    };
    Ok(Edit {
        doc: arranged(doc, &to)?,
        step,
    })
}

/// 「この順にする」: one step. Errors as [`section_order`] and [`arranged`].
pub fn reorder_sections(doc: &Doc, order: &[MarkerId]) -> Result<Edit, EditError> {
    let to = section_order(doc, order)?;
    Ok(Edit {
        doc: arranged(doc, &to)?,
        step: StepKind::ReorderSections {
            sections: order.len() as u32,
        },
    })
}

/// The song as `to` says. `Unchanged` when it is the song as it is, or an end of a piece is
/// not the head of a bar; `OffTheSong` when it would get too long.
pub fn arranged(doc: &Doc, to: &Arrangement) -> Result<Doc, EditError> {
    let map = TempoMap::new(&doc.timeline);
    let to = to.joined();
    let on_bar = |tick: u64| map.bar_at_or_after(tick) == tick;
    let whole = |p: &Piece| p.from < p.to && on_bar(p.from) && on_bar(p.to);
    if (to.pieces.is_empty() && to.tail == 0) || !to.pieces.iter().all(whole) || !on_bar(to.tail) {
        return Err(EditError::Unchanged);
    }
    let placed = to.placed();
    let mut new = doc.clone();
    let mut cuts: Vec<u64> = (to.pieces.iter())
        .flat_map(|p| [p.from, p.to])
        .chain([to.tail])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    for at in cuts {
        new = cut_clips(&new, at)?;
    }
    let lines = lines_of(doc, &map, &to)?;
    let mut ids = Ids(new.next_id);
    for (track, lined) in new.tracks.iter_mut().zip(&lines.tracks) {
        let clips = place_clips(&track.clips, &placed, &mut ids)?;
        let lanes = renew_lanes(&track.automation, &lined.automation, &placed, &mut ids)?;
        if clips.is_some() || lanes.is_some() {
            let t = Arc::make_mut(track);
            t.clips = clips.unwrap_or_else(|| std::mem::take(&mut t.clips));
            t.automation = lanes.unwrap_or_else(|| std::mem::take(&mut t.automation));
        }
    }
    let lanes = renew_lanes(&doc.master_lanes, &lines.master_lanes, &placed, &mut ids)?;
    if let Some(lanes) = lanes {
        new.master_lanes = lanes;
    }
    new.markers = Arc::new(place_markers(&doc.markers, &placed, &mut ids)?);
    if !doc.lyrics.is_empty() {
        let mut lyrics = Vec::with_capacity(doc.lyrics.len());
        place(
            &doc.lyrics,
            &placed,
            |l| l.tick,
            |l, tick, fresh| {
                let mut l = l.clone();
                l.tick = tick;
                if fresh {
                    l.id = LyricId(ids.next()?);
                }
                lyrics.push(l);
                Ok(())
            },
        )?;
        new.lyrics = Arc::new(lyrics);
    }
    if !doc.chords.chords.is_empty() || !doc.chords.keys.is_empty() {
        new.chords = Arc::new(renew_chords(&doc.chords, &lines.chords, &placed, &mut ids)?);
    }
    let timeline = without_repeats(&lines.timeline, &doc.timeline, &map, &placed);
    debug_assert_eq!(timeline.check(), Ok(()));
    if timeline != *doc.timeline {
        new.timeline = Arc::new(timeline);
    }
    new.loop_range = doc.loop_range.and_then(|range| place_loop(range, &placed));
    new.next_id = ids.0;
    Ok(new)
}

/// Each thing of `old` (in the order of tick) where it is in the new song, piece by piece:
/// `put(thing, its new tick, whether it needs a new id)`.
fn place<T>(
    old: &[T],
    placed: &[Placed],
    tick: impl Fn(&T) -> u64,
    mut put: impl FnMut(&T, u64, bool) -> Result<(), EditError>,
) -> Result<(), EditError> {
    for (i, p) in placed.iter().enumerate() {
        let from = old.partition_point(|x| tick(x) < p.from);
        for x in old[from..].iter().take_while(|x| p.holds(tick(x))) {
            put(x, p.moved(tick(x))?, keeper(placed, tick(x)) != Some(i))?;
        }
    }
    Ok(())
}

/// Which of the pieces that hold `tick` keeps the ids of what is there: the one that stays
/// where it was, else the first that is no copy, else the first.
fn keeper(placed: &[Placed], tick: u64) -> Option<usize> {
    let first = |ok: &dyn Fn(&Placed) -> bool| placed.iter().position(|p| p.holds(tick) && ok(p));
    first(&|p| p.stays() && !p.copy)
        .or_else(|| first(&|p| !p.copy))
        .or_else(|| first(&|_| true))
}

/// `None`: the clips stay as they are. No clip is over an end of a piece.
fn place_clips(
    clips: &[Arc<Clip>],
    placed: &[Placed],
    ids: &mut Ids,
) -> Result<Option<Vec<Arc<Clip>>>, EditError> {
    let mut out: Vec<Arc<Clip>> = Vec::with_capacity(clips.len());
    place(
        clips,
        placed,
        |c| c.start,
        |c, start, fresh| {
            if !fresh && start == c.start {
                out.push(Arc::clone(c));
                return Ok(());
            }
            let id = match fresh {
                true => ClipId(ids.next()?),
                false => c.id,
            };
            let end = (c.end - c.start)
                .checked_add(start)
                .filter(|&e| e <= MAX_TICK)
                .ok_or(EditError::OffTheSong)?;
            out.push(Arc::new(Clip {
                id,
                start,
                end,
                ..Clip::clone(c)
            }));
            Ok(())
        },
    )?;
    let same = out.len() == clips.len() && out.iter().zip(clips).all(|(a, b)| Arc::ptr_eq(a, b));
    Ok((!same).then_some(out))
}

fn place_markers(
    markers: &[Marker],
    placed: &[Placed],
    ids: &mut Ids,
) -> Result<Vec<Marker>, EditError> {
    let mut out = Vec::with_capacity(markers.len());
    place(
        markers,
        placed,
        |m| m.tick,
        |m, tick, fresh| {
            let id = match fresh {
                true => MarkerId(ids.next()?),
                false => m.id,
            };
            out.push(Marker {
                id,
                tick,
                ..m.clone()
            });
            Ok(())
        },
    )?;
    out.sort_by_key(|m| (m.tick, m.id));
    Ok(out)
}

/// The loop stays with its piece when it is all inside one (the one that keeps the ids
/// there), and goes when its piece does; else it stays at its ticks.
fn place_loop(range: TickRange, placed: &[Placed]) -> Option<TickRange> {
    let inside = |p: &Placed| p.from <= range.start() && range.end() <= p.to;
    let with = (placed.iter().find(|p| inside(p) && p.stays() && !p.copy))
        .or_else(|| placed.iter().find(|p| inside(p) && !p.copy))
        .or_else(|| placed.iter().find(|p| inside(p)));
    match with {
        Some(p) => TickRange::new(p.moved(range.start()).ok()?, p.moved(range.end()).ok()?),
        None if placed.iter().any(|p| p.holds(range.start())) => Some(range),
        None => None,
    }
}

/// `None`: every lane stays as it is. `lined`: the same lanes with their new points.
fn renew_lanes(
    lanes: &[Arc<Lane>],
    lined: &[Arc<Lane>],
    placed: &[Placed],
    ids: &mut Ids,
) -> Result<Option<Vec<Arc<Lane>>>, EditError> {
    let mut out = Vec::with_capacity(lanes.len());
    let mut changed = false;
    for (lane, new) in lanes.iter().zip(lined) {
        let points = settled_head(lane, new, placed).unwrap_or_else(|| new.points.clone());
        if points == lane.points {
            out.push(Arc::clone(lane));
            continue;
        }
        changed = true;
        out.push(Arc::new(Lane {
            id: LaneId(ids.next()?),
            points,
            ..Lane::clone(new)
        }));
    }
    Ok(changed.then_some(out))
}

/// A lane whose first point is later than where the new song starts: the last cut leaves
/// its first value in a point at the head. Where the value stays up to the next point (a
/// stepped lane, or no next point), that point says the same at any tick before the next
/// one. It goes where the lane's first point is now, or, when that one is gone, to the last
/// seam before the next point, where the whole-section rule puts it. `None`: nothing to
/// move.
fn settled_head(old: &Lane, new: &Lane, placed: &[Placed]) -> Option<ChunkedVec<AutoPoint>> {
    let head = *new.points.first()?;
    let first = old.points.first()?.tick;
    let flat = old.step || new.points.len() == 1;
    if !flat || head.tick != 0 || first <= placed[0].from {
        return None;
    }
    let next = new.points.iter().nth(1).map_or(u64::MAX, |p| p.tick);
    let moved = (placed.iter().filter(|p| p.holds(first)))
        .filter_map(|p| p.moved(first).ok())
        .min();
    let seam = placed[1..].iter().map(|p| p.at).rfind(|&at| at < next);
    let mut points = new.points.to_vec();
    points[0].tick = moved.filter(|&at| at < next).or(seam)?;
    Some(ChunkedVec::sharing(&points, &old.points))
}

/// The chords and keys of `lined` with the ids of `old`: one that came with its piece has
/// the id it had (as [`keeper`] says), one a seam made a new one. One a seam made that only
/// repeats what sounds before it (a later piece covered its seam) is left out.
fn renew_chords(
    old: &ChordLane,
    lined: &ChordLane,
    placed: &[Placed],
    ids: &mut Ids,
) -> Result<ChordLane, EditError> {
    // The piece a tick of the new song is in, and the old tick there.
    let source = |tick: u64| {
        let i = placed.partition_point(|p| p.at <= tick).checked_sub(1)?;
        let from = placed[i].old_tick(tick)?;
        Some((keeper(placed, from) == Some(i), from))
    };
    let mut new = ChordLane {
        chords: Vec::with_capacity(lined.chords.len()),
        keys: Vec::with_capacity(lined.keys.len()),
        followers: lined.followers.clone(),
    };
    for c in &lined.chords {
        let came = source(c.tick).and_then(|(keeps, from)| {
            let o = old.chords.iter().find(|o| o.tick == from)?;
            (o.chord == c.chord).then_some((keeps, o.id))
        });
        if came.is_none() && new.chords.last().is_some_and(|b| b.chord == c.chord) {
            continue;
        }
        let id = match came {
            Some((true, id)) => id,
            _ => ChordId(ids.next()?),
        };
        new.chords.push(ChordMark { id, ..*c });
    }
    for k in &lined.keys {
        let came = source(k.tick).and_then(|(keeps, from)| {
            let o = old.keys.iter().find(|o| o.tick == from)?;
            (o.key == k.key).then_some((keeps, o.id))
        });
        if came.is_none() && new.keys.last().is_some_and(|b| b.key == k.key) {
            continue;
        }
        let id = match came {
            Some((true, id)) => id,
            _ => KeyChangeId(ids.next()?),
        };
        new.keys.push(KeyChange { id, ..*k });
    }
    Ok(new)
}

/// The lines of the song arranged as `to` (already joined): a `Doc` of which only the
/// lanes of the tracks and the master, the chords and keys, and the timeline count.
///
/// Made with the whole-section rule alone. The song is `[0, e)` with nothing at `e` or
/// later. First a copy of the tail is put behind it, so that what the new song ends with,
/// and goes on with for ever, is what the old one did. Then each piece goes in between the
/// new song so far and that tail: a copy of everything from the piece's start on is put
/// there (`keep` the seam, `resume` the piece's start), and what of the copy is past the
/// piece's end is taken out again. At last the old song is taken out from the front.
fn lines_of(doc: &Doc, map: &TempoMap, to: &Arrangement) -> Result<Doc, EditError> {
    let mut cur = doc.clone();
    for track in &mut cur.tracks {
        if !track.clips.is_empty() {
            *track = Arc::new(Track {
                clips: Vec::new(),
                ..Track::clone(track)
            });
        }
    }
    cur.markers = Arc::default();
    cur.lyrics = Arc::default();
    cur.loop_range = None;
    cur.timeline = Arc::new(without_open_ramp(&doc.timeline));

    let lanes = (doc.tracks.iter().flat_map(|t| &t.automation)).chain(&doc.master_lanes);
    let last = lanes
        .filter_map(|l| l.points.last().map(|p| p.tick))
        .chain(doc.chords.chords.last().map(|c| c.tick))
        .chain(doc.chords.keys.last().map(|k| k.tick))
        .chain(doc.timeline.tempo_points.last().map(|p| p.tick))
        .chain((doc.timeline.meter_changes.last()).map(|c| map.tick_of_bar(u64::from(c.bar))))
        .chain(to.pieces.iter().map(|p| p.to))
        .chain([to.tail])
        .max()
        .unwrap_or(0);
    // A whole bar past everything, so the tail is never empty.
    let e = map.tick_of_bar(map.meter_at(last).bar + 2);
    let over = |a: u64, b: u64| a.checked_add(b).ok_or(EditError::OffTheSong);

    cur = splice(&cur, e, to.tail)?;
    let mut len = 0;
    for p in &to.pieces {
        let seam = over(e, len)?;
        cur = splice(&cur, seam, p.from)?;
        // Behind the piece: the rest of the old song, and the new song so far once more.
        let piece_end = over(seam, p.to - p.from)?;
        let rest_end = over(over(seam, e - p.from)?, len)?;
        cur = splice(&cur, piece_end, rest_end)?;
        len += p.to - p.from;
    }
    splice(&cur, 0, e)
}

fn splice(doc: &Doc, keep: u64, resume: u64) -> Result<Doc, EditError> {
    let cut = Splice {
        keep,
        gap: 0,
        resume,
    };
    let map = TempoMap::new(&doc.timeline);
    spliced(doc, cut, Bars::of(&map, cut, 0)?)
}

/// `new` without the tempo points and meter changes that only repeat what is in force
/// before them. One the old song has at that place stays, as the whole-section rule keeps
/// a point on a seam; the ones that go were made at a seam that a later piece covered.
fn without_repeats(new: &Timeline, old: &Timeline, was: &TempoMap, placed: &[Placed]) -> Timeline {
    let old_tick = |tick: u64| {
        let i = placed.partition_point(|p| p.at <= tick).checked_sub(1)?;
        placed[i].old_tick(tick)
    };
    let now = TempoMap::new(new);
    let mut t = new.clone();
    let mut before = (new.tempo, new.head_ramp);
    let last = new.tempo_points.len().saturating_sub(1);
    let mut i = 0;
    t.tempo_points.retain(|p| {
        let ramps = p.ramp && i < last;
        i += 1;
        let real =
            old_tick(p.tick).is_some_and(|tick| old.tempo_points.iter().any(|o| o.tick == tick));
        let repeats = !before.1 && before.0 == p.tempo && !ramps && !real;
        if !repeats {
            before = (p.tempo, p.ramp);
        }
        !repeats
    });
    let mut before = new.meter;
    t.meter_changes.retain(|c| {
        let real = old_tick(now.tick_of_bar(u64::from(c.bar))).is_some_and(|tick| {
            let at = was.meter_at(tick);
            at.bar_tick == tick && (old.meter_changes.iter()).any(|o| u64::from(o.bar) == at.bar)
        });
        let repeats = before == c.meter && !real;
        before = c.meter;
        !repeats
    });
    t
}

/// A last tempo point that says it ramps has nothing to ramp to, and must not find
/// something when a piece comes after it.
fn without_open_ramp(t: &Timeline) -> Timeline {
    let mut t = t.clone();
    match t.tempo_points.last_mut() {
        Some(last) => last.ramp = false,
        None => t.head_ramp = false,
    }
    t
}
