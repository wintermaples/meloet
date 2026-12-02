//! The rules over the points of an automation lane of a track: write, move and delete,
//! each one step.

use meloet_core::ai::{AiAsk, AiRefusal, Rule, RuleView, refusal};
use meloet_model::automation::{self as auto_edit, Lane};
use meloet_model::edit::EditError;
use meloet_model::{AutoPoint, AutoTarget, Edit, TrackId};

/// Points (0..=1) into the lane of `target` on the track of id `track`; a point at the tick
/// of one there takes its place.
pub fn write(track: u32, target: AutoTarget, points: Vec<AutoPoint>) -> AiAsk {
    AiAsk::Rule(Rule::new("write automation", move |view| {
        put_points(view, track, target, &points)
    }))
}

/// The points of number `points` (from 0) of the lane, `ticks` along and `value` up.
pub fn move_points(
    track: u32,
    target: AutoTarget,
    points: Vec<u32>,
    ticks: i64,
    value: f32,
) -> AiAsk {
    AiAsk::Rule(Rule::new("move automation points", move |view| {
        moved(view, track, target, &points, ticks, value)
    }))
}

pub fn delete(track: u32, target: AutoTarget, points: Vec<u32>) -> AiAsk {
    AiAsk::Rule(Rule::new("delete automation points", move |view| {
        deleted(view, track, target, &points)
    }))
}

/// The lane of `target` on the track of id `track`.
fn lane_of<'a>(
    view: &'a RuleView<'_>,
    track: u32,
    target: AutoTarget,
) -> Result<&'a Lane, AiRefusal> {
    let t = (view.doc.track(TrackId(track))).ok_or(AiRefusal::NoSuchTrack(track))?;
    Ok(t.lane(target).ok_or(AiRefusal::NoSuchLane)?)
}

fn places(points: &[u32]) -> Vec<usize> {
    points.iter().map(|&i| i as usize).collect()
}

fn point(e: EditError) -> AiRefusal {
    match e {
        EditError::NoSuchPoint => AiRefusal::NoSuchPoint,
        e => refusal(e),
    }
}

pub fn put_points(
    view: &RuleView<'_>,
    track: u32,
    target: AutoTarget,
    points: &[AutoPoint],
) -> Result<Edit, AiRefusal> {
    lane_of(view, track, target)?;
    let (edit, _) =
        auto_edit::put_points(view.doc, TrackId(track), target, points).map_err(refusal)?;
    Ok(edit)
}

pub fn moved(
    view: &RuleView<'_>,
    track: u32,
    target: AutoTarget,
    points: &[u32],
    ticks: i64,
    value: f32,
) -> Result<Edit, AiRefusal> {
    let lane = lane_of(view, track, target)?.id;
    let (edit, _, _) =
        auto_edit::move_points(view.doc, lane, &places(points), ticks, value).map_err(point)?;
    Ok(edit)
}

pub fn deleted(
    view: &RuleView<'_>,
    track: u32,
    target: AutoTarget,
    points: &[u32],
) -> Result<Edit, AiRefusal> {
    let lane = lane_of(view, track, target)?.id;
    let (edit, _) = auto_edit::delete_points(view.doc, lane, &places(points)).map_err(point)?;
    Ok(edit)
}

#[cfg(test)]
mod tests;
