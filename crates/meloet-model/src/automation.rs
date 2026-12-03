//! Automation (docs/architecture.md 21-5, 21-9): the lanes of a track, their points, and the
//! steps on them.
//!
//! A value is the place of the knob a person sees, 0.0..=1.0. Between two points the line
//! goes over ticks as the curve of the first of them says, straight when it has none
//! ([`Curve`]); in a lane with `step` the value stays at the point before. Before the
//! first point it is the first point's value, after the last the last's. A lane with no point
//! moves nothing: what sounds is the value the hand put, as for a lane that rests.
//!
//! A lane whose points change gets a new `LaneId` from `Doc::next_id`, as a take does: a
//! command aimed at the points as they were finds no lane.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::chunked::ChunkedVec;
use crate::edit::{Edit, EditError, Ids, MAX_TICK, track_index};
use crate::effects::ParamShape;
use crate::history::StepKind;
use crate::mixer::{Bus, Gain, InsertId};
use crate::song::{Doc, Track};
use crate::tempo_map::TempoMap;
use crate::{InstrumentRef, TickRange, TrackId};

/// Where a lane lives: on a track, or on the master, which has one of its volume only. The
/// returns have no lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LaneHome {
    Track(TrackId),
    Master,
}

impl From<TrackId> for LaneHome {
    fn from(track: TrackId) -> LaneHome {
        LaneHome::Track(track)
    }
}

impl LaneHome {
    pub fn track(self) -> Option<TrackId> {
        match self {
            LaneHome::Track(track) => Some(track),
            LaneHome::Master => None,
        }
    }
}

/// What a lane moves. The master's lane moves its fader ([`AutoTarget::Volume`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AutoTarget {
    /// The fader.
    Volume,
    Pan,
    Send(Bus),
    Mute,
    /// A parameter of the plugin that is the track's instrument, by the plugin's own number.
    Instrument {
        param: u32,
    },
    /// A parameter of what sits in an insert slot of the track: its place in the table for an
    /// effect that comes with meloet, the plugin's own number for a plugin.
    Insert {
        insert: InsertId,
        param: u32,
    },
}

/// Names the points of a lane as they are; a new one whenever they change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LaneId(pub u32);

pub mod curve;
mod shape;

pub use curve::{Curve, CurveKind};
pub use shape::{SHAPE_RATE_MIN, SHAPE_TURNS_MAX, Shape, insert_shape, scale_points};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoPoint {
    pub tick: u64,
    /// 0.0..=1.0.
    pub value: f32,
    /// How the line goes from here to the next point. It says nothing on the last point and
    /// where the two values are the same; a lane with `step` has none.
    pub curve: Curve,
}

impl AutoPoint {
    /// A point the line leaves straight.
    pub fn new(tick: u64, value: f32) -> AutoPoint {
        AutoPoint {
            tick,
            value,
            curve: Curve::LINE,
        }
    }
}

/// A value in a lane is never NaN (`clamp_value`, `Doc::check_lanes`), so a point equals itself.
impl Eq for AutoPoint {}

impl Hash for AutoPoint {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.tick.hash(state);
        // 0.0 and -0.0 are equal and must hash alike.
        (self.value + 0.0).to_bits().hash(state);
        self.curve.hash(state);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    pub id: LaneId,
    pub target: AutoTarget,
    /// The value stays at the point before (a stepped value, a switch, the mute).
    pub step: bool,
    /// In the order of tick, each tick once. A jump is two points a tick apart. A lane made
    /// from another shares the chunks that did not change (docs/architecture.md 16, 21-5).
    pub points: ChunkedVec<AutoPoint>,
    /// 「休み」 (spec 3, 17-A): the lane moves nothing; the value is where the hand put it.
    pub resting: bool,
}

/// How far, as a place of the knob, a written line may stray from the points left out of it
/// (docs/architecture.md 21-9; to be settled by measuring).
pub const THIN_TOLERANCE: f32 = 0.005;

impl Lane {
    /// The value of the line at `tick`; `None` with no points.
    pub fn value_at(&self, tick: u64) -> Option<f32> {
        let first = self.points.first()?;
        let i = self.points.partition_point(|p| p.tick <= tick);
        if i == 0 {
            return Some(first.value);
        }
        Some(between(
            self.points[i - 1],
            self.points.get(i).copied(),
            self.step,
            tick,
        ))
    }

    /// Whether the lane moves its target: it does not rest and has points.
    pub fn moves(&self) -> bool {
        !self.resting && !self.points.is_empty()
    }
}

pub(crate) fn line_at(points: &[AutoPoint], step: bool, tick: u64) -> Option<f32> {
    let first = points.first()?;
    let i = points.partition_point(|p| p.tick <= tick);
    if i == 0 {
        return Some(first.value);
    }
    Some(between(points[i - 1], points.get(i).copied(), step, tick))
}

/// The value at `tick` of the line from `a` to `b`, at `a` or after it.
pub(crate) fn on_line(a: AutoPoint, b: AutoPoint, tick: u64) -> f32 {
    between(a, Some(b), false, tick)
}

/// The share of the way from the tick `a` to `b` done at `tick`.
pub(super) fn share(a: u64, b: u64, tick: u64) -> f64 {
    (tick - a) as f64 / (b - a) as f64
}

/// The line's value at `tick`, at or after the point `a` and before the next one `b`.
fn between(a: AutoPoint, b: Option<AutoPoint>, step: bool, tick: u64) -> f32 {
    match b {
        Some(b) if !step && a.tick != tick => {
            let f = a.curve.shape(share(a.tick, b.tick, tick));
            (f64::from(a.value) + f * f64::from(b.value - a.value)) as f32
        }
        _ => a.value,
    }
}

/// Puts a point on the line at `tick` where there is none, and gives its place. The line
/// stays as it is: a bend is cut into its two pieces, and an S first gets a point in its
/// middle, where its two bends meet. Where the line is flat the new point takes the curve
/// of the one before, and that one keeps its own. `points` is not empty.
pub(crate) fn cut_line(points: &mut Vec<AutoPoint>, step: bool, tick: u64) -> usize {
    let at = match points.binary_search_by_key(&tick, |p| p.tick) {
        Ok(at) => return at,
        Err(at) => at,
    };
    let value = line_at(points, step, tick).expect("the lane has points");
    let before = at.checked_sub(1).map(|i| points[i]);
    let ends = before.and_then(|a| Some((a, *points.get(at)?)));
    let Some((a, b)) = ends.filter(|(a, b)| !step && !a.curve.is_line() && a.value != b.value)
    else {
        let curve = match before {
            Some(a) if !step => a.curve,
            _ => Curve::LINE,
        };
        points.insert(at, AutoPoint { tick, value, curve });
        return at;
    };
    let middle = a.tick + (b.tick - a.tick) / 2;
    if a.curve.kind() == CurveKind::S && middle != tick {
        split(points, at - 1, middle, on_line(a, b, middle));
        // Each half is a bend now.
        return cut_line(points, step, tick);
    }
    split(points, at - 1, tick, value);
    at
}

/// A point at `tick` with `value` between the point at `i` and the next one, each of the
/// two pieces with its part of the curve.
fn split(points: &mut Vec<AutoPoint>, i: usize, tick: u64, value: f32) {
    let (a, b) = (points[i], points[i + 1]);
    let x = share(a.tick, b.tick, tick);
    points[i].curve = a.curve.piece(0.0, x);
    let curve = a.curve.piece(x, 1.0);
    points.insert(i + 1, AutoPoint { tick, value, curve });
}

impl Track {
    pub fn lane(&self, target: AutoTarget) -> Option<&Arc<Lane>> {
        self.automation.iter().find(|l| l.target == target)
    }

    /// Whether the track has what `target` moves: a plugin as its instrument, a knob its
    /// sound that comes with meloet uses (a vocal track has neither), an insert of that id
    /// (and for an effect of meloet, a parameter of that place in its table).
    pub fn has_target(&self, target: AutoTarget) -> bool {
        match target {
            AutoTarget::Volume | AutoTarget::Pan | AutoTarget::Send(_) | AutoTarget::Mute => true,
            AutoTarget::Instrument { .. } if self.kind.is_vocal() => false,
            AutoTarget::Instrument { param } => match &self.instrument {
                InstrumentRef::Plugin(_) => true,
                other => crate::knobs::SoundKnob::from_index(param)
                    .is_some_and(|knob| crate::knobs::knob_usable(other, knob)),
            },
            AutoTarget::Insert { insert, param } => {
                let held = self.channel.inserts.iter().flatten();
                held.filter(|i| i.id == insert).any(|i| match i.kind() {
                    Some(kind) => kind.param(param).is_some(),
                    None => true,
                })
            }
        }
    }
}

/// Lets go of the lanes whose target the track does not have any more.
pub(crate) fn drop_orphan_lanes(track: &mut Track) {
    if track.automation.iter().any(|l| !track.has_target(l.target)) {
        let lanes = std::mem::take(&mut track.automation);
        track.automation = lanes
            .into_iter()
            .filter(|l| track.has_target(l.target))
            .collect();
    }
}

impl Doc {
    /// The lane whose points are `id` now, and where it lives.
    pub fn lane(&self, id: LaneId) -> Option<(LaneHome, &Arc<Lane>)> {
        let of_tracks = (self.tracks.iter()).flat_map(|t| {
            let home = LaneHome::Track(t.id);
            t.automation.iter().map(move |l| (home, l))
        });
        let of_master = self.master_lanes.iter().map(|l| (LaneHome::Master, l));
        of_tracks.chain(of_master).find(|(_, l)| l.id == id)
    }

    /// The lanes of `home`; `None` for a track that is not there.
    pub fn lanes(&self, home: LaneHome) -> Option<&[Arc<Lane>]> {
        match home {
            LaneHome::Track(track) => self.track(track).map(|t| &t.automation[..]),
            LaneHome::Master => Some(&self.master_lanes),
        }
    }

    pub fn lane_of(&self, home: LaneHome, target: AutoTarget) -> Option<&Arc<Lane>> {
        self.lanes(home)?.iter().find(|l| l.target == target)
    }

    /// Whether `home` has what `target` moves ([`Track::has_target`]; the master: its
    /// volume).
    pub fn has_lane_target(&self, home: LaneHome, target: AutoTarget) -> bool {
        match home {
            LaneHome::Track(track) => {
                let sent = !matches!(target, AutoTarget::Send(bus) if !self.returns.has(bus));
                sent && self.track(track).is_some_and(|t| t.has_target(target))
            }
            LaneHome::Master => target == AutoTarget::Volume,
        }
    }

    /// What every `Doc` keeps of its lanes: each has its target, a track and the master have
    /// one lane for a target, the points are in order with each tick once and their values
    /// in 0..=1, and every lane id is below `next_id` and once in the song.
    pub fn check_lanes(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        let homes = (self.tracks.iter())
            .map(|t| (LaneHome::Track(t.id), &t.automation))
            .chain([(LaneHome::Master, &self.master_lanes)]);
        for (home, lanes) in homes {
            for (i, l) in lanes.iter().enumerate() {
                if !self.has_lane_target(home, l.target) {
                    return Err(format!("{home:?}: lane {:?} has no target", l.target));
                }
                if lanes[..i].iter().any(|o| o.target == l.target) {
                    return Err(format!("{home:?}: two lanes for {:?}", l.target));
                }
                if l.id.0 >= self.next_id || !ids.insert(l.id) {
                    return Err(format!("lane id {} given twice", l.id.0));
                }
                let ordered =
                    (l.points.iter().zip(l.points.iter().skip(1))).all(|(a, b)| a.tick < b.tick);
                let values = (l.points.iter()).all(|p| (0.0..=1.0).contains(&p.value));
                if !ordered || !values || l.points.last().is_some_and(|p| p.tick > MAX_TICK) {
                    return Err(format!("lane {}: points out of order or range", l.id.0));
                }
                if l.step && l.points.iter().any(|p| !p.curve.is_line()) {
                    return Err(format!("lane {}: a curve in a lane of steps", l.id.0));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn clamp_value(value: f32) -> Option<f32> {
    (!value.is_nan()).then(|| value.clamp(0.0, 1.0))
}

/// How many values the points of `lane` take, as far as the song knows: the mute and a
/// switch of meloet's own effects 2, a stepped parameter of them its steps. `None` for a
/// lane that takes any value, and for a parameter of a plugin, whose steps only the caller
/// may know ([`put_on_steps`]).
pub fn step_count(doc: &Doc, home: LaneHome, lane: &Lane) -> Option<u32> {
    if !lane.step {
        return None;
    }
    match lane.target {
        AutoTarget::Mute => Some(2),
        AutoTarget::Insert { insert, param } => {
            let t = doc.track(home.track()?)?;
            let held = t
                .channel
                .inserts
                .iter()
                .flatten()
                .find(|i| i.id == insert)?;
            match held.kind()?.param(param)?.shape {
                ParamShape::Continuous => None,
                ParamShape::Steps(names) => u32::try_from(names.len()).ok(),
                ParamShape::Switch => Some(2),
            }
        }
        _ => None,
    }
}

/// The nearest of `steps` values spread evenly over 0..=1: step n is n / (steps − 1), the
/// later one from the middle between two (docs/architecture.md 21-5). With fewer than two
/// steps, and for what is not a number, the value as it is.
pub fn on_step(value: f32, steps: u32) -> f32 {
    if steps < 2 || value.is_nan() {
        return value;
    }
    let last = f64::from(steps - 1);
    ((f64::from(value).clamp(0.0, 1.0) * last).round() / last) as f32
}

/// A value a point is given, on a step where the lane has `steps` of them.
pub(super) fn fit(steps: Option<u32>, value: f32) -> f32 {
    steps.map_or(value, |n| on_step(value, n))
}

/// `edit` with the points at `places` of its lane `lane` on the nearest of `steps` values:
/// for a parameter of a plugin, whose steps the song does not know. `before`: the song the
/// edit was made from; `Unchanged` when its lane had these points already. Returns the id
/// the lane has now.
pub fn put_on_steps(
    before: &Doc,
    edit: Edit,
    lane: LaneId,
    places: &[usize],
    steps: u32,
) -> Result<(Edit, LaneId), EditError> {
    let (home, li) = find(&edit.doc, lane)?;
    let l = lane_at(&edit.doc, home, li);
    let mut points = l.points.to_vec();
    for &i in places {
        if let Some(p) = points.get_mut(i) {
            p.value = on_step(p.value, steps);
        }
    }
    if (before.lane_of(home, l.target)).is_some_and(|was| was.points == points) {
        return Err(EditError::Unchanged);
    }
    match with_points(&edit.doc, home, li, points) {
        Ok((doc, id)) => Ok((Edit { doc, ..edit }, id)),
        Err(EditError::Unchanged) => Ok((edit, lane)),
        Err(e) => Err(e),
    }
}

/// The lanes of `home` in a copy of `doc`, ready to change. `home` is there.
fn lanes_mut(doc: &mut Doc, home: LaneHome) -> &mut Vec<Arc<Lane>> {
    match home {
        LaneHome::Track(track) => {
            let ti = (doc.tracks.iter().position(|t| t.id == track)).expect("the lane's track");
            &mut Arc::make_mut(&mut doc.tracks[ti]).automation
        }
        LaneHome::Master => &mut doc.master_lanes,
    }
}

/// The lane at `li` of `home`, which is there.
pub(super) fn lane_at(doc: &Doc, home: LaneHome, li: usize) -> &Arc<Lane> {
    &doc.lanes(home).expect("the lane's home")[li]
}

/// A copy of `doc` whose lane at `li` of `home` has `points` and a new id. The new lane
/// shares with the old one the chunks of points that are the same in both.
pub(super) fn with_points(
    doc: &Doc,
    home: LaneHome,
    li: usize,
    points: Vec<AutoPoint>,
) -> Result<(Doc, LaneId), EditError> {
    let mut ids = Ids(doc.next_id);
    let id = LaneId(ids.next()?);
    let mut new = doc.clone();
    new.next_id = ids.0;
    let lanes = lanes_mut(&mut new, home);
    let mut lane = Lane::clone(&lanes[li]);
    if lane.points == points {
        return Err(EditError::Unchanged);
    }
    lane.points = ChunkedVec::sharing(&points, &lane.points);
    lane.id = id;
    lanes[li] = Arc::new(lane);
    Ok((new, id))
}

pub(super) fn find(doc: &Doc, lane: LaneId) -> Result<(LaneHome, usize), EditError> {
    let (home, _) = doc.lane(lane).ok_or(EditError::NoSuchPoint)?;
    let lanes = doc.lanes(home).expect("the lane's home");
    let li = (lanes.iter().position(|l| l.id == lane)).expect("the lane is there");
    Ok((home, li))
}

fn find_target(doc: &Doc, home: LaneHome, target: AutoTarget) -> Result<usize, EditError> {
    if let LaneHome::Track(track) = home {
        track_index(doc, track)?;
    }
    let lanes = doc.lanes(home).expect("the home is there");
    (lanes.iter().position(|l| l.target == target)).ok_or(EditError::NoSuchPoint)
}

/// A new lane with no points, after the others. `NoSuchInsert` when `home` does not have
/// `target`, `Unchanged` when it has a lane for it.
pub fn add_lane(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
    step: bool,
) -> Result<(Edit, LaneId), EditError> {
    let home = home.into();
    if let LaneHome::Track(track) = home {
        track_index(doc, track)?;
    }
    if !doc.has_lane_target(home, target) {
        return Err(EditError::NoSuchInsert);
    }
    if doc.lane_of(home, target).is_some() {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = LaneId(ids.next()?);
    let mut new = doc.clone();
    new.next_id = ids.0;
    lanes_mut(&mut new, home).push(Arc::new(Lane {
        id,
        target,
        step,
        points: ChunkedVec::default(),
        resting: false,
    }));
    Ok((
        Edit {
            doc: new,
            step: StepKind::AddLane { home, target },
        },
        id,
    ))
}

/// 「帯を消す」: the lane goes with its points.
pub fn delete_lane(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
) -> Result<Edit, EditError> {
    let home = home.into();
    let li = find_target(doc, home, target)?;
    let mut new = doc.clone();
    lanes_mut(&mut new, home).remove(li);
    Ok(Edit {
        doc: new,
        step: StepKind::DeleteLane { home, target },
    })
}

/// A point at `tick` (past `MAX_TICK` is `MAX_TICK`). `value`: without it, or not a number,
/// the line's value there, or `flat` on a lane with no points (nothing happens when that
/// is not a number either). A point at that tick takes the value. A curve the point lands
/// on is cut in two at it ([`cut_line`]). Returns the lane's new id and the point's place.
pub fn add_point(
    doc: &Doc,
    lane: LaneId,
    tick: u64,
    value: Option<f32>,
    flat: f32,
) -> Result<(Edit, LaneId, usize), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    let tick = tick.min(MAX_TICK);
    let value = (value.and_then(clamp_value))
        .or_else(|| l.value_at(tick))
        .or_else(|| clamp_value(flat))
        .ok_or(EditError::Unchanged)?;
    let value = fit(step_count(doc, home, l), value);
    let mut points = l.points.to_vec();
    let at = match points.is_empty() {
        true => {
            points.push(AutoPoint::new(tick, value));
            0
        }
        false => cut_line(&mut points, l.step, tick),
    };
    points[at].value = value;
    let target = l.target;
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::AddAutoPoint { home, target },
        },
        id,
        at,
    ))
}

/// The places of `picked` among `len` points, in order, each once; `NoSuchPoint` for one that is not
/// there, `Unchanged` for none.
pub(super) fn picked_places(len: usize, picked: &[usize]) -> Result<Vec<usize>, EditError> {
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() {
        return Err(EditError::Unchanged);
    }
    if picked.last().is_some_and(|&i| i >= len) {
        return Err(EditError::NoSuchPoint);
    }
    Ok(picked)
}

/// One drag of points: each goes `d_tick` along and `d_value` up, the group stopping
/// together at the song's start, at `MAX_TICK`, and at 0 and 1. A point not dragged that has
/// the tick of a dragged one afterwards is gone. Returns the lane's new id and the places of
/// the moved points.
pub fn move_points(
    doc: &Doc,
    lane: LaneId,
    picked: &[usize],
    d_tick: i64,
    d_value: f32,
) -> Result<(Edit, LaneId, Vec<usize>), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    let picked = picked_places(l.points.len(), picked)?;
    let moved = || picked.iter().map(|&i| l.points[i]);
    let (first, last) = (
        l.points[picked[0]].tick,
        l.points[picked[picked.len() - 1]].tick,
    );
    let d_tick = d_tick.clamp(-(first as i64), (MAX_TICK - last) as i64);
    let low = moved().map(|p| p.value).fold(1.0f32, f32::min);
    let high = moved().map(|p| p.value).fold(0.0f32, f32::max);
    let d_value = if d_value.is_nan() {
        0.0
    } else {
        d_value.clamp(-low, 1.0 - high)
    };
    if d_tick == 0 && d_value == 0.0 {
        return Err(EditError::Unchanged);
    }
    let steps = step_count(doc, home, l);
    let shifted: Vec<AutoPoint> = moved()
        .map(|p| AutoPoint {
            tick: p.tick.saturating_add_signed(d_tick),
            value: fit(steps, (p.value + d_value).clamp(0.0, 1.0)),
            curve: p.curve,
        })
        .collect();
    let mut points: Vec<(AutoPoint, bool)> = (l.points.iter().enumerate())
        .filter(|(i, p)| {
            picked.binary_search(i).is_err() && !shifted.iter().any(|s| s.tick == p.tick)
        })
        .map(|(_, p)| (*p, false))
        .chain(shifted.iter().map(|p| (*p, true)))
        .collect();
    points.sort_by_key(|(p, _)| p.tick);
    let places = (points.iter().enumerate())
        .filter(|(_, (_, m))| *m)
        .map(|(i, _)| i)
        .collect();
    let (target, count) = (l.target, picked.len());
    let points = points.into_iter().map(|(p, _)| p).collect();
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::MoveAutoPoints {
                home,
                target,
                count,
            },
        },
        id,
        places,
    ))
}

/// Two presses on a point, Delete with points selected.
pub fn delete_points(
    doc: &Doc,
    lane: LaneId,
    picked: &[usize],
) -> Result<(Edit, LaneId), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    let picked = picked_places(l.points.len(), picked)?;
    let points = (l.points.iter().enumerate())
        .filter(|(i, _)| picked.binary_search(i).is_err())
        .map(|(_, p)| *p)
        .collect();
    let (target, count) = (l.target, picked.len());
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::DeleteAutoPoints {
                home,
                target,
                count,
            },
        },
        id,
    ))
}

/// The line from the point at `point` to the next one goes as `curve` says (a drag of its
/// middle, a choice in the list). `NoSuchPoint` for the last point, which no line leaves,
/// `BadCurve` on a lane of steps.
pub fn set_curve(
    doc: &Doc,
    lane: LaneId,
    point: usize,
    curve: Curve,
) -> Result<(Edit, LaneId), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    if point + 1 >= l.points.len() {
        return Err(EditError::NoSuchPoint);
    }
    if l.step {
        return Err(EditError::BadCurve);
    }
    let mut points = l.points.to_vec();
    points[point].curve = curve;
    let target = l.target;
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::SetAutoCurve { home, target },
        },
        id,
    ))
}

/// Leaves out what the line needs not: on a stepped lane every point whose value is the one
/// before's; on any other, by Ramer–Douglas–Peucker over the value, the points within
/// `tolerance` of the straight line between the ones kept. The first and the last stay.
/// The points are ones as written, which the line leaves straight.
pub fn thin(points: &[AutoPoint], step: bool, tolerance: f32) -> Vec<AutoPoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    if step {
        let mut kept: Vec<AutoPoint> = Vec::with_capacity(points.len());
        for p in points {
            if kept.last().is_none_or(|k| k.value != p.value) {
                kept.push(*p);
            }
        }
        if kept.last() != points.last() {
            kept.push(points[points.len() - 1]);
        }
        return kept;
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut spans = vec![(0, points.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        if b <= a + 1 {
            continue;
        }
        let from = AutoPoint::new(points[a].tick, points[a].value);
        let (far, gap) = (a + 1..b)
            .map(|i| {
                (
                    i,
                    (points[i].value - on_line(from, points[b], points[i].tick)).abs(),
                )
            })
            .fold((a, -1.0f32), |best, x| if x.1 > best.1 { x } else { best });
        if gap > tolerance {
            keep[far] = true;
            spans.push((a, far));
            spans.push((far, b));
        }
    }
    (points.iter().zip(keep))
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// Puts what one pass wrote into `points`: the points from a tick before the first written to
/// a tick after the last go, the written ones come in, and the two ticks around them get the
/// line's value as it was, so that the line goes back to it. `flat`: the value of a lane
/// with no points.
pub(super) fn write_pass(points: &mut Vec<AutoPoint>, pass: &[AutoPoint], step: bool, flat: f32) {
    let (Some(first), Some(last)) = (pass.first(), pass.last()) else {
        return;
    };
    if points.is_empty() {
        // A flat line at the hand's value, which the two ticks around the pass go back to.
        points.push(AutoPoint::new(first.tick, flat));
    }
    if last.tick < MAX_TICK {
        cut_line(points, step, last.tick + 1);
    }
    if let Some(before) = first.tick.checked_sub(1) {
        let at = cut_line(points, step, before);
        // The next point is the first one written, a tick on. Only now: the cut after the
        // pass read the line that left this point.
        points[at].curve = Curve::LINE;
    }
    let head = points.partition_point(|p| p.tick < first.tick);
    let tail = points.partition_point(|p| p.tick <= last.tick);
    points.splice(head..tail, pass.iter().copied());
}

/// The points of one pass as written: in the order of tick, each tick once (the later value
/// wins), inside the song and 0..=1, on a step where the lane has `steps` of them, thinned.
fn written(pass: &[AutoPoint], step: bool, steps: Option<u32>) -> Vec<AutoPoint> {
    let mut sorted: Vec<AutoPoint> = (pass.iter())
        .filter_map(|p| {
            let value = fit(steps, clamp_value(p.value)?);
            Some(AutoPoint::new(p.tick.min(MAX_TICK), value))
        })
        .collect();
    sorted.sort_by_key(|p| p.tick);
    let mut once: Vec<AutoPoint> = Vec::with_capacity(sorted.len());
    for p in sorted {
        match once.last_mut() {
            Some(last) if last.tick == p.tick => *last = p,
            _ => once.push(p),
        }
    }
    thin(&once, step, THIN_TOLERANCE)
}

/// 「● 書く」: what one press wrote, until it was let go or the song stopped (spec 3, 16-B;
/// docs/architecture.md 21-9). `passes`: the points written in each pass of a loop, the
/// oldest first; a later pass wins where they meet. `flat`: the value of a lane with no
/// points, where the hand put it; when the lane needs it and it is not a number, nothing
/// happens.
pub fn write(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
    passes: &[Vec<AutoPoint>],
    flat: f32,
) -> Result<(Edit, LaneId), EditError> {
    let home = home.into();
    let li = find_target(doc, home, target)?;
    let l = lane_at(doc, home, li);
    let flat = match clamp_value(flat) {
        Some(flat) => flat,
        None if l.points.is_empty() => return Err(EditError::Unchanged),
        // Not looked at: the line has a value everywhere.
        None => 0.0,
    };
    let steps = step_count(doc, home, l);
    let flat = fit(steps, flat);
    let mut points = l.points.to_vec();
    for pass in passes {
        write_pass(&mut points, &written(pass, l.step, steps), l.step, flat);
    }
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::WriteAutomation { home, target },
        },
        id,
    ))
}

/// 「● 書く」 and a press that has no "while held" (the mute, a switch): one point at `tick`,
/// which the line keeps to the next point.
pub fn write_press(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
    tick: u64,
    value: f32,
) -> Result<(Edit, LaneId), EditError> {
    let home = home.into();
    let li = find_target(doc, home, target)?;
    let l = lane_at(doc, home, li);
    let value = clamp_value(value).ok_or(EditError::Unchanged)?;
    let point = AutoPoint::new(tick.min(MAX_TICK), fit(step_count(doc, home, l), value));
    let mut points = l.points.to_vec();
    match points.binary_search_by_key(&point.tick, |p| p.tick) {
        Ok(at) => points[at].value = point.value,
        Err(at) => points.insert(at, point),
    }
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::WriteAutomation { home, target },
        },
        id,
    ))
}

/// Points put into the lane of `target` as they are, in one step (the AI link writes them).
/// One at the tick of a point there takes its place, curve and all; ticks past
/// [`MAX_TICK`] are `MAX_TICK`. `Unchanged` for a value that is not a number, `BadCurve` for
/// a curve on a lane of steps.
pub fn put_points(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
    put: &[AutoPoint],
) -> Result<(Edit, LaneId), EditError> {
    let home = home.into();
    let li = find_target(doc, home, target)?;
    let l = lane_at(doc, home, li);
    let steps = step_count(doc, home, l);
    let mut points = l.points.to_vec();
    for p in put {
        if l.step && !p.curve.is_line() {
            return Err(EditError::BadCurve);
        }
        let point = AutoPoint {
            tick: p.tick.min(MAX_TICK),
            value: fit(steps, clamp_value(p.value).ok_or(EditError::Unchanged)?),
            curve: p.curve,
        };
        match points.binary_search_by_key(&point.tick, |p| p.tick) {
            Ok(at) => points[at] = point,
            Err(at) => points.insert(at, point),
        }
    }
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::WriteAutomation { home, target },
        },
        id,
    ))
}

/// The volume lane of the track at `ti` with every point `db` lower
/// ([`crate::mixer::Gain::lowered_place`]). `Unchanged` when no point moves.
pub(crate) fn lower_volume_points(doc: &Doc, ti: usize, db: f64) -> Result<Doc, EditError> {
    let home = LaneHome::Track(doc.tracks[ti].id);
    let li = find_target(doc, home, AutoTarget::Volume)?;
    let points = (lane_at(doc, home, li).points.iter())
        .map(|p| AutoPoint {
            value: Gain::lowered_place(p.value, db),
            ..*p
        })
        .collect();
    with_points(doc, home, li, points).map(|(new, _)| new)
}

/// Puts the lane of `target` to rest, or back to moving its target. Returns whether it
/// changed; nothing for a home or lane that is not there.
pub fn set_resting(
    doc: &mut Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
    resting: bool,
) -> bool {
    let home = home.into();
    let Ok(li) = find_target(doc, home, target) else {
        return false;
    };
    if lane_at(doc, home, li).resting == resting {
        return false;
    }
    Arc::make_mut(&mut lanes_mut(doc, home)[li]).resting = resting;
    true
}

/// The lane rests and no value is set with it (a parameter moved in the plugin's own
/// window). `Unchanged` when it rests already.
pub fn rest_lane(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
) -> Result<Edit, EditError> {
    let home = home.into();
    resting_step(doc, home, target, true, StepKind::RestLane { home, target })
}

/// 「もどす」.
pub fn restore_lane(
    doc: &Doc,
    home: impl Into<LaneHome>,
    target: AutoTarget,
) -> Result<Edit, EditError> {
    let home = home.into();
    resting_step(
        doc,
        home,
        target,
        false,
        StepKind::RestoreLane { home, target },
    )
}

fn resting_step(
    doc: &Doc,
    home: LaneHome,
    target: AutoTarget,
    resting: bool,
    step: StepKind,
) -> Result<Edit, EditError> {
    find_target(doc, home, target)?;
    let mut new = doc.clone();
    if !set_resting(&mut new, home, target, resting) {
        return Err(EditError::Unchanged);
    }
    Ok(Edit { doc: new, step })
}

/// 「フェードアウトをつける」: the master's volume goes in a straight line
/// down to the bottom at the end of the last clip ([`crate::sections::last_clip_end`],
/// where the export's 「曲ぜんぶ」 ends), over the length of the `bars` bars before the bar
/// that end is in (from the song's head when the song is shorter). Points before the
/// start stay, points from the start on go, a lane that rests moves again, and a master
/// without a lane gets one. The start's value: where the hand put the fader, or on a lane
/// that moves the fader the lane's value there, or after the head of a fade-out that is
/// there ([`old_fade`]) the value at that head, the one from before that fade, so that a
/// shorter fade is shorter. That fade's end goes too when it lies before the start (the
/// song grew after it): the new fade takes its place. `NoTakes` in a song with no clip,
/// `Unchanged` for no bars or a fade that is there.
pub fn add_fade_out(doc: &Doc, bars: u32) -> Result<Edit, EditError> {
    const HOME: LaneHome = LaneHome::Master;
    let map = TempoMap::new(&doc.timeline);
    let end = crate::sections::last_clip_end(doc);
    if end == 0 {
        return Err(EditError::NoTakes);
    }
    if end > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    let bar = map.meter_at(end).bar;
    let start = match bar.checked_sub(u64::from(bars)) {
        Some(head) => end - (map.tick_of_bar(bar) - map.tick_of_bar(head)),
        None => 0,
    };
    let range = TickRange::new(start, end).ok_or(EditError::Unchanged)?;
    let old = doc.lane_of(HOME, AutoTarget::Volume);
    let mut points: Vec<AutoPoint> = old.map_or_else(Vec::new, |l| l.points.to_vec());
    let fade = old.and_then(|l| old_fade(l, start).map(|head| (l, head)));
    if fade.is_none() && !points.is_empty() {
        // A curve that goes over the start keeps its shape up to it.
        cut_line(&mut points, false, start);
    }
    points.retain(|p| p.tick < start);
    if let Some((l, _)) = fade {
        // Up to the head: the end of a fade that ends before the start goes with it.
        points.truncate(l.points.len() - 1);
    }
    let moving = old.filter(|l| l.moves());
    let from = match fade.filter(|_| moving.is_some()) {
        // The head is the last point before the start. It goes when the line comes to it
        // flat: then it changes nothing heard.
        Some((_, head)) => {
            let before = points.len().checked_sub(2).map(|i| points[i].value);
            if before.is_none_or(|v| v == head.value) {
                points.pop();
            }
            head.value
        }
        None => (moving.and_then(|l| l.value_at(start))).unwrap_or(doc.master.gain.position()),
    };
    points.push(AutoPoint::new(start, from));
    points.push(AutoPoint::new(end, 0.0));
    let mut new = match old {
        None => add_lane(doc, HOME, AutoTarget::Volume, false)?.0.doc,
        Some(_) => doc.clone(),
    };
    let li = find_target(&new, HOME, AutoTarget::Volume)?;
    let woke = set_resting(&mut new, HOME, AutoTarget::Volume, false);
    let doc = match with_points(&new, HOME, li, points) {
        Ok((with, _)) => with,
        Err(EditError::Unchanged) if woke => new,
        Err(e) => return Err(e),
    };
    Ok(Edit {
        doc,
        step: StepKind::AddFadeOut { range },
    })
}

/// The head of the fade-out that is there, when a new one from `start` takes its place: the
/// lane's last line when it goes down to the bottom and its head is before `start`,
/// wherever it ends and whoever drew it.
fn old_fade(lane: &Lane, start: u64) -> Option<AutoPoint> {
    let n = lane.points.len();
    let head = *lane.points.get(n.checked_sub(2)?)?;
    let foot = lane.points.get(n - 1)?;
    (foot.value == 0.0 && head.tick < start).then_some(head)
}

/// 「大きさをそろえる」 into the volume lane of `track` (`audio::level`): over
/// `range`, the lane's line becomes the line it has (the fader's value where it has no
/// points) raised or lowered by `changes` (ticks of the song in order, and dB each;
/// straight between, held before the first and after the last). Its own points inside
/// the range stay as places of the new line, so its shape stays under the changes; the
/// line outside the range stays as it is. The lane is made or woken. One step.
pub fn even_volume(
    doc: &Doc,
    track: TrackId,
    range: TickRange,
    changes: &[(u64, f64)],
) -> Result<Edit, EditError> {
    const TARGET: AutoTarget = AutoTarget::Volume;
    let home = LaneHome::Track(track);
    let ti = track_index(doc, track)?;
    if changes.is_empty() || changes.iter().any(|c| !c.1.is_finite()) {
        return Err(EditError::Unchanged);
    }
    let old = doc.lane_of(home, TARGET);
    let fader = doc.tracks[ti].channel.gain.position();
    let base = |tick: u64| old.and_then(|l| l.value_at(tick)).unwrap_or(fader);
    let change_at = |tick: u64| {
        let i = changes.partition_point(|c| c.0 <= tick);
        match (i.checked_sub(1).map(|j| changes[j]), changes.get(i)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (tick - a.0) as f64 / (b.0 - a.0) as f64,
            (Some(a), None) => a.1,
            (None, Some(b)) => b.1,
            (None, None) => 0.0,
        }
    };
    let (start, end) = (range.start(), range.end().min(MAX_TICK));
    let mut ticks: Vec<u64> = (changes.iter().map(|c| c.0))
        .chain(old.iter().flat_map(|l| l.points.iter().map(|p| p.tick)))
        .chain([start, end])
        .filter(|t| (start..=end).contains(t))
        .collect();
    ticks.sort_unstable();
    ticks.dedup();
    let pass: Vec<AutoPoint> = (ticks.iter())
        .map(|&t| AutoPoint::new(t, Gain::lowered_place(base(t), -change_at(t))))
        .collect();
    let mut points: Vec<AutoPoint> = old.map_or_else(Vec::new, |l| l.points.to_vec());
    write_pass(&mut points, &written(&pass, false, None), false, fader);
    let mut new = match old {
        None => add_lane(doc, home, TARGET, false)?.0.doc,
        Some(_) => doc.clone(),
    };
    let li = find_target(&new, home, TARGET)?;
    let woke = set_resting(&mut new, home, TARGET, false);
    let doc = match with_points(&new, home, li, points) {
        Ok((with, _)) => with,
        Err(EditError::Unchanged) if woke => new,
        Err(e) => return Err(e),
    };
    Ok(Edit {
        doc,
        step: StepKind::EvenLevelVolume { track },
    })
}

#[cfg(test)]
mod curve_tests;
#[cfg(test)]
mod tests;
