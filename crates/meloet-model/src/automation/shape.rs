//! Shapes put into a stretch of a lane, and points scaled together (docs/architecture.md
//! 27-4).

use super::{
    AutoPoint, Curve, CurveKind, LaneId, clamp_value, cut_line, find, fit, lane_at, picked_places,
    step_count, with_points, write_pass,
};
use crate::edit::{Edit, EditError, MAX_TICK};
use crate::history::StepKind;
use crate::song::Doc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// 「波」: from the first value to the second and back, once in a turn, round like a
    /// sine wave.
    Wave,
    /// 「のこぎり」: from the first value to the second in a straight line, once in a turn.
    Saw,
    /// 「階段」: from the first value to the second over the stretch, in stairs a turn wide.
    Stairs,
    /// 「だんだん」: from the first value to the second over the stretch, in one straight line.
    Ramp,
}

/// The shortest turn, in ticks (a 256th note).
pub const SHAPE_RATE_MIN: u64 = 30;
/// The most turns one shape has.
pub const SHAPE_TURNS_MAX: u64 = 4096;

/// The S that is nearest to half a sine wave: within 0.027 of the wave's height.
const WAVE_AMOUNT: f32 = 0.43;

/// The points of `shape` from `start` to `last`, both with a point.
fn shape_points(
    shape: Shape,
    (start, last): (u64, u64),
    rate: u64,
    (from, to): (f32, f32),
    step: bool,
) -> Vec<AutoPoint> {
    let mut points = Vec::new();
    match shape {
        Shape::Ramp => points.push(AutoPoint::new(start, from)),
        Shape::Stairs => {
            let stairs = (last - start + 1).div_ceil(rate);
            for i in 0..stairs {
                let head = start + i * rate;
                let value = match stairs {
                    1 => from,
                    n => from + (to - from) * (i as f64 / (n - 1) as f64) as f32,
                };
                points.push(AutoPoint::new(head, value));
                let foot = (head + rate - 1).min(last);
                if !step && foot > head {
                    points.push(AutoPoint::new(foot, value));
                }
            }
            return points;
        }
        Shape::Saw => {
            let heads = (0..).map(|i| start + i * rate);
            for head in heads.take_while(|&head| head <= last) {
                points.push(AutoPoint::new(head, from));
                points.push(AutoPoint::new(head + rate - 1, to));
            }
        }
        Shape::Wave => {
            let curve = Curve::new(CurveKind::S, WAVE_AMOUNT);
            for i in 0.. {
                // Half turns counted from the start, so that an odd turn does not drift.
                let tick = start + i * rate / 2;
                let value = if i % 2 == 0 { from } else { to };
                points.push(AutoPoint { tick, value, curve });
                if tick >= last {
                    break;
                }
            }
        }
    }
    match shape {
        Shape::Ramp => points.push(AutoPoint::new(last, to)),
        _ => {
            // The turn the stretch ends in is cut where it ends.
            cut_line(&mut points, false, last);
            points.retain(|p| p.tick <= last);
        }
    }
    // The next point is a tick on, where the line goes back.
    if let Some(p) = points.last_mut() {
        p.curve = Curve::LINE;
    }
    points
}

/// A shape put into the lane from `start` up to `end`, which it does not reach: the points
/// there go, and at both ends the line goes back to where it was, as after 「● 書く」
/// (`write_pass`). `rate`: the ticks of one turn (not looked at for [`Shape::Ramp`]). `flat`:
/// the value of a lane with no points, where the hand put it. Returns the lane's new id and
/// the places of the shape's points. `BadShape` for a stretch shorter than two ticks, a value
/// that is not a number, a turn shorter than [`SHAPE_RATE_MIN`], more turns than
/// [`SHAPE_TURNS_MAX`], and on a lane of steps any shape but the stairs.
#[allow(clippy::too_many_arguments)]
pub fn insert_shape(
    doc: &Doc,
    lane: LaneId,
    shape: Shape,
    start: u64,
    end: u64,
    rate: u64,
    values: (f32, f32),
    flat: f32,
) -> Result<(Edit, LaneId, Vec<usize>), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    let last = end.min(MAX_TICK + 1).saturating_sub(1);
    if last <= start || (l.step && shape != Shape::Stairs) {
        return Err(EditError::BadShape);
    }
    if shape != Shape::Ramp && (rate < SHAPE_RATE_MIN || (last - start) / rate >= SHAPE_TURNS_MAX) {
        return Err(EditError::BadShape);
    }
    let values = (clamp_value(values.0).zip(clamp_value(values.1))).ok_or(EditError::BadShape)?;
    let flat = match clamp_value(flat) {
        Some(flat) => flat,
        None if l.points.is_empty() => return Err(EditError::Unchanged),
        // Not looked at: the line has a value everywhere.
        None => 0.0,
    };
    let steps = step_count(doc, home, l);
    let mut points = l.points.to_vec();
    let mut pass = shape_points(shape, (start, last), rate, values, l.step);
    for p in &mut pass {
        p.value = fit(steps, p.value);
    }
    write_pass(&mut points, &pass, l.step, fit(steps, flat));
    let head = points.partition_point(|p| p.tick < start);
    let places = (head..head + pass.len()).collect();
    let target = l.target;
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::InsertAutoShape { home, target },
        },
        id,
        places,
    ))
}

/// The values of the points `picked` scaled together: each goes to `factor` times as far
/// from `pivot` as it was. The group stops together where the first of it comes to 0 or 1; a
/// factor below 0 is 0. The points stay where they are in the lane, with their curves.
pub fn scale_points(
    doc: &Doc,
    lane: LaneId,
    picked: &[usize],
    pivot: f32,
    factor: f32,
) -> Result<(Edit, LaneId), EditError> {
    let (home, li) = find(doc, lane)?;
    let l = lane_at(doc, home, li);
    let picked = picked_places(l.points.len(), picked)?;
    let pivot = clamp_value(pivot).ok_or(EditError::Unchanged)?;
    if factor.is_nan() {
        return Err(EditError::Unchanged);
    }
    let room = |value: f32| match value - pivot {
        d if d > 0.0 => (1.0 - pivot) / d,
        d if d < 0.0 => pivot / -d,
        _ => f32::INFINITY,
    };
    let most = (picked.iter().map(|&i| room(l.points[i].value))).fold(f32::INFINITY, f32::min);
    let factor = factor.max(0.0).min(most);
    let mut points = l.points.to_vec();
    let steps = step_count(doc, home, l);
    for &i in &picked {
        let value = pivot + (points[i].value - pivot) * factor;
        points[i].value = fit(steps, value.clamp(0.0, 1.0));
    }
    let (target, count) = (l.target, picked.len());
    let (new, id) = with_points(doc, home, li, points)?;
    Ok((
        Edit {
            doc: new,
            step: StepKind::ScaleAutoPoints {
                home,
                target,
                count,
            },
        },
        id,
    ))
}
