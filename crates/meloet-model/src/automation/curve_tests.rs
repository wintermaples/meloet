use super::*;
use crate::history::History;
use crate::id_book::held;
use crate::{TICKS_PER_QUARTER, sections};

const T1: TrackId = TrackId(1);
const VOLUME: AutoTarget = AutoTarget::Volume;
const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
/// How far a line may move when a curve is cut: the amount is kept in steps.
const NEAR: f32 = 1e-4;

fn bend(amount: f32) -> Curve {
    Curve::new(CurveKind::Bend, amount)
}

fn s(amount: f32) -> Curve {
    Curve::new(CurveKind::S, amount)
}

fn p(tick: u64, value: f32) -> AutoPoint {
    AutoPoint::new(tick, value)
}

fn c(tick: u64, value: f32, curve: Curve) -> AutoPoint {
    AutoPoint { tick, value, curve }
}

/// A new song whose track 1 has a volume lane with `points`.
fn song(points: &[AutoPoint]) -> Doc {
    let doc = add_lane(&Doc::new_default(), T1, VOLUME, false)
        .unwrap()
        .0
        .doc;
    match points {
        [] => doc,
        _ => put_points(&doc, T1, VOLUME, points).unwrap().0.doc,
    }
}

fn lane(doc: &Doc) -> &Lane {
    doc.track(T1).unwrap().lane(VOLUME).unwrap()
}

fn id(doc: &Doc) -> LaneId {
    lane(doc).id
}

fn value(doc: &Doc, tick: u64) -> f32 {
    lane(doc).value_at(tick).unwrap()
}

fn ticks(doc: &Doc) -> Vec<u64> {
    lane(doc).points.iter().map(|p| p.tick).collect()
}

/// The two lines are the same from `from` to `to`, the second one read `shift` ticks on.
fn same_line(a: &Doc, b: &Doc, from: u64, to: u64, shift: u64) {
    for tick in (from..=to).step_by(7).chain([to]) {
        let (x, y) = (value(a, tick), value(b, tick + shift));
        assert!((x - y).abs() <= NEAR, "tick {tick}: {x} and {y}");
    }
}

#[test]
fn a_curve_goes_from_one_value_to_the_other_and_never_leaves_them() {
    for kind in [CurveKind::Bend, CurveKind::S] {
        for amount in [-1.0, -0.5, -0.01, 0.0, 0.3, 1.0] {
            let curve = Curve::new(kind, amount);
            assert_eq!(curve.shape(0.0), 0.0);
            assert!((curve.shape(1.0) - 1.0).abs() < 1e-12);
            let mut before = 0.0;
            for i in 1..=1000 {
                let y = curve.shape(f64::from(i) / 1000.0);
                assert!(y > before && y <= 1.0 + 1e-12, "{kind:?} {amount} at {i}");
                before = y;
            }
        }
    }
}

#[test]
fn the_amount_says_where_the_hand_holds_the_curve() {
    assert_eq!(Curve::LINE.shape(0.3), 0.3);
    assert!(Curve::new(CurveKind::S, 0.0).is_line());
    assert!(Curve::new(CurveKind::Bend, f32::NAN).is_line());
    assert_eq!(bend(7.0), bend(1.0), "past 1 is 1");
    // A slow start is below the straight line, a fast start above it.
    assert!((bend(1.0).shape(0.5) - 0.05).abs() < 1e-9);
    assert!((bend(-1.0).shape(0.5) - 0.95).abs() < 1e-9);
    assert!((bend(0.5).shape(0.5) - 0.275).abs() < 1e-4);
    // An S is slow at both ends and is in the middle at the middle.
    assert!((s(1.0).shape(0.25) - 0.025).abs() < 1e-9);
    assert!((s(0.4).shape(0.5) - 0.5).abs() < 1e-12);
    assert!((s(0.4).shape(0.75) - (1.0 - s(0.4).shape(0.25))).abs() < 1e-12);
    for kind in [CurveKind::Bend, CurveKind::S] {
        for height in [0.1, 0.2, 0.31, 0.4] {
            let curve = Curve::through(kind, height);
            let at = curve.shape(Curve::handle(kind));
            assert!((at - height).abs() < 1e-4, "{kind:?} {height}: {at}");
        }
    }
    assert_eq!(
        Curve::through(CurveKind::Bend, 0.0),
        bend(1.0),
        "no further"
    );
    assert_eq!(size_of::<AutoPoint>(), 16);
}

#[test]
fn the_line_of_a_lane_follows_its_curves() {
    let doc = song(&[c(0, 0.2, bend(1.0)), c(1000, 0.6, s(-0.5)), p(2000, 0.0)]);
    assert!((value(&doc, 500) - (0.2 + 0.4 * 0.05)).abs() < 1e-6);
    assert_eq!(value(&doc, 1000), 0.6);
    assert!(
        (value(&doc, 1500) - 0.3).abs() < 1e-6,
        "an S is half way at its middle"
    );
    assert!(value(&doc, 1250) < 0.45, "fast at its ends");
    assert_eq!(value(&doc, 5000), 0.0);
    doc.check_lanes().unwrap();
}

#[test]
fn a_point_put_on_a_bend_leaves_the_line_as_it_was() {
    let doc = song(&[c(0, 0.1, bend(0.8)), c(960, 0.9, bend(-0.6)), p(1920, 0.3)]);
    for tick in [1, 200, 480, 959, 1000, 1919] {
        let (e, new, at) = add_point(&doc, id(&doc), tick, None, 0.5).unwrap();
        assert_eq!(e.doc.lane(new).unwrap().1.points[at].tick, tick);
        assert_eq!(ticks(&e.doc).len(), 4);
        same_line(&doc, &e.doc, 0, 1920, 0);
    }
}

#[test]
fn a_point_put_on_an_s_makes_two_bends_that_meet_in_its_middle() {
    let doc = song(&[c(0, 0.0, s(0.7)), p(1000, 1.0)]);
    let (e, new, at) = add_point(&doc, id(&doc), 300, None, 0.5).unwrap();
    assert_eq!(ticks(&e.doc), vec![0, 300, 500, 1000]);
    assert_eq!(at, 1);
    let points = &e.doc.lane(new).unwrap().1.points;
    assert!(points.iter().all(|p| p.curve.kind() == CurveKind::Bend));
    same_line(&doc, &e.doc, 0, 1000, 0);
    // After the middle, and on it.
    let (e, _, at) = add_point(&doc, id(&doc), 800, None, 0.5).unwrap();
    assert_eq!((ticks(&e.doc), at), (vec![0, 500, 800, 1000], 2));
    same_line(&doc, &e.doc, 0, 1000, 0);
    let (e, _, at) = add_point(&doc, id(&doc), 500, None, 0.5).unwrap();
    assert_eq!((ticks(&e.doc), at), (vec![0, 500, 1000], 1));
    same_line(&doc, &e.doc, 0, 1000, 0);
    // An odd length: the middle is half a tick off, and the line is still as near.
    let odd = song(&[c(0, 0.0, s(0.7)), p(1001, 1.0)]);
    let (e, ..) = add_point(&odd, id(&odd), 900, None, 0.5).unwrap();
    assert_eq!(ticks(&e.doc), vec![0, 500, 900, 1001]);
    for tick in (0..=1001).step_by(13) {
        assert!((value(&odd, tick) - value(&e.doc, tick)).abs() < 2e-3);
    }
}

#[test]
fn a_point_with_a_value_of_its_own_cuts_the_curve_too() {
    let doc = song(&[c(0, 0.0, bend(0.8)), p(1000, 1.0)]);
    let (e, new, at) = add_point(&doc, id(&doc), 400, Some(0.9), 0.5).unwrap();
    let points = e.doc.lane(new).unwrap().1.points.to_vec();
    assert_eq!(points[at].value, 0.9);
    assert!(!points[0].curve.is_line() && !points[1].curve.is_line());
    // A point that is there takes the value and keeps its curve.
    let (e, new, _) = add_point(&doc, id(&doc), 0, Some(0.5), 0.5).unwrap();
    assert_eq!(e.doc.lane(new).unwrap().1.points[0], c(0, 0.5, bend(0.8)));
}

#[test]
fn a_flat_line_keeps_its_curves_when_cut() {
    let mut points = vec![c(0, 0.4, bend(0.8)), p(1000, 0.4)];
    let at = cut_line(&mut points, false, 300);
    assert_eq!(
        points,
        vec![c(0, 0.4, bend(0.8)), c(300, 0.4, bend(0.8)), p(1000, 0.4)]
    );
    assert_eq!(at, 1);
    // Outside the points, and in steps.
    let mut points = vec![p(100, 0.4), p(200, 0.8)];
    assert_eq!(cut_line(&mut points, false, 50), 0);
    assert_eq!(cut_line(&mut points, false, 900), 3);
    assert_eq!(
        points,
        vec![p(50, 0.4), p(100, 0.4), p(200, 0.8), p(900, 0.8)]
    );
    let mut steps = vec![p(100, 0.4), p(200, 0.8)];
    cut_line(&mut steps, true, 150);
    assert_eq!(steps[1], p(150, 0.4));
}

#[test]
fn bending_a_line_is_one_step() {
    let doc = song(&[p(0, 0.0), p(1000, 1.0), p(2000, 0.5)]);
    let old = id(&doc);
    let (e, new) = set_curve(&doc, old, 1, s(0.5)).unwrap();
    assert_eq!(
        e.step,
        StepKind::SetAutoCurve {
            home: LaneHome::Track(T1),
            target: VOLUME
        }
    );
    assert_ne!(new, old);
    assert_eq!(e.doc.lane(new).unwrap().1.points[1].curve, s(0.5));
    assert_eq!(value(&e.doc, 500), 0.5, "the other line stays straight");
    let mut now = doc.clone();
    let mut h = History::new();
    h.apply(&mut now, e);
    assert_eq!(
        set_curve(&now, new, 1, s(0.5)).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        set_curve(&now, old, 1, s(0.2)).unwrap_err(),
        EditError::NoSuchPoint
    );
    assert_eq!(
        set_curve(&now, new, 2, s(0.2)).unwrap_err(),
        EditError::NoSuchPoint
    );
    assert_eq!(
        set_curve(&now, new, 9, s(0.2)).unwrap_err(),
        EditError::NoSuchPoint
    );
    h.undo(&mut now).unwrap();
    assert_eq!(held(&now), held(&doc));
    assert_eq!(id(&now), old, "undo gives the lane as it was, id and all");
}

#[test]
fn a_lane_of_steps_takes_no_curve() {
    let doc = add_lane(&Doc::new_default(), T1, AutoTarget::Mute, true)
        .unwrap()
        .0
        .doc;
    let put = [p(0, 0.0), p(100, 1.0)];
    let doc = put_points(&doc, T1, AutoTarget::Mute, &put).unwrap().0.doc;
    let lane = doc.track(T1).unwrap().lane(AutoTarget::Mute).unwrap().id;
    assert_eq!(
        set_curve(&doc, lane, 0, bend(0.5)).unwrap_err(),
        EditError::BadCurve
    );
    let curved = [c(50, 0.0, bend(0.5))];
    assert_eq!(
        put_points(&doc, T1, AutoTarget::Mute, &curved).unwrap_err(),
        EditError::BadCurve
    );
    let mut bad = doc.clone();
    let t = Arc::make_mut(&mut bad.tracks[0]);
    let mut l = Lane::clone(&t.automation[0]);
    l.points = vec![c(0, 0.0, bend(0.5)), p(100, 1.0)].into();
    t.automation[0] = Arc::new(l);
    assert!(bad.check_lanes().is_err());
}

#[test]
fn points_keep_their_curves_when_moved_and_when_a_neighbour_goes() {
    let doc = song(&[c(0, 0.0, bend(0.5)), c(1000, 1.0, s(0.3)), p(2000, 0.5)]);
    let (e, new, at) = move_points(&doc, id(&doc), &[1], 100, -0.1).unwrap();
    assert_eq!(at, vec![1]);
    let points = e.doc.lane(new).unwrap().1.points.to_vec();
    assert_eq!(points[1], c(1100, 0.9, s(0.3)));
    assert_eq!(points[0].curve, bend(0.5));
    let (e, new) = delete_points(&doc, id(&doc), &[1]).unwrap();
    let points = e.doc.lane(new).unwrap().1.points.to_vec();
    assert_eq!(points, vec![c(0, 0.0, bend(0.5)), p(2000, 0.5)]);
}

#[test]
fn writing_over_a_part_of_a_curve_leaves_the_rest_of_the_line() {
    for curve in [bend(0.9), s(0.9), s(-0.4)] {
        let doc = song(&[c(0, 0.1, curve), p(4000, 0.9)]);
        let pass = vec![p(1000, 0.5), p(1300, 0.55), p(1600, 0.5)];
        let new = write(&doc, T1, VOLUME, &[pass], 0.5).unwrap().0.doc;
        same_line(&doc, &new, 0, 999, 0);
        same_line(&doc, &new, 1601, 4000, 0);
        assert_eq!(value(&new, 1000), 0.5);
        assert_eq!(value(&new, 1600), 0.5);
        new.check_lanes().unwrap();
    }
}

#[test]
fn a_wave_goes_between_its_two_values_once_in_a_turn() {
    let doc = song(&[]);
    let (e, new, places) = insert_shape(
        &doc,
        id(&doc),
        Shape::Wave,
        BAR,
        2 * BAR,
        Q,
        (0.2, 0.8),
        0.5,
    )
    .unwrap();
    assert_eq!(
        e.step,
        StepKind::InsertAutoShape {
            home: LaneHome::Track(T1),
            target: VOLUME
        }
    );
    let d = &e.doc;
    d.check_lanes().unwrap();
    assert_ne!(new, id(&doc));
    // Before and after it the line is where the hand put it.
    assert_eq!(value(d, 0), 0.5);
    assert_eq!(value(d, BAR - 1), 0.5);
    assert_eq!(value(d, 2 * BAR), 0.5);
    assert_eq!(value(d, 9 * BAR), 0.5);
    for turn in 0..4 {
        let head = BAR + turn * Q;
        assert_eq!(value(d, head), 0.2, "turn {turn}");
        assert_eq!(value(d, head + Q / 2), 0.8);
        assert!((value(d, head + Q / 4) - 0.5).abs() < 1e-6);
        // Round like a sine wave, within 0.027 of its height.
        let sine = 0.5 - 0.3 * (std::f64::consts::PI / 4.0).cos() as f32;
        assert!((value(d, head + Q / 8) - sine).abs() < 0.027 * 0.6);
    }
    // The last tick of the stretch is just before the turn is over.
    assert!((value(d, 2 * BAR - 1) - 0.2).abs() < 1e-3);
    let points = lane(d).points.to_vec();
    assert_eq!(places, (1..points.len() - 1).collect::<Vec<_>>());
    assert_eq!(points[0].tick, BAR - 1);
    assert_eq!(points[points.len() - 1].tick, 2 * BAR);
}

#[test]
fn a_turn_the_stretch_ends_in_is_cut_there() {
    let doc = song(&[p(0, 1.0)]);
    // One turn and a quarter of the next.
    let end = 1000 + 5 * Q / 4;
    let wave = insert_shape(&doc, id(&doc), Shape::Wave, 1000, end, Q, (0.0, 1.0), 0.5);
    let wave = wave.unwrap().0.doc;
    assert!(
        (value(&wave, end - 1) - 0.5).abs() < 5e-3,
        "{}",
        value(&wave, end - 1)
    );
    assert_eq!(value(&wave, end), 1.0, "back on the line");
    assert_eq!(value(&wave, 999), 1.0);
    let saw = insert_shape(&doc, id(&doc), Shape::Saw, 1000, end, Q, (0.0, 1.0), 0.5);
    let saw = saw.unwrap().0.doc;
    assert_eq!(value(&saw, 1000), 0.0);
    assert_eq!(value(&saw, 1000 + Q - 1), 1.0);
    assert_eq!(
        value(&saw, 1000 + Q),
        0.0,
        "a jump: two points a tick apart"
    );
    assert!((value(&saw, end - 1) - 0.25).abs() < 2e-3);
    assert_eq!(value(&saw, end), 1.0);
    // An odd turn does not drift: the heads are counted from the start.
    let odd = insert_shape(
        &doc,
        id(&doc),
        Shape::Wave,
        0,
        31 * 100,
        31,
        (0.0, 1.0),
        0.5,
    );
    let odd = odd.unwrap().0.doc;
    for turn in 0..100 {
        assert_eq!(value(&odd, turn * 31), 0.0, "turn {turn}");
    }
}

#[test]
fn stairs_and_the_ramp_go_from_the_first_value_to_the_second() {
    let doc = song(&[p(0, 0.5), c(8 * BAR, 0.7, Curve::LINE)]);
    let stairs = insert_shape(
        &doc,
        id(&doc),
        Shape::Stairs,
        BAR,
        2 * BAR,
        Q,
        (0.8, 0.2),
        0.5,
    );
    let (e, _, places) = stairs.unwrap();
    assert_eq!(places.len(), 8);
    for (i, want) in [0.8, 0.6, 0.4, 0.2].into_iter().enumerate() {
        let head = BAR + i as u64 * Q;
        assert!((value(&e.doc, head) - want).abs() < 1e-6);
        assert!((value(&e.doc, head + Q - 1) - want).abs() < 1e-6, "flat");
    }
    same_line(&doc, &e.doc, 0, BAR - 1, 0);
    same_line(&doc, &e.doc, 2 * BAR, 8 * BAR, 0);
    let ramp = insert_shape(
        &doc,
        id(&doc),
        Shape::Ramp,
        BAR,
        2 * BAR,
        0,
        (0.0, 1.0),
        0.5,
    );
    let (e, _, places) = ramp.unwrap();
    assert_eq!(places, vec![2, 3]);
    assert_eq!(value(&e.doc, BAR), 0.0);
    assert_eq!(value(&e.doc, 2 * BAR - 1), 1.0);
    assert!((value(&e.doc, BAR + BAR / 2) - 0.5).abs() < 1e-3);
    same_line(&doc, &e.doc, 2 * BAR, 8 * BAR, 0);
    // The same shape again changes nothing.
    let again = insert_shape(
        &e.doc,
        id(&e.doc),
        Shape::Ramp,
        BAR,
        2 * BAR,
        0,
        (0.0, 1.0),
        0.5,
    );
    assert_eq!(again.unwrap_err(), EditError::Unchanged);
}

#[test]
fn a_shape_that_cannot_be_is_not_put_in() {
    let doc = song(&[p(0, 0.5)]);
    let l = id(&doc);
    let put = |shape, start, end, rate, values| {
        insert_shape(&doc, l, shape, start, end, rate, values, 0.5).map(|_| ())
    };
    let bad = Err(EditError::BadShape);
    assert_eq!(put(Shape::Wave, 100, 101, Q, (0.0, 1.0)), bad, "one tick");
    assert_eq!(put(Shape::Wave, 100, 50, Q, (0.0, 1.0)), bad);
    assert_eq!(put(Shape::Saw, 0, BAR, SHAPE_RATE_MIN - 1, (0.0, 1.0)), bad);
    assert_eq!(put(Shape::Saw, 0, BAR, 0, (0.0, 1.0)), bad);
    assert_eq!(put(Shape::Wave, 0, BAR, Q, (f32::NAN, 1.0)), bad);
    let long = SHAPE_RATE_MIN * SHAPE_TURNS_MAX;
    assert_eq!(
        put(Shape::Stairs, 0, long + 1, SHAPE_RATE_MIN, (0.0, 1.0)),
        bad
    );
    assert!(put(Shape::Stairs, 0, long, SHAPE_RATE_MIN, (0.0, 1.0)).is_ok());
    assert!(put(Shape::Ramp, 0, 2, 0, (0.0, 1.0)).is_ok());
    assert!(
        put(Shape::Wave, 0, u64::MAX, 1 << 60, (2.0, -1.0)).is_ok(),
        "ends with the song"
    );
    assert_eq!(
        insert_shape(&doc, LaneId(999), Shape::Ramp, 0, BAR, 0, (0.0, 1.0), 0.5).unwrap_err(),
        EditError::NoSuchPoint
    );
    // A lane of steps takes the stairs only, a point a stair.
    let steps = add_lane(&Doc::new_default(), T1, AutoTarget::Mute, true).unwrap();
    let (steps, lane) = (steps.0.doc, steps.1);
    let wave = insert_shape(&steps, lane, Shape::Wave, 0, BAR, Q, (0.0, 1.0), 0.0);
    assert_eq!(wave.unwrap_err(), EditError::BadShape);
    let (e, new, places) =
        insert_shape(&steps, lane, Shape::Stairs, 0, BAR, 2 * Q, (0.0, 1.0), 0.0).unwrap();
    assert_eq!(places, vec![0, 1]);
    e.doc.check_lanes().unwrap();
    assert_eq!(e.doc.lane(new).unwrap().1.value_at(2 * Q), Some(1.0));
}

#[test]
fn points_scale_together_and_stop_together() {
    let doc = song(&[c(0, 0.2, bend(0.5)), p(100, 0.4), p(200, 0.8), p(300, 0.1)]);
    let (e, new) = scale_points(&doc, id(&doc), &[0, 1, 2], 0.2, 0.5).unwrap();
    assert_eq!(
        e.step,
        StepKind::ScaleAutoPoints {
            home: LaneHome::Track(T1),
            target: VOLUME,
            count: 3
        }
    );
    let values = |d: &Doc, l: LaneId| -> Vec<f32> {
        d.lane(l)
            .unwrap()
            .1
            .points
            .iter()
            .map(|p| p.value)
            .collect()
    };
    let near = |a: Vec<f32>, b: [f32; 4]| {
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6), "{a:?}");
    };
    near(values(&e.doc, new), [0.2, 0.3, 0.5, 0.1]);
    assert_eq!(e.doc.lane(new).unwrap().1.points[0].curve, bend(0.5));
    // Twice as far would take the highest past the top: all stop where it gets there.
    let (e, new) = scale_points(&doc, id(&doc), &[0, 1, 2], 0.2, 2.0).unwrap();
    near(values(&e.doc, new), [0.2, 0.2 + 0.2 * 4.0 / 3.0, 1.0, 0.1]);
    // Around a value in the middle, down to a flat line; below 0 is 0.
    let (e, new) = scale_points(&doc, id(&doc), &[1, 2], 0.6, -3.0).unwrap();
    near(values(&e.doc, new), [0.2, 0.6, 0.6, 0.1]);
    assert_eq!(
        scale_points(&doc, id(&doc), &[1], 0.4, 3.0).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        scale_points(&doc, id(&doc), &[], 0.4, 3.0).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        scale_points(&doc, id(&doc), &[4], 0.4, 3.0).unwrap_err(),
        EditError::NoSuchPoint
    );
    assert_eq!(
        scale_points(&doc, id(&doc), &[0, 1], 0.4, f32::NAN).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn a_section_taken_out_of_a_curve_leaves_both_sides_of_the_line() {
    for curve in [bend(0.8), s(0.8)] {
        let doc = song(&[c(0, 0.0, curve), p(4 * BAR, 1.0)]);
        let out = sections::remove_time(&doc, BAR, 2 * BAR).unwrap();
        out.check_lanes().unwrap();
        same_line(&doc, &out, 0, BAR - 1, 0);
        for tick in (2 * BAR..=4 * BAR).step_by(97) {
            let (x, y) = (value(&doc, tick), value(&out, tick - BAR));
            assert!((x - y).abs() <= NEAR, "{curve:?} tick {tick}: {x} and {y}");
        }
        let put = sections::insert_time(&doc, BAR, 1).unwrap();
        put.check_lanes().unwrap();
        same_line(&doc, &put, 0, BAR - 1, 0);
        same_line(&doc, &put, BAR, 4 * BAR, BAR);
        assert_eq!(
            value(&put, BAR + BAR / 2),
            value(&doc, BAR),
            "held over the empty bar"
        );
        let twice = sections::duplicate_range(&doc, BAR, 2 * BAR).unwrap();
        twice.check_lanes().unwrap();
        same_line(&doc, &twice, 0, 2 * BAR - 1, 0);
        same_line(&doc, &twice, BAR, 4 * BAR, BAR);
    }
}

#[test]
fn a_fade_out_keeps_the_curve_before_it() {
    let take = crate::NewTake {
        origin: 0,
        length: 8 * BAR,
        notes: Vec::new(),
        controls: Vec::new(),
    };
    let doc = crate::edit::add_recording(&Doc::new_default(), T1, vec![take], 0);
    let doc = add_lane(&doc.unwrap().0.doc, LaneHome::Master, VOLUME, false)
        .unwrap()
        .0
        .doc;
    let put = [c(0, 0.2, bend(0.8)), p(8 * BAR, 0.8)];
    let doc = put_points(&doc, LaneHome::Master, VOLUME, &put)
        .unwrap()
        .0
        .doc;
    let faded = add_fade_out(&doc, 4).unwrap().doc;
    let (old, new) = (&doc.master_lanes[0], &faded.master_lanes[0]);
    for tick in (0..4 * BAR).step_by(101) {
        let (x, y) = (old.value_at(tick).unwrap(), new.value_at(tick).unwrap());
        assert!((x - y).abs() <= NEAR, "tick {tick}: {x} and {y}");
    }
    assert_eq!(new.value_at(8 * BAR), Some(0.0));
}
