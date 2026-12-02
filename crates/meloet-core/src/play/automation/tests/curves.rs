//! Curves and shapes of automation (docs/architecture.md 27-4).

use meloet_model::{Curve, CurveKind, StepKind, TrackId};
use meloet_protocol::{
    AutoCurve, AutoShape, AutomationCommand, Command, CurveKind as Kind, IndexRange, LaneCurve,
    LanePoints, MixerCommand, SongCommand, StepName,
};
use meloet_songfile::ReadError;

use super::{BAR, Q, VOLUME, lane_id, last_step, points, steps};
use crate::feed::EngineOp;
use crate::play::tests::{cmd, ready};
use crate::state::{Effect, Model};

const MODEL_VOLUME: meloet_model::AutoTarget = meloet_model::AutoTarget::Volume;

/// A volume lane on track 1 with a point at each of `at`.
fn with_points(at: &[(u64, f32)]) -> Model {
    let mut m = ready();
    let home = meloet_protocol::LaneHome::Track { track: 1 };
    cmd(
        &mut m,
        Command::Automation(AutomationCommand::AddLane {
            home,
            target: VOLUME,
        }),
    );
    for &(tick, value) in at {
        let lane = lane_id(&m, VOLUME);
        cmd(
            &mut m,
            Command::Automation(AutomationCommand::AddAutoPoint {
                lane,
                tick,
                value: Some(value),
            }),
        );
    }
    m
}

fn curves(m: &Model) -> Vec<LaneCurve> {
    let bytes = m.play().lane(lane_id(m, VOLUME)).expect("the points");
    let lane = LanePoints::decode(&bytes).unwrap();
    lane.points.iter().map(|p| p.curve).collect()
}

fn bend(lane: u32, point: u32, kind: Kind, amount: f32) -> Command {
    Command::Automation(AutomationCommand::SetAutoCurve {
        lane,
        point,
        curve: AutoCurve { kind, amount },
    })
}

/// The curves of track 1's lane each time the engine is told of its lanes.
fn told(effects: &[Effect]) -> Vec<Vec<Curve>> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(EngineOp::Automation { lanes, .. }) => {
                lanes.first().map(|l| l.curves.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn bending_a_line_is_one_step_the_screen_and_the_engine_get() {
    let m = &mut with_points(&[(0, 0.2), (BAR, 0.8), (2 * BAR, 0.4)]);
    let before = steps(m).len();
    let old = lane_id(m, VOLUME);
    cmd(
        m,
        Command::Automation(AutomationCommand::SelectAutoPoints {
            lane: old,
            points: vec![2],
        }),
    );
    let effects = cmd(m, bend(old, 0, Kind::S, 0.5));
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(
        last_step(m),
        StepKind::SetAutoCurve {
            home: TrackId(1).into(),
            target: MODEL_VOLUME
        }
    );
    let new = lane_id(m, VOLUME);
    assert_ne!(new, old);
    let half = Curve::new(CurveKind::S, 0.5);
    assert_eq!(
        curves(m),
        [
            LaneCurve {
                kind: Kind::S,
                steps: half.steps()
            },
            LaneCurve::default(),
            LaneCurve::default()
        ]
    );
    assert_eq!(told(&effects), [vec![half, Curve::LINE, Curve::LINE]]);
    let sel = m.view().automation.selected.unwrap();
    assert_eq!(
        (sel.lane_id, sel.points),
        (new, vec![IndexRange { start: 2, end: 3 }]),
        "the points selected stay so"
    );
    let row = m.play().history_rows(1, 99).pop().unwrap();
    assert_eq!(row.name, StepName::SetAutoCurve);

    // Nothing: the curve it has, the last point, an old lane number.
    for nothing in [
        bend(new, 0, Kind::S, 0.5),
        bend(new, 2, Kind::Bend, 0.5),
        bend(old, 1, Kind::Bend, 0.5),
    ] {
        cmd(m, nothing);
        assert_eq!(steps(m).len(), before + 1);
    }
    // Straight again: the engine gets no curves at all.
    let effects = cmd(m, bend(new, 0, Kind::S, 0.0));
    assert_eq!(told(&effects), [Vec::new()]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lane_id(m, VOLUME), new);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lane_id(m, VOLUME), old);
    assert!(curves(m).iter().all(|c| *c == LaneCurve::default()));
}

#[test]
fn a_shape_is_one_step_and_its_points_are_selected() {
    let m = &mut with_points(&[]);
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip: super::T1,
            db: Some(0.0),
            commit: true,
        }),
    );
    let before = steps(m).len();
    let old = lane_id(m, VOLUME);
    let shape = |lane, shape, rate| {
        Command::Automation(AutomationCommand::InsertAutoShape {
            lane,
            shape,
            start: BAR,
            end: 2 * BAR,
            rate,
            from: 0.25,
            to: 0.75,
        })
    };
    cmd(m, shape(old, AutoShape::Saw, 2 * Q));
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(
        last_step(m),
        StepKind::InsertAutoShape {
            home: TrackId(1).into(),
            target: MODEL_VOLUME
        }
    );
    // Around it the line is where the hand has the fader: 0 dB is 0.8.
    assert_eq!(
        points(m, VOLUME),
        [
            (BAR - 1, 0.8),
            (BAR, 0.25),
            (BAR + 2 * Q - 1, 0.75),
            (BAR + 2 * Q, 0.25),
            (2 * BAR - 1, 0.75),
            (2 * BAR, 0.8)
        ]
    );
    let sel = m.view().automation.selected.unwrap();
    assert_eq!(sel.points, [IndexRange { start: 1, end: 5 }]);
    // Another shape over the same stretch takes its place.
    let saw = lane_id(m, VOLUME);
    cmd(m, shape(saw, AutoShape::Ramp, 0));
    assert_eq!(
        points(m, VOLUME),
        [
            (BAR - 1, 0.8),
            (BAR, 0.25),
            (2 * BAR - 1, 0.75),
            (2 * BAR, 0.8)
        ]
    );
    cmd(m, shape(lane_id(m, VOLUME), AutoShape::Wave, Q));
    assert!(curves(m).iter().any(|c| c.kind == Kind::S && c.steps > 0));
    // A turn too short, and an old lane number: nothing.
    let now = steps(m).len();
    cmd(m, shape(lane_id(m, VOLUME), AutoShape::Saw, 1));
    cmd(m, shape(old, AutoShape::Saw, Q));
    assert_eq!(steps(m).len(), now);
    for _ in 0..3 {
        cmd(m, Command::Song(SongCommand::Undo));
    }
    assert_eq!(lane_id(m, VOLUME), old);
    assert!(points(m, VOLUME).is_empty());
}

#[test]
fn scaling_points_is_one_step_and_keeps_them_selected() {
    let m = &mut with_points(&[(0, 0.2), (Q, 0.4), (2 * Q, 0.8), (3 * Q, 0.1)]);
    let before = steps(m).len();
    let old = lane_id(m, VOLUME);
    cmd(
        m,
        Command::Automation(AutomationCommand::ScaleAutoPoints {
            lane: old,
            points: vec![2, 0, 1],
            pivot: 0.2,
            factor: 0.5,
        }),
    );
    assert_eq!(steps(m).len(), before + 1);
    assert_eq!(
        last_step(m),
        StepKind::ScaleAutoPoints {
            home: TrackId(1).into(),
            target: MODEL_VOLUME,
            count: 3
        }
    );
    let got = points(m, VOLUME);
    for (got, want) in got.iter().zip([0.2, 0.3, 0.5, 0.1]) {
        assert!((got.1 - want).abs() < 1e-6, "{got:?}");
    }
    let sel = m.view().automation.selected.unwrap();
    assert_eq!(sel.points, [IndexRange { start: 0, end: 3 }]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lane_id(m, VOLUME), old);
}

#[test]
fn the_song_file_keeps_the_curves_and_leaves_them_out_when_there_are_none() {
    let m = &mut with_points(&[(0, 0.2), (BAR, 0.8), (2 * BAR, 0.4)]);
    let straight: serde_json::Value =
        serde_json::from_slice(&meloet_songfile::encode(m.play().song())).unwrap();
    let lane = &straight["song"]["tracks"][0]["automation"][0];
    assert!(lane.get("curves").is_none(), "{lane}");
    cmd(m, bend(lane_id(m, VOLUME), 0, Kind::Bend, -0.25));
    cmd(m, bend(lane_id(m, VOLUME), 1, Kind::S, 1.0));
    let bytes = meloet_songfile::encode(m.play().song());
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], 7);
    let written = &v["song"]["tracks"][0]["automation"][0]["curves"];
    assert_eq!(written[0]["at"], 0);
    assert!((written[0]["amount"].as_f64().unwrap() + 0.25).abs() < 1e-4);
    assert!(written[0].get("s").is_none());
    assert_eq!(
        written[1],
        serde_json::json!({"at": 1, "amount": 1.0, "s": true})
    );
    let read = meloet_songfile::decode(&bytes).unwrap();
    let (was, now) = (
        &m.play().song().doc.tracks[0].automation[0],
        &read.doc.tracks[0].automation[0],
    );
    assert_eq!(was.points, now.points, "the same curves to the step");
    read.doc.check_lanes().unwrap();
}

#[test]
fn curves_that_cannot_be_break_the_song() {
    let m = &mut with_points(&[(0, 0.2), (BAR, 0.8), (2 * BAR, 0.4)]);
    let bytes = meloet_songfile::encode(m.play().song());
    let with = |curves: serde_json::Value| {
        let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        v["song"]["tracks"][0]["automation"][0]["curves"] = curves;
        meloet_songfile::decode(&serde_json::to_vec(&v).unwrap())
    };
    use serde_json::json;
    let read = with(json!([{"at": 1, "amount": -1.0}])).unwrap();
    let lane = &read.doc.tracks[0].automation[0];
    assert_eq!(lane.points[1].curve, Curve::new(CurveKind::Bend, -1.0));
    assert!(lane.points[0].curve.is_line());
    for bad in [
        json!([{"at": 3, "amount": 0.5}]),
        json!([{"at": 1, "amount": 0.5}, {"at": 1, "amount": 0.2}]),
        json!([{"at": 1, "amount": 0.5}, {"at": 0, "amount": 0.2}]),
        json!([{"at": 0, "amount": 1.5}]),
    ] {
        assert!(
            matches!(with(bad.clone()), Err(ReadError::Broken(_))),
            "{bad}"
        );
    }
}

/// The numbers the screen and the protocol's text have are the model's.
#[test]
fn the_protocol_has_the_models_numbers() {
    use meloet_model::automation as auto;
    assert_eq!(meloet_protocol::CURVE_BEND_MOST, auto::curve::BEND_MOST);
    assert_eq!(
        meloet_protocol::CURVE_AMOUNT_STEPS,
        auto::curve::AMOUNT_STEPS
    );
    assert_eq!(meloet_protocol::SHAPE_RATE_MIN, auto::SHAPE_RATE_MIN);
    assert_eq!(meloet_protocol::SHAPE_TURNS_MAX, auto::SHAPE_TURNS_MAX);
}
