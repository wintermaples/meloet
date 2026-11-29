//! The volume line inside a vocal clip (round 14, R5; docs/architecture.md 27-16): points of
//! a gain in dB along the clip, which the clip's audio is multiplied by on top of its volume
//! and its fades.
//!
//! The line lives on the clip, not on a take (a take never changes), and moves with the
//! clip. The points are in ticks from the clip's start, `0..=length`, each tick once, in
//! order. Between two points the line goes straight in dB; before the first and after the
//! last it keeps their values. A clip with no points has no line (0 dB all along).

use std::sync::Arc;

use super::ClipGain;
use crate::edit::{Edit, EditError, clip_index, with_track};
use crate::history::StepKind;
use crate::song::{Clip, ClipId, Doc, Track};

/// One point of a clip's volume line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LevelPoint {
    /// Ticks from the clip's start, up to its length.
    pub tick: u64,
    pub gain: ClipGain,
}

/// A line has at most this many points.
pub const LEVEL_POINTS_MOST: usize = 20_000;

/// The points of a clip's volume line; none for a clip without one (always for a keys clip).
/// Shared, so the copies the history keeps of a clip share one list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ClipLevel(Option<Arc<[LevelPoint]>>);

impl ClipLevel {
    pub const NONE: ClipLevel = ClipLevel(None);

    /// The line of `points`, which are to be valid ([`level_is_valid`]); none when empty.
    pub fn new(points: Vec<LevelPoint>) -> ClipLevel {
        match points.is_empty() {
            true => ClipLevel::NONE,
            false => ClipLevel(Some(points.into())),
        }
    }

    pub fn points(&self) -> &[LevelPoint] {
        self.0.as_deref().unwrap_or(&[])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// The line's gain at `tick` (from the clip's start, with its fraction), in dB.
    pub fn db_at(&self, tick: f64) -> f64 {
        level_db_at(self.points(), tick)
    }
}

/// The gain of the line `points` at `tick`, in dB: 0 for no points.
pub fn level_db_at(points: &[LevelPoint], tick: f64) -> f64 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 0.0;
    };
    // Also what is not a number: the first value.
    if tick.is_nan() || tick <= first.tick as f64 {
        return first.gain.db();
    }
    if tick >= last.tick as f64 {
        return last.gain.db();
    }
    let i = points.partition_point(|p| (p.tick as f64) <= tick);
    let (a, b) = (points[i - 1], points[i]);
    let share = (tick - a.tick as f64) / (b.tick - a.tick) as f64;
    a.gain.db() + (b.gain.db() - a.gain.db()) * share
}

/// Whether `points` may be the line of a clip `length` ticks long.
pub fn level_is_valid(points: &[LevelPoint], length: u64) -> bool {
    points.len() <= LEVEL_POINTS_MOST
        && points.iter().all(|p| p.tick <= length)
        && points.windows(2).all(|w| w[0].tick < w[1].tick)
}

/// The gain nearest to `db` in the range of a point; the ends for what is out of it.
fn gain_near(db: f64) -> ClipGain {
    ClipGain::from_db(db).unwrap_or(ClipGain::UNITY)
}

/// The line of a clip whose start moved by `shift` ticks (later is above 0) and that is
/// `length` long now: what sounded at a place of the song still sounds there. Points that
/// are no longer inside the clip go; where some went, a point at that edge keeps the value
/// the line had there.
pub(crate) fn level_window(level: &ClipLevel, shift: i64, length: u64) -> ClipLevel {
    let points = level.points();
    if points.is_empty() {
        return ClipLevel::NONE;
    }
    let moved = |p: &LevelPoint| i128::from(p.tick) - i128::from(shift);
    let edge = |at: i128| LevelPoint {
        tick: at as u64,
        gain: gain_near(level_db_at(points, (at + i128::from(shift)) as f64)),
    };
    let inside = |at: i128| (0..=i128::from(length)).contains(&at);
    let mut out: Vec<LevelPoint> = Vec::with_capacity(points.len() + 2);
    if points.iter().any(|p| moved(p) < 0) {
        out.push(edge(0));
    }
    for p in points {
        let at = moved(p);
        if inside(at) && out.last().is_none_or(|last| i128::from(last.tick) < at) {
            out.push(LevelPoint {
                tick: at as u64,
                gain: p.gain,
            });
        }
    }
    if points.iter().any(|p| moved(p) > i128::from(length))
        && out.last().is_none_or(|last| last.tick < length)
    {
        out.push(edge(i128::from(length)));
    }
    ClipLevel::new(out)
}

/// The line of a clip `length` ticks long whose audio now plays backwards: what was at the
/// end is at the start.
pub(crate) fn level_mirrored(level: &ClipLevel, length: u64) -> ClipLevel {
    let points = level.points();
    ClipLevel::new(
        (points.iter().rev())
            .map(|p| LevelPoint {
                tick: length.saturating_sub(p.tick),
                gain: p.gain,
            })
            .collect(),
    )
}

/// The line of the one clip that `clips` become (a recording went over them): it starts at
/// `start`. A clip without a line is 0 dB from its start to its end. None when none of them
/// has a line.
pub(crate) fn level_joined(clips: &[Arc<Clip>], start: u64) -> ClipLevel {
    if clips.iter().all(|c| c.level.is_empty()) {
        return ClipLevel::NONE;
    }
    let flat = |c: &Clip| {
        [
            LevelPoint {
                tick: 0,
                gain: ClipGain::UNITY,
            },
            LevelPoint {
                tick: c.end - c.start,
                gain: ClipGain::UNITY,
            },
        ]
    };
    let mut out: Vec<LevelPoint> = Vec::new();
    for c in clips {
        let own = flat(c);
        let points = match c.level.is_empty() {
            true => &own[..],
            false => c.level.points(),
        };
        let base = c.start.saturating_sub(start);
        for p in points {
            let tick = base + p.tick;
            if out.last().is_none_or(|last| last.tick < tick) {
                out.push(LevelPoint { tick, gain: p.gain });
            }
        }
    }
    ClipLevel::new(out)
}

fn with_level(doc: &Doc, (ti, ci): (usize, usize), level: ClipLevel, step: StepKind) -> Edit {
    let track = &doc.tracks[ti];
    let mut clips = track.clips.clone();
    clips[ci] = Arc::new(Clip {
        level,
        ..Clip::clone(&clips[ci])
    });
    Edit {
        doc: with_track(
            doc,
            ti,
            Track {
                clips,
                ..Track::clone(track)
            },
        ),
        step,
    }
}

/// The vocal clip `clip`: its place and its length. `WrongKind` for a keys clip.
fn vocal_clip(doc: &Doc, clip: ClipId) -> Result<((usize, usize), u64), EditError> {
    let (ti, ci) = clip_index(doc, clip)?;
    let c = &doc.tracks[ti].clips[ci];
    if c.is_keys() {
        return Err(EditError::WrongKind);
    }
    Ok(((ti, ci), c.end - c.start))
}

/// A point put on the line of `clip` at `tick` (from the clip's start; put inside it). On a
/// clip with no line, the line also gets a point at each end at 0 dB, so the point raises or
/// lowers only around itself. A point at the tick of one there takes its place. Returns the
/// edit and the point's index. `Unchanged` when the line has that point already.
pub fn add_level_point(
    doc: &Doc,
    clip: ClipId,
    tick: u64,
    gain: ClipGain,
) -> Result<(Edit, usize), EditError> {
    let (at, length) = vocal_clip(doc, clip)?;
    let c = &doc.tracks[at.0].clips[at.1];
    let tick = tick.min(length);
    let mut points = c.level.points().to_vec();
    if points.is_empty() {
        points = vec![LevelPoint {
            tick: 0,
            gain: ClipGain::UNITY,
        }];
        if length > 0 {
            points.push(LevelPoint {
                tick: length,
                gain: ClipGain::UNITY,
            });
        }
    }
    let point = LevelPoint { tick, gain };
    let index = match points.binary_search_by_key(&tick, |p| p.tick) {
        Ok(i) => {
            points[i] = point;
            i
        }
        Err(i) => {
            points.insert(i, point);
            i
        }
    };
    if points.len() > LEVEL_POINTS_MOST {
        return Err(EditError::Unchanged);
    }
    if points == c.level.points() {
        return Err(EditError::Unchanged);
    }
    let edit = with_level(
        doc,
        at,
        ClipLevel::new(points),
        StepKind::AddLevelPoint { clip },
    );
    Ok((edit, index))
}

/// The point `index` of the line of `clip` dragged to `tick` and `gain`. The tick stays
/// between the points beside it (a tick apart at least) and inside the clip. `NoSuchPoint`
/// for a point the line does not have; `Unchanged` when it stays where it is.
pub fn move_level_point(
    doc: &Doc,
    clip: ClipId,
    index: usize,
    tick: u64,
    gain: ClipGain,
) -> Result<Edit, EditError> {
    let (at, length) = vocal_clip(doc, clip)?;
    let c = &doc.tracks[at.0].clips[at.1];
    let mut points = c.level.points().to_vec();
    if index >= points.len() {
        return Err(EditError::NoSuchPoint);
    }
    let low = index.checked_sub(1).map_or(0, |i| points[i].tick + 1);
    let high = points.get(index + 1).map_or(length, |p| p.tick - 1);
    let point = LevelPoint {
        tick: tick.clamp(low, high.max(low)),
        gain,
    };
    if points[index] == point {
        return Err(EditError::Unchanged);
    }
    points[index] = point;
    Ok(with_level(
        doc,
        at,
        ClipLevel::new(points),
        StepKind::MoveLevelPoint { clip },
    ))
}

/// The point `index` of the line of `clip` taken away; the last one takes the line with it.
pub fn delete_level_point(doc: &Doc, clip: ClipId, index: usize) -> Result<Edit, EditError> {
    let (at, _) = vocal_clip(doc, clip)?;
    let c = &doc.tracks[at.0].clips[at.1];
    let mut points = c.level.points().to_vec();
    if index >= points.len() {
        return Err(EditError::NoSuchPoint);
    }
    points.remove(index);
    Ok(with_level(
        doc,
        at,
        ClipLevel::new(points),
        StepKind::DeleteLevelPoint { clip },
    ))
}

/// 「線を消す」: the clip's volume line goes. `Unchanged` for a clip without one.
pub fn clear_level(doc: &Doc, clip: ClipId) -> Result<Edit, EditError> {
    let (at, _) = vocal_clip(doc, clip)?;
    if doc.tracks[at.0].clips[at.1].level.is_empty() {
        return Err(EditError::Unchanged);
    }
    Ok(with_level(
        doc,
        at,
        ClipLevel::NONE,
        StepKind::ClearLevel { clip },
    ))
}

/// 「大きさをそろえる」: the clip's line becomes `points`, when the clip still starts at
/// `start` and ends at `end` (what the points were laid out for). `Unchanged` for points
/// that are no line of the clip or the line it has.
pub fn even_level(
    doc: &Doc,
    clip: ClipId,
    (start, end): (u64, u64),
    points: Vec<LevelPoint>,
) -> Result<Edit, EditError> {
    let (at, length) = vocal_clip(doc, clip)?;
    let c = &doc.tracks[at.0].clips[at.1];
    if (c.start, c.end) != (start, end)
        || points.is_empty()
        || !level_is_valid(&points, length)
        || points == c.level.points()
    {
        return Err(EditError::Unchanged);
    }
    Ok(with_level(
        doc,
        at,
        ClipLevel::new(points),
        StepKind::EvenLevel { clip },
    ))
}

#[cfg(test)]
mod tests;
