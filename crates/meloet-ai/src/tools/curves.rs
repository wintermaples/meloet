//! Automation curves and shapes for the AI link: how the line goes from a point
//! to the next, and shapes (wave, saw, stairs, ramp) written into a stretch of a lane.

use meloet_model::{Curve, CurveKind, TempoMap, TrackId};
use meloet_protocol::{
    AutoCurve, AutoShape, AutomationCommand, Command, CurveKind as ScreenKind, SHAPE_RATE_MIN,
    SHAPE_TURNS_MAX,
};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::automation::{TargetKind, target_of};
use super::{Tools, done, done_value, failed, track_of};
use crate::song::Place;
use crate::trackref::TrackRef;
use meloet_core::ai::AiRefusal;

/// A point's curve as get_automation gives it.
pub(super) fn curve_value(curve: Curve) -> Value {
    let kind = match curve.kind() {
        CurveKind::Bend => "bend",
        CurveKind::S => "s",
    };
    json!({ "kind": kind, "amount": (f64::from(curve.amount()) * 1000.0).round() / 1000.0 })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CurveArg {
    /// One bend: above 0 starts slow and ends fast, below 0 starts fast.
    Bend,
    /// Two bends: above 0 slow at both ends, below 0 fast at both ends.
    S,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct CurveArgs {
    pub track: TrackRef,
    pub target: TargetKind,
    /// For "insert": the slot, 1 to 4.
    #[serde(default)]
    #[schemars(range(min = 1, max = 4))]
    pub slot: Option<u32>,
    /// For "instrument" and "insert": the parameter.
    #[serde(default)]
    pub param: Option<u32>,
    /// The point (its index from get_automation) whose line to the next point bends.
    pub point: u32,
    pub curve: CurveArg,
    /// -1 to 1; 0 is the straight line.
    #[schemars(range(min = -1.0, max = 1.0))]
    pub amount: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKindArg {
    /// From `low` to `high` and back each turn, round like a sine.
    Wave,
    /// From `low` to `high` in a straight line each turn, then back at once.
    Saw,
    /// From `low` to `high` over the stretch in stairs a turn wide (the only one on a lane of
    /// steps, such as mute).
    Stairs,
    /// One straight line from `low` to `high` over the stretch (`every` not used).
    Ramp,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ShapeArgs {
    pub track: TrackRef,
    pub target: TargetKind,
    #[serde(default)]
    #[schemars(range(min = 1, max = 4))]
    pub slot: Option<u32>,
    #[serde(default)]
    pub param: Option<u32>,
    pub shape: ShapeKindArg,
    /// Where the shape starts.
    pub start: Place,
    /// Where it ends (not reached): the points there go, and the line goes back to where it
    /// was at both ends.
    pub end: Place,
    /// Ticks of a turn (480 a 16th note, 1920 a quarter note, 7680 a bar of 4/4); at least
    /// 30. Not needed for "ramp".
    #[serde(default)]
    pub every: Option<u64>,
    /// 0 to 1, as write_automation's values: where the shape starts from.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub low: f32,
    /// 0 to 1: where it goes to.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub high: f32,
}

#[tool_router(router = curves_router, vis = "pub(super)")]
impl Tools {
    /// Bends the line of an automation lane from one point to the next ("bend" or "s", with
    /// an amount; 0 is straight), as one undo step. Not on the last point or a lane of steps.
    #[tool(annotations(
        title = "Set automation curve",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_automation_curve(
        &self,
        Parameters(a): Parameters<CurveArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if !a.amount.is_finite() || !(-1.0..=1.0).contains(&a.amount) {
            return Ok(failed("the amount is -1 to 1"));
        }
        let read = check!(self.read().await);
        let (_, target, _) = check!(target_of(&read, a.track, a.target, a.slot, a.param));
        let t = check!(track_of(&read, a.track));
        let Some(lane) = t.lane(target) else {
            return Ok(failed(super::refusal_text(&AiRefusal::NoSuchLane)));
        };
        if lane.step {
            return Ok(failed(
                "that lane moves in steps (as mute does): its lines do not bend",
            ));
        }
        let count = lane.points.len() as u32;
        if a.point.saturating_add(1) >= count {
            return Ok(failed(format!(
                "the lane has {count} points; a line goes from points 0 to {} to the next one",
                count.saturating_sub(2)
            )));
        }
        let kind = match a.curve {
            CurveArg::Bend => CurveKind::Bend,
            CurveArg::S => CurveKind::S,
        };
        let now = lane.points.get(a.point as usize).map(|p| p.curve);
        if now == Some(Curve::new(kind, a.amount)) {
            return Ok(self.no_change().await);
        }
        let lane = lane.id.0;
        let curve = AutoCurve {
            kind: match a.curve {
                CurveArg::Bend => ScreenKind::Bend,
                CurveArg::S => ScreenKind::S,
            },
            amount: a.amount,
        };
        let command = Command::Automation(AutomationCommand::SetAutoCurve {
            lane,
            point: a.point,
            curve,
        });
        Ok(self.screen(command).await)
    }

    /// Writes a shape into a stretch of an automation lane (add the lane first with
    /// add_lane), as one undo step: wave, saw or stairs every `every` ticks, or one ramp,
    /// between the values `low` and `high`. The points of the stretch go.
    #[tool(annotations(
        title = "Insert automation shape",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn insert_automation_shape(
        &self,
        Parameters(a): Parameters<ShapeArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let ok = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        if !ok(a.low) || !ok(a.high) {
            return Ok(failed("`low` and `high` are 0 to 1"));
        }
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let start = check!(a.start.tick(&map).map_err(failed));
        let end = check!(a.end.tick(&map).map_err(failed));
        if end < start + 2 {
            return Ok(failed("`end` must be after `start`"));
        }
        let rate = match (a.shape, a.every) {
            (ShapeKindArg::Ramp, every) => every.unwrap_or(end - start).max(SHAPE_RATE_MIN),
            (_, Some(every)) if every >= SHAPE_RATE_MIN => every,
            (_, Some(_)) => {
                return Ok(failed(format!("a turn is at least {SHAPE_RATE_MIN} ticks")));
            }
            (_, None) => return Ok(failed("give `every`, the ticks of a turn")),
        };
        if (end - start).div_ceil(rate) > SHAPE_TURNS_MAX {
            return Ok(failed(format!(
                "that is more than {SHAPE_TURNS_MAX} turns; give a longer `every`"
            )));
        }
        let (track, target, _) = check!(target_of(&read, a.track, a.target, a.slot, a.param));
        let t = check!(track_of(&read, a.track));
        let Some(lane) = t.lane(target) else {
            return Ok(failed(super::refusal_text(&AiRefusal::NoSuchLane)));
        };
        if lane.step && a.shape != ShapeKindArg::Stairs {
            return Ok(failed(
                "that lane moves in steps (as mute does): only \"stairs\" fits it",
            ));
        }
        let shape = match a.shape {
            ShapeKindArg::Wave => AutoShape::Wave,
            ShapeKindArg::Saw => AutoShape::Saw,
            ShapeKindArg::Stairs => AutoShape::Stairs,
            ShapeKindArg::Ramp => AutoShape::Ramp,
        };
        let command = Command::Automation(AutomationCommand::InsertAutoShape {
            lane: lane.id.0,
            shape,
            start,
            end,
            rate,
            from: a.low,
            to: a.high,
        });
        let d = check!(self.ask_screen(command).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let points = (after.song.doc.track(TrackId(track)))
            .and_then(|t| t.lane(target))
            .map(|l| {
                l.points
                    .iter()
                    .filter(|p| p.tick >= start && p.tick <= end)
                    .count()
            });
        value["points_in_stretch"] = json!(points);
        Ok(done(format!("Done: insert the shape.\n{value}"), value))
    }
}
