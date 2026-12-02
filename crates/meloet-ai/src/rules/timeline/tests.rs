//! The timeline rules on a song alone: where a tempo and a marker go, and what is refused.

use meloet_core::ai::{AiRefusal, RuleView};
use meloet_model::history::StepKind;
use meloet_model::{Doc, MAX_TICK, Tempo};

use super::*;

/// A bar and a beat of the song a person starts from (4/4).
const BAR: u64 = 7_680;
const BEAT: u64 = 1_920;

fn bpm(bpm: f64) -> Tempo {
    Tempo::from_bpm(bpm).expect("a tempo")
}

/// The ticks and tempos of the tempo changes after the head.
fn changes(doc: &Doc) -> Vec<(u64, Tempo)> {
    (doc.timeline.tempo_points.iter())
        .map(|p| (p.tick, p.tempo))
        .collect()
}

#[test]
fn a_tempo_near_the_head_is_the_songs_and_elsewhere_a_change_on_the_nearest_beat() {
    let doc = Doc::new_default();
    let view = RuleView::of(&doc);
    for tick in [0, BEAT / 2 - 1] {
        let edit = tempo_from(&view, tick, 128.5).expect("set");
        assert_eq!(edit.doc.timeline.tempo, bpm(128.5));
        assert!(changes(&edit.doc).is_empty());
        assert!(
            matches!(edit.step, StepKind::Tempo { .. }),
            "{:?}",
            edit.step
        );
    }
    for (tick, at) in [
        (4 * BAR + BEAT / 2 - 1, 4 * BAR),
        (4 * BAR + BEAT / 2, 4 * BAR + BEAT),
        (4 * BAR + BEAT + 1, 4 * BAR + BEAT),
    ] {
        let edit = tempo_from(&view, tick, 140.0).expect("set");
        assert_eq!(changes(&edit.doc), [(at, bpm(140.0))], "{tick}");
        assert_eq!(edit.doc.timeline.tempo, doc.timeline.tempo);
    }
    // On a change that is there, that one takes the tempo.
    let edit = tempo_from(&view, 4 * BAR, 140.0).expect("set");
    let view = RuleView::of(&edit.doc);
    let again = tempo_from(&view, 4 * BAR + 10, 90.0).expect("set");
    assert_eq!(changes(&again.doc), [(4 * BAR, bpm(90.0))]);
}

#[test]
fn the_tempo_it_has_is_no_change_and_one_meloet_cannot_play_is_refused() {
    let doc = Doc::new_default();
    let view = RuleView::of(&doc);
    let now = doc.timeline.tempo.bpm();
    assert_eq!(tempo_from(&view, 0, now).unwrap_err(), AiRefusal::Unchanged);
    for wrong in [29.99, 300.01, f64::NAN, -1.0] {
        let refused = tempo_from(&view, 4 * BAR, wrong);
        assert_eq!(refused.unwrap_err(), AiRefusal::BadTempo, "{wrong}");
    }
}

#[test]
fn a_place_past_the_song_meloet_can_hold_is_its_end() {
    let doc = Doc::new_default();
    let view = RuleView::of(&doc);
    let edit = tempo_from(&view, u64::MAX, 60.0).expect("set");
    let last = changes(&edit.doc)[0].0;
    assert!(last <= MAX_TICK && MAX_TICK - last < BEAT, "{last}");
    let edit = marker_at(&view, u64::MAX, "End").expect("added");
    assert_eq!(edit.doc.markers[0].tick, last);
}

#[test]
fn a_marker_goes_on_the_nearest_beat_with_its_name_trimmed() {
    let doc = Doc::new_default();
    let edit = marker_at(&RuleView::of(&doc), 2 * BAR + BEAT / 2, "  サビ ").expect("added");
    assert!(
        matches!(edit.step, StepKind::AddMarker { .. }),
        "{:?}",
        edit.step
    );
    let marker = &edit.doc.markers[0];
    assert_eq!(
        (marker.tick, marker.name.as_str()),
        (2 * BAR + BEAT, "サビ")
    );
    // Another at the same place is a marker of its own.
    let again = marker_at(&RuleView::of(&edit.doc), 2 * BAR + BEAT, "サビ").expect("added");
    assert_eq!(again.doc.markers.len(), 2);
    assert_ne!(again.doc.markers[0].id, again.doc.markers[1].id);
    // No name, no marker.
    let empty = marker_at(&RuleView::of(&doc), 0, "  ");
    assert_eq!(empty.unwrap_err(), AiRefusal::Unchanged);
}

#[test]
fn each_ask_is_named_as_the_tools_say_it() {
    assert_eq!(set_tempo(0, 90.0).name(), "set the tempo");
    assert_eq!(add_marker(0, "A".into()).name(), "add a marker");
}
