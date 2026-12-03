//! Curves and shapes of automation (docs/architecture.md 27-4).
//!
//! The line from a point to the next one goes as the curve of the first of them says:
//! `value = a + (b − a) · shape(share)`, `share` the part of the ticks done, 0..=1. With
//! `bias(x, m) = x / ((1/m − 2)(1 − x) + 1)` and `m = 0.5 − CURVE_BEND_MOST · amount`:
//!
//! - `bend`: `shape(x) = bias(x, m)`. An amount above 0 starts slowly, one below 0 fast.
//! - `s`: `shape(x) = bias(2x, m) / 2` below the middle, `1 − bias(2 − 2x, m) / 2` from it
//!   on. An amount above 0 is slow at both ends, one below 0 fast at both ends.
//!
//! An amount of 0 is the straight line. The screen draws with the same arithmetic
//! (`ui/src/model/curve.ts`), and the engine plays it.

use serde::{Deserialize, Serialize};

/// How far from the middle of the height the line's middle goes at the amount 1.
pub const CURVE_BEND_MOST: f64 = 0.45;
/// The steps of the amount 1 in the points binary (`LaneCurve::steps`).
pub const CURVE_AMOUNT_STEPS: i16 = i16::MAX;
/// The shortest turn of a shape, in ticks (`AutomationCommand::InsertAutoShape::rate`).
pub const SHAPE_RATE_MIN: u64 = 30;
/// The most turns one shape has.
pub const SHAPE_TURNS_MAX: u64 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CurveKind {
    #[default]
    Bend,
    S,
}

/// `AutomationCommand::SetAutoCurve`: the curve a line gets. `amount`: −1.0..=1.0 (past them
/// is them), 0 the straight line whatever the kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AutoCurve {
    pub kind: CurveKind,
    pub amount: f32,
}

/// The curve of a point in the points binary: the amount is `steps / CURVE_AMOUNT_STEPS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LaneCurve {
    pub kind: CurveKind,
    pub steps: i16,
}

/// `AutomationCommand::InsertAutoShape`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AutoShape {
    /// 「波」: from `from` to `to` and back, once in a turn, round like a sine wave (two
    /// points a turn, an `s` of the amount 0.43 between them).
    Wave,
    /// 「のこぎり」: from `from` to `to` in a straight line, once in a turn, and back in a
    /// tick.
    Saw,
    /// 「階段」: from `from` to `to` over the stretch, in stairs a turn wide.
    Stairs,
    /// 「だんだん」: from `from` to `to` over the stretch, in one straight line.
    Ramp,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AutomationCommand, Command, StepName};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    /// The model's curve at a spread of amounts and places, for the screen's own arithmetic
    /// (`ui/tests/features/automation/curves.test.ts`): rows of `[kind, steps, x, shape]`, the kind as the points
    /// binary has it.
    #[test]
    fn write_the_curve_table_for_the_ui() {
        use meloet_model::automation::curve::{AMOUNT_STEPS, BEND_MOST, Curve, CurveKind as K};
        assert_eq!(
            (CURVE_BEND_MOST, CURVE_AMOUNT_STEPS),
            (BEND_MOST, AMOUNT_STEPS)
        );
        let mut rows = Vec::new();
        for (kind, model) in [(0, K::Bend), (1, K::S)] {
            for steps in [-32767i16, -20000, -1, 0, 1, 7, 12345, 14090, 32767] {
                let curve = Curve::from_steps(model, steps);
                for i in 0..=40 {
                    let x = f64::from(i) / 40.0;
                    rows.push(json!([kind, steps, x, curve.shape(x)]));
                }
            }
        }
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/tests/fixtures");
        let mut text = serde_json::to_string(&rows).unwrap();
        text.push('\n');
        std::fs::write(dir.join("curve-table.json"), text).unwrap();
    }

    #[test]
    fn the_commands_and_the_steps() {
        both_ways(
            Command::Automation(AutomationCommand::SetAutoCurve {
                lane: 31,
                point: 2,
                curve: AutoCurve {
                    kind: CurveKind::S,
                    amount: -0.5,
                },
            }),
            json!({"type": "setAutoCurve", "lane": 31, "point": 2,
                   "curve": {"kind": "s", "amount": -0.5}}),
        );
        both_ways(
            Command::Automation(AutomationCommand::InsertAutoShape {
                lane: 31,
                shape: AutoShape::Wave,
                start: 7680,
                end: 15360,
                rate: 1920,
                from: 0.25,
                to: 0.75,
            }),
            json!({"type": "insertAutoShape", "lane": 31, "shape": "wave", "start": 7680,
                   "end": 15360, "rate": 1920, "from": 0.25, "to": 0.75}),
        );
        for (shape, name) in [
            (AutoShape::Saw, "saw"),
            (AutoShape::Stairs, "stairs"),
            (AutoShape::Ramp, "ramp"),
        ] {
            both_ways(shape, json!(name));
        }
        both_ways(
            Command::Automation(AutomationCommand::ScaleAutoPoints {
                lane: 31,
                points: vec![1, 2, 3],
                pivot: 0.5,
                factor: 1.5,
            }),
            json!({"type": "scaleAutoPoints", "lane": 31, "points": [1, 2, 3], "pivot": 0.5,
                   "factor": 1.5}),
        );
        both_ways(CurveKind::Bend, json!("bend"));
        for (name, json) in [
            (StepName::SetAutoCurve, json!({"kind": "setAutoCurve"})),
            (
                StepName::InsertAutoShape,
                json!({"kind": "insertAutoShape"}),
            ),
            (
                StepName::ScaleAutoPoints,
                json!({"kind": "scaleAutoPoints"}),
            ),
        ] {
            assert!(StepName::every_kind().contains(&name));
            both_ways(name, json);
        }
    }
}
