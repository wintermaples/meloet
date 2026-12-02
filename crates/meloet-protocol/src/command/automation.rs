use serde::{Deserialize, Serialize};

use crate::{AutoCurve, AutoShape, AutoTarget, LaneHome};

/// Screen → Rust: the intents of `Command::Automation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AutomationCommand {
    // Automation (spec 3 Y16, docs/architecture.md 21-5 to 21-11). A lane is named
    // by its home (a track, or the master) and target; points by
    // `LaneView::lane_id` and their places in the lane,
    // and a command with a `lane` that is no lane's id now does nothing. Moving a fader or a
    // parameter by hand stays what it was (`SetGain`, `SetParam`, …): Rust makes it rest the
    // lane, or write into it while 「● 書く」 is on and the song plays.
    /// 「▸ パン」 of the row under the track's header, and the mark at the right of a row of
    /// the parameters panel: makes the lane, empty and unfolded, as one step. When the track
    /// has the lane already it is unfolded, which is no step. Nothing for a target the track
    /// does not have (no such insert, an instrument that is no plugin; a
    /// sound that comes with meloet has `Instrument { param }` for each knob it uses,
    /// `SoundKnobsView::usable`). The master
    /// (`LaneHome::Master`) has a lane of `AutoTarget::Volume` only: for another
    /// target nothing happens. The master's row at the foot of the arrange is there while
    /// `MasterView::lanes` is not empty.
    AddLane { home: LaneHome, target: AutoTarget },
    /// 「帯を消す」: the lane goes with its points, as one step.
    DeleteLane { home: LaneHome, target: AutoTarget },
    /// ▾ and ▸ of a lane's header. No step.
    FoldLane {
        home: LaneHome,
        target: AutoTarget,
        folded: bool,
    },
    /// A press on an empty place of the lane. Rust brings `tick` to the grid. `value`:
    /// 0.0..=1.0; without it the value of the line at `tick`. A point that is at that tick
    /// already gets the value. One step; the new point is selected.
    AddAutoPoint {
        lane: u32,
        tick: u64,
        value: Option<f32>,
    },
    /// One drag of points, as one step: each goes `d_tick` ticks along and `d_value` up, the
    /// group stopping together at the song's start and at 0 and 1. A point that was not
    /// dragged and has the tick of a dragged one afterwards is gone. The moved points are
    /// selected.
    MoveAutoPoints {
        lane: u32,
        points: Vec<u32>,
        d_tick: i64,
        d_value: f32,
    },
    /// Two presses on a point, or Delete with points selected. One step.
    DeleteAutoPoints { lane: u32, points: Vec<u32> },
    /// A press on a point, a drag from an empty place around points; empty: nothing is
    /// selected. No step.
    SelectAutoPoints { lane: u32, points: Vec<u32> },
    /// 「● 書く」 of a lane's header (spec 3, 16-B). No step, not saved; nothing for a lane
    /// that rests.
    SetLaneWrite {
        home: LaneHome,
        target: AutoTarget,
        on: bool,
    },
    /// 「もどす」 of a resting lane, in its header and under the fader: the lane moves its
    /// target again. One step.
    RestoreLane { home: LaneHome, target: AutoTarget },
    /// 「編集 ▸ 曲の終わりにフェードアウトをつける…」 and Enter in its box: on the master's
    /// volume lane (made when there is none), a point at `bars` bars (1..=`FADE_OUT_BARS_MAX`)
    /// before the song's end (the latest clip end, up to the head of a bar; the song's head
    /// when it is shorter) with the master's volume there as it sounds now (the lane's value
    /// when the lane moves, else the fader), and one at the end at the bottom (−∞), a
    /// straight line between; points after that start go, and a lane that rests moves again.
    /// One step (「フェードアウトをつける」). With no clip: `StatusMessage::FadeOutNoClips`.
    AddFadeOut { bars: u32 },
    /// A drag of the middle of the line between two points up or down, or a row of the
    /// list on it: the line from the point `point` (its place in the lane, from 0) to the
    /// next one goes as `curve` says. One step (`StepName::SetAutoCurve`); the points stay
    /// selected as they were. Nothing for the last point, for a lane of steps, for the
    /// curve the line has, and for a lane number that is no lane's now.
    SetAutoCurve {
        lane: u32,
        point: u32,
        curve: AutoCurve,
    },
    /// 「形を入れる」: `shape` from the tick `start` up to `end`, which it does not reach, a
    /// turn every `rate` ticks (not looked at for `ramp`), between the places `from` and `to`
    /// (0..=1). The points there go, and at both ends the line goes back to where it was, as
    /// after 「● 書く」. One step (`StepName::InsertAutoShape`); the shape's points are
    /// selected. Nothing for a stretch shorter than two ticks, a turn shorter than
    /// `SHAPE_RATE_MIN` ticks, more than `SHAPE_TURNS_MAX` turns, and on a lane of steps
    /// any shape but `stairs`.
    InsertAutoShape {
        lane: u32,
        shape: AutoShape,
        start: u64,
        end: u64,
        rate: u64,
        from: f32,
        to: f32,
    },
    /// A drag of selected points with Alt: their values go to `factor` times as far from
    /// the place `pivot` as they were, the group stopping together at 0 and 1; a factor
    /// below 0 is 0. One step (`StepName::ScaleAutoPoints`); the points stay selected.
    ScaleAutoPoints {
        lane: u32,
        points: Vec<u32>,
        pivot: f32,
        factor: f32,
    },
}
