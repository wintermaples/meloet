use std::sync::Arc;

use super::*;
use crate::NewAudio;
use crate::audio::AudioTake;
use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use crate::audio::warp::{WarpMap, warp_is_valid, warp_tidied};
use crate::history::History;
use crate::song::Song;
use crate::time::TICKS_PER_QUARTER;

const BAR: u64 = 4 * TICKS_PER_QUARTER;
const RATE: u64 = 44_100;

/// Three notes with silence between, then two that touch, then one more after silence.
const BLOBS: [BlobSpan; 6] = [
    (10_000, 20_000),
    (30_000, 40_000),
    (50_000, 60_000),
    (60_000, 64_000),
    (64_000, 80_000),
    (90_000, 99_000),
];

fn m(src: u64, at: u64) -> WarpMarker {
    WarpMarker { src, at }
}

fn at(markers: &[WarpMarker], src: u64) -> f64 {
    WarpMap::new(markers, 1.0).at_of(src as f64)
}

fn doc() -> (Doc, ClipId) {
    let song = Song::new_default();
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "うた.wav".to_owned(),
            frames: 4 * RATE,
            sample_rate: RATE as u32,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "うた".to_owned(),
    };
    let (e, made) = import_audio(
        &song.doc,
        vec![file],
        ImportPlan::Separate,
        BAR,
        crate::Language::Ja,
    )
    .unwrap();
    (e.doc, made[0].clip)
}

fn shown(doc: &Doc, clip: ClipId) -> Arc<AudioTake> {
    let (_, c) = doc.clip(clip).unwrap();
    c.active_audio().unwrap().take.clone()
}

#[test]
fn a_whole_blob_keeps_its_length_and_the_heads_beside_it_hold() {
    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Whole, 1500).unwrap();
    assert_eq!(went, 1500);
    assert!(warp_is_valid(&out));
    assert_eq!(at(&out, 30_000), 31_500.0);
    assert_eq!(at(&out, 40_000), 41_500.0);
    assert_eq!(at(&out, 35_000), 36_500.0);
    // The head before and the head after sound where they did; so does everything
    // outside them.
    for src in [0, 10_000, 50_000, 55_000, 99_000] {
        assert_eq!(at(&out, src), src as f64, "{src}");
    }
    // The end of the blob before is no marker: it goes with the stretch.
    assert_eq!(at(&out, 20_000), 20_000.0 + 1500.0 / 2.0);
}

#[test]
fn a_drag_stops_at_twice_and_at_half_the_speed() {
    // To the right: the 10 000 frames up to the next head can sound in 5 000 at least.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Whole, 1_000_000).unwrap();
    assert_eq!(went, 5000);
    assert!(warp_is_valid(&out));
    // To the left: the 20 000 frames from the head before can sound in 10 000 at least.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Whole, -1_000_000).unwrap();
    assert_eq!(went, -10_000);
    assert!(warp_is_valid(&out));
    assert_eq!(at(&out, 30_000), 20_000.0);
}

#[test]
fn the_first_blob_takes_what_is_before_it_along() {
    let (out, went) = blobs_shifted(&[], &BLOBS, &[0], BlobPart::Whole, -3000).unwrap();
    assert_eq!(went, -3000);
    assert_eq!(at(&out, 10_000), 7000.0);
    assert_eq!(at(&out, 4000), 1000.0);
    assert_eq!(at(&out, 30_000), 30_000.0);
    // Never before the file's own frame 0 as a marker's place.
    let (_, went) = blobs_shifted(&[], &BLOBS, &[0], BlobPart::Whole, -50_000).unwrap();
    assert_eq!(went, -10_000);
}

#[test]
fn the_last_blob_takes_what_is_after_it_along() {
    let (out, went) = blobs_shifted(&[], &BLOBS, &[5], BlobPart::Whole, 2000).unwrap();
    assert_eq!(went, 2000);
    assert_eq!(at(&out, 99_000), 101_000.0);
    assert_eq!(at(&out, 120_000), 122_000.0);
    assert_eq!(at(&out, 64_000), 64_000.0);
}

#[test]
fn a_blob_that_touches_the_next_moves_its_head_too() {
    // Blob 2 ends where blob 3 starts: as a whole it takes that head along, and the head
    // of blob 4 holds.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[2], BlobPart::Whole, 1000).unwrap();
    assert_eq!(went, 1000);
    assert_eq!(at(&out, 50_000), 51_000.0);
    assert_eq!(at(&out, 60_000), 61_000.0);
    assert_eq!(at(&out, 64_000), 64_000.0);
    assert_eq!(at(&out, 30_000), 30_000.0);
}

#[test]
fn chosen_blobs_next_to_each_other_move_as_one_piece() {
    let (out, went) = blobs_shifted(&[], &BLOBS, &[0, 1], BlobPart::Whole, 2000).unwrap();
    assert_eq!(went, 2000);
    for src in [10_000, 20_000, 25_000, 30_000, 40_000] {
        assert_eq!(at(&out, src), src as f64 + 2000.0, "{src}");
    }
    assert_eq!(at(&out, 50_000), 50_000.0);
    // Two that are not neighbours: each moves, the head between them holds.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[0, 2], BlobPart::Whole, -1000).unwrap();
    assert_eq!(went, -1000);
    assert_eq!(at(&out, 10_000), 9000.0);
    assert_eq!(at(&out, 20_000), 19_000.0);
    assert_eq!(at(&out, 30_000), 30_000.0);
    assert_eq!(at(&out, 50_000), 49_000.0);
    assert_eq!(at(&out, 60_000), 59_000.0);
    assert_eq!(at(&out, 64_000), 64_000.0);
}

#[test]
fn everything_that_moves_together_stops_together() {
    // Blob 3 (4 000 frames up to the next head) allows 2 000 to the right; blob 0 would
    // allow more.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[0, 3], BlobPart::Head, 9000).unwrap();
    assert_eq!(went, 2000);
    assert_eq!(at(&out, 10_000), 12_000.0);
    assert_eq!(at(&out, 60_000), 62_000.0);
}

#[test]
fn a_head_alone_and_an_end_alone() {
    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Head, -2000).unwrap();
    assert_eq!(went, -2000);
    assert_eq!(at(&out, 30_000), 28_000.0);
    // The blob and the silence after it take it up, evenly, up to the next head.
    assert_eq!(at(&out, 50_000), 50_000.0);
    assert_eq!(at(&out, 40_000), 39_000.0);
    assert_eq!(at(&out, 10_000), 10_000.0);

    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::End, 3000).unwrap();
    assert_eq!(went, 3000);
    assert_eq!(at(&out, 30_000), 30_000.0);
    assert_eq!(at(&out, 40_000), 43_000.0);
    assert_eq!(at(&out, 50_000), 50_000.0);
    // The end of a blob the next one touches is that one's head: the blob after holds.
    let (out, _) = blobs_shifted(&[], &BLOBS, &[2], BlobPart::End, 1000).unwrap();
    assert_eq!(at(&out, 50_000), 50_000.0);
    assert_eq!(at(&out, 60_000), 61_000.0);
    assert_eq!(at(&out, 64_000), 64_000.0);
}

#[test]
fn a_marker_that_is_there_holds() {
    // Blob 1 was moved before; its end is a marker, so its head alone stops against it.
    let (before, _) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Whole, 1000).unwrap();
    let before = warp_tidied(&before);
    let (out, went) = blobs_shifted(&before, &BLOBS, &[1], BlobPart::Head, 100_000).unwrap();
    assert_eq!(went, 5000);
    assert_eq!(at(&out, 30_000), 36_000.0);
    assert_eq!(at(&out, 40_000), 41_000.0);
    // Dragged back by what it was moved, as a whole: nothing is left.
    let (back, went) = blobs_shifted(&before, &BLOBS, &[1], BlobPart::Whole, -1000).unwrap();
    assert_eq!(went, -1000);
    assert!(warp_tidied(&back).is_empty());
}

#[test]
fn what_cannot_be_a_drag() {
    assert!(blobs_shifted(&[], &BLOBS, &[6], BlobPart::Whole, 10).is_none());
    assert!(blobs_shifted(&[], &BLOBS, &[2, 1], BlobPart::Whole, 10).is_none());
    assert!(blobs_shifted(&[], &[(5, 5)], &[0], BlobPart::Whole, 10).is_none());
    assert!(blobs_shifted(&[], &[(0, 10), (5, 20)], &[0], BlobPart::Whole, 10).is_none());
    // Nothing chosen, or no distance: the map stays.
    let (out, went) = blobs_shifted(&[], &BLOBS, &[], BlobPart::Whole, 10).unwrap();
    assert_eq!((warp_tidied(&out), went), (vec![], 10));
    let (out, went) = blobs_shifted(&[], &BLOBS, &[1], BlobPart::Whole, 0).unwrap();
    assert_eq!((warp_tidied(&out), went), (vec![], 0));
}

#[test]
fn a_stretch_past_the_limit_moves_only_towards_it() {
    // Read from a file: 10 000 frames sound in 3 000, more than twice as fast.
    let read = [m(20_000, 20_000), m(30_000, 23_000), m(40_000, 33_000)];
    let (out, went) = warp_shifted(&read, &[(30_000, 30_000)], &[], -500);
    assert_eq!(went, 0);
    assert_eq!(out, read);
    let (out, went) = warp_shifted(&read, &[(30_000, 30_000)], &[], 1000);
    assert_eq!(went, 1000);
    assert_eq!(out[1], m(30_000, 24_000));
}

#[test]
fn a_head_goes_to_its_place_with_its_blob_when_the_silence_takes_it_up() {
    let out = heads_placed(&[], &BLOBS, &[(1, 29_000)]).unwrap();
    assert!(warp_is_valid(&out));
    assert_eq!(at(&out, 30_000), 29_000.0);
    assert_eq!(at(&out, 40_000), 39_000.0);
    assert_eq!(at(&out, 10_000), 10_000.0);
    assert_eq!(at(&out, 50_000), 50_000.0);
}

#[test]
fn a_head_goes_alone_when_its_blob_touches_the_next() {
    let out = heads_placed(&[], &BLOBS, &[(2, 51_000)]).unwrap();
    assert_eq!(at(&out, 50_000), 51_000.0);
    // The head of blob 3, which is the end of blob 2, holds.
    assert_eq!(at(&out, 60_000), 60_000.0);
    assert_eq!(at(&out, 30_000), 30_000.0);
}

#[test]
fn a_head_goes_alone_when_the_silence_is_too_short_for_the_whole_blob() {
    // 1 000 frames of silence before the next head: as a whole the blob can go 500 to the
    // right; its head alone goes all the way.
    let blobs = [(10_000, 29_000), (30_000, 40_000)];
    let out = heads_placed(&[], &blobs, &[(0, 14_000)]).unwrap();
    assert!(warp_is_valid(&out));
    assert_eq!(at(&out, 10_000), 14_000.0);
    assert_eq!(at(&out, 30_000), 30_000.0);
}

#[test]
fn heads_that_block_each_other_get_there_in_a_later_round() {
    // Blob 3 is 4 000 frames long: its head can go 2 000 to the right while the head of
    // blob 4 has not moved; once that one moved by 3 000 too, the rest fits.
    let targets = [(3, 63_000), (4, 67_000)];
    let out = heads_placed(&[], &BLOBS, &targets).unwrap();
    assert!(warp_is_valid(&out));
    assert_eq!(at(&out, 60_000), 63_000.0);
    assert_eq!(at(&out, 64_000), 67_000.0);
    assert_eq!(at(&out, 50_000), 50_000.0);
    assert_eq!(at(&out, 90_000), 90_000.0);
}

#[test]
fn a_head_that_cannot_get_there_goes_as_far_as_it_fits() {
    let out = heads_placed(&[], &BLOBS, &[(1, 100_000)]).unwrap();
    assert!(warp_is_valid(&out));
    // Up to the next head 20 000 frames, in 10 000 at least.
    assert_eq!(at(&out, 30_000), 40_000.0);
    assert_eq!(at(&out, 50_000), 50_000.0);
    assert!(heads_placed(&[], &BLOBS, &[(9, 0)]).is_none());
    // A head that is where it is to be: nothing.
    let out = heads_placed(&[], &BLOBS, &[(1, 30_000)]).unwrap();
    assert!(warp_tidied(&out).is_empty());
}

#[test]
fn heads_are_matched_in_order_to_the_nearest() {
    let lead = [1.00, 2.00, 3.00, 4.00];
    // Each a little off.
    assert_eq!(
        match_heads(&[1.03, 1.96, 3.05, 4.01], &lead, 0.15),
        vec![Some(0), Some(1), Some(2), Some(3)]
    );
    // One the lead does not have (2.5), one too far (3.3), one the double does not have.
    assert_eq!(
        match_heads(&[1.03, 2.5, 3.3], &lead, 0.15),
        vec![Some(0), None, None]
    );
    // Two of the double near one of the lead: the nearer gets it, no head is shared.
    assert_eq!(match_heads(&[1.90, 2.04], &lead, 0.15), vec![None, Some(1)]);
    // Two near two, crossing is not possible: each keeps its order.
    assert_eq!(
        match_heads(&[2.10, 2.12], &[2.0, 2.2], 0.15),
        vec![Some(0), Some(1)]
    );
    assert_eq!(match_heads(&[], &lead, 0.15), Vec::<Option<usize>>::new());
    assert_eq!(match_heads(&[1.0], &[], 0.15), vec![None]);
    assert_eq!(match_heads(&[1.0], &[1.0], f64::NAN), vec![None]);
    // Exactly as far as the reach still counts.
    assert_eq!(match_heads(&[1.0], &[1.5], 0.5), vec![Some(0)]);
}

#[test]
fn a_drag_is_one_step_with_a_new_take() {
    let (doc, clip) = doc();
    let old = shown(&doc, clip);
    let (e, id) = move_blobs(&doc, clip, old.id, &BLOBS, &[1], BlobPart::Whole, 1500).unwrap();
    assert_eq!(e.step, StepKind::MoveVoiceTime { clip });
    let new = shown(&e.doc, clip);
    assert_eq!(new.id, id);
    assert_ne!(new.id, old.id);
    assert_eq!((new.first_frame, new.frames), (old.first_frame, old.frames));
    assert_eq!(
        new.warp,
        vec![
            m(10_000, 10_000),
            m(30_000, 31_500),
            m(40_000, 41_500),
            m(50_000, 50_000)
        ]
    );
    // The old take is as it was.
    assert!(old.warp.is_empty());

    let mut history = History::new();
    let mut now = doc.clone();
    history.apply(&mut now, e.clone());
    assert_eq!(shown(&now, clip).id, id);
    history.undo(&mut now).unwrap();
    assert_eq!(shown(&now, clip).id, old.id);
    history.redo(&mut now).unwrap();
    assert_eq!(shown(&now, clip).warp, new.warp);

    // An old id does nothing; neither does a drag that ends where it began.
    assert_eq!(
        move_blobs(&e.doc, clip, old.id, &BLOBS, &[1], BlobPart::Whole, 10).unwrap_err(),
        EditError::NoSuchTake(0)
    );
    assert_eq!(
        move_blobs(&e.doc, clip, id, &BLOBS, &[1], BlobPart::Whole, 0).unwrap_err(),
        EditError::Unchanged
    );
    // Back where it was sung: the take has no warp again (and another id).
    let (back, _) = move_blobs(&e.doc, clip, id, &BLOBS, &[1], BlobPart::Whole, -1500).unwrap();
    assert!(shown(&back.doc, clip).warp.is_empty());
}

#[test]
fn heads_to_the_beat_and_to_the_lead_are_steps_of_their_own() {
    let (doc, clip) = doc();
    let take = shown(&doc, clip).id;
    let (e, _) = place_heads(&doc, clip, take, &BLOBS, &[(1, 29_000)], HeadsTo::Beat).unwrap();
    assert_eq!(e.step, StepKind::SnapVoice { clip });
    let (e, _) = place_heads(&doc, clip, take, &BLOBS, &[(1, 29_000)], HeadsTo::Lead).unwrap();
    assert_eq!(e.step, StepKind::AlignVoice { clip });
    assert_eq!(
        place_heads(&doc, clip, take, &BLOBS, &[(1, 30_000)], HeadsTo::Beat).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        place_heads(&doc, clip, take, &BLOBS, &[], HeadsTo::Lead).unwrap_err(),
        EditError::Unchanged
    );
}
