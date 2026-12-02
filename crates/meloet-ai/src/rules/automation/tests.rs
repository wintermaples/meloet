//! The automation rules on a song alone: where points go, and what is refused.

use meloet_core::ai::{AiRefusal, RuleView};
use meloet_model::history::StepKind;
use meloet_model::{AutoPoint, AutoTarget, Doc, MAX_TICK, TrackId};

use super::*;

/// A bar of the song a person starts from (4/4).
const BAR: u64 = 7_680;
/// A bar, as far as points move.
const ALONG: i64 = BAR as i64;

/// The song a person starts from with a volume lane on its track, points at bars 1, 2 and 3.
/// Returns the track's id.
fn song() -> (Doc, u32) {
    let doc = Doc::new_default();
    let track = doc.tracks[0].id;
    let (lane, _) = auto_edit::add_lane(&doc, track, AutoTarget::Volume, false).expect("a lane");
    let points = [(0, 0.2), (BAR, 0.5), (2 * BAR, 0.8)].map(|(t, v)| AutoPoint::new(t, v));
    let (put, _) =
        auto_edit::put_points(&lane.doc, track, AutoTarget::Volume, &points).expect("the points");
    (put.doc, track.0)
}

/// The ticks and values of the volume lane of `track`.
fn points(doc: &Doc, track: u32) -> Vec<(u64, f32)> {
    let lane = doc.track(TrackId(track)).unwrap().lane(AutoTarget::Volume);
    (lane.expect("the lane").points.iter())
        .map(|p| (p.tick, p.value))
        .collect()
}

#[test]
fn points_go_in_by_their_ticks_and_one_on_the_tick_of_another_takes_its_place() {
    let (doc, track) = song();
    let put = [AutoPoint::new(BAR / 2, 0.3), AutoPoint::new(BAR, 1.0)];
    let edit = put_points(&RuleView::of(&doc), track, AutoTarget::Volume, &put).expect("written");
    assert!(
        matches!(edit.step, StepKind::WriteAutomation { .. }),
        "{:?}",
        edit.step
    );
    assert_eq!(
        points(&edit.doc, track),
        [(0, 0.2), (BAR / 2, 0.3), (BAR, 1.0), (2 * BAR, 0.8)]
    );
    // The same points again: no change.
    let again = put_points(&RuleView::of(&edit.doc), track, AutoTarget::Volume, &put);
    assert_eq!(again.unwrap_err(), AiRefusal::Unchanged);
}

#[test]
fn points_move_together_and_stop_together_at_the_songs_head_and_at_0_and_1() {
    let (doc, track) = song();
    let view = RuleView::of(&doc);
    let edit = moved(&view, track, AutoTarget::Volume, &[1, 2], ALONG / 4, 0.1).expect("moved");
    assert!(matches!(
        edit.step,
        StepKind::MoveAutoPoints { count: 2, .. }
    ));
    let moved_points = points(&edit.doc, track);
    assert_eq!(moved_points[0], (0, 0.2));
    assert_eq!(
        (moved_points[1].0, moved_points[2].0),
        (BAR + BAR / 4, 2 * BAR + BAR / 4)
    );
    assert!((moved_points[1].1 - 0.6).abs() < 1e-6 && (moved_points[2].1 - 0.9).abs() < 1e-6);

    let edit = moved(&view, track, AutoTarget::Volume, &[1], -3 * ALONG, 1.0).expect("moved");
    assert_eq!(points(&edit.doc, track), [(0, 1.0), (2 * BAR, 0.8)]);
    // Nothing that can move.
    let still = moved(&view, track, AutoTarget::Volume, &[0], -ALONG, 0.0);
    assert_eq!(still.unwrap_err(), AiRefusal::Unchanged);
}

#[test]
fn points_are_deleted_by_their_numbers_from_0() {
    let (doc, track) = song();
    let edit = deleted(&RuleView::of(&doc), track, AutoTarget::Volume, &[2, 0, 2]).expect("gone");
    assert!(matches!(
        edit.step,
        StepKind::DeleteAutoPoints { count: 2, .. }
    ));
    assert_eq!(points(&edit.doc, track), [(BAR, 0.5)]);
}

#[test]
fn a_point_that_is_not_there_a_lane_that_is_not_there_or_a_wrong_track_is_refused() {
    let (doc, track) = song();
    let view = RuleView::of(&doc);
    let volume = AutoTarget::Volume;
    let gone = moved(&view, track, volume, &[1, 3], ALONG, 0.0);
    assert_eq!(gone.unwrap_err(), AiRefusal::NoSuchPoint);
    assert_eq!(
        deleted(&view, track, volume, &[3]).unwrap_err(),
        AiRefusal::NoSuchPoint
    );

    let one = [AutoPoint::new(0, 0.5)];
    for refused in [
        put_points(&view, track, AutoTarget::Pan, &one),
        moved(&view, track, AutoTarget::Pan, &[0], ALONG, 0.0),
        deleted(&view, track, AutoTarget::Pan, &[0]),
    ] {
        assert_eq!(refused.unwrap_err(), AiRefusal::NoSuchLane);
    }
    let wrong = track + 1_000;
    for refused in [
        put_points(&view, wrong, volume, &one),
        moved(&view, wrong, volume, &[0], ALONG, 0.0),
        deleted(&view, wrong, volume, &[0]),
    ] {
        assert_eq!(refused.unwrap_err(), AiRefusal::NoSuchTrack(wrong));
    }
}

#[test]
fn a_point_past_the_song_meloet_can_hold_is_put_at_its_end() {
    let (doc, track) = song();
    let far = [AutoPoint::new(u64::MAX, 0.4)];
    let edit = put_points(&RuleView::of(&doc), track, AutoTarget::Volume, &far).expect("written");
    assert_eq!(points(&edit.doc, track).last(), Some(&(MAX_TICK, 0.4)));
}

#[test]
fn each_ask_is_named_as_the_tools_say_it() {
    let volume = AutoTarget::Volume;
    assert_eq!(write(1, volume, vec![]).name(), "write automation");
    assert_eq!(
        move_points(1, volume, vec![0], 1, 0.0).name(),
        "move automation points"
    );
    assert_eq!(
        delete(1, volume, vec![0]).name(),
        "delete automation points"
    );
}
