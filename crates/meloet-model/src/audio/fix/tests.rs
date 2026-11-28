use std::sync::Arc;

use super::*;
use crate::arrange::split_clips;
use crate::audio::clips::{ImportPlan, ImportedAudio, import_audio};
use crate::audio::stretch::set_source_tempo;
use crate::history::History;
use crate::song::Song;
use crate::time::{TICKS_PER_QUARTER, Tempo};
use crate::{NewAudio, TrackId};

const BAR: u64 = 4 * TICKS_PER_QUARTER;

/// The default song with a file of four seconds brought in at bar 2. Returns the clip's id.
fn doc() -> (Doc, ClipId) {
    let song = Song::new_default();
    let file = ImportedAudio {
        audio: NewAudio {
            uid: [5; 16],
            file: "歌.wav".to_owned(),
            frames: 4 * 44_100,
            sample_rate: 44_100,
            channels: 1,
            bits: Some(16),
        },
        sha256: [3; 32],
        name: "歌".to_owned(),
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

fn fix(from: u64, to: u64, cents: i16, flatten: u8) -> BlobFix {
    BlobFix {
        from,
        to,
        cents,
        flatten,
    }
}

#[test]
fn which_fixes_can_be() {
    assert!(fixes_are_valid(&[]));
    assert!(fixes_are_valid(&[fix(0, 10, 100, 0), fix(10, 20, 0, 1)]));
    assert!(fixes_are_valid(&[fix(0, 10, -1200, 100)]));
    // One that changes nothing, an empty one, values out of range.
    assert!(!fixes_are_valid(&[fix(0, 10, 0, 0)]));
    assert!(!fixes_are_valid(&[fix(10, 10, 100, 0)]));
    assert!(!fixes_are_valid(&[fix(0, 10, 1201, 0)]));
    assert!(!fixes_are_valid(&[fix(0, 10, -1201, 0)]));
    assert!(!fixes_are_valid(&[fix(0, 10, 0, 101)]));
    // Out of order, one over another.
    assert!(!fixes_are_valid(&[fix(10, 20, 100, 0), fix(0, 10, 100, 0)]));
    assert!(!fixes_are_valid(&[fix(0, 11, 100, 0), fix(10, 20, 100, 0)]));
}

#[test]
fn fixing_makes_a_new_take_in_the_same_place_and_is_one_step() {
    let (doc, clip) = doc();
    let old = shown(&doc, clip);
    assert!(old.fixes.is_empty());
    let fixes = vec![fix(1000, 9000, -100, 0), fix(20_000, 30_000, 0, 60)];

    let (e, id) = fix_pitch(&doc, clip, old.id, fixes.clone()).unwrap();
    assert_eq!(e.step, StepKind::FixPitch { clip });
    let new = shown(&e.doc, clip);
    assert_eq!(new.id, id);
    assert_ne!(new.id, old.id);
    assert_eq!(id.0, doc.next_id);
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    assert_eq!(new.fixes, fixes);
    assert!(Arc::ptr_eq(&new.source, &old.source));
    assert_eq!((new.first_frame, new.frames), (old.first_frame, old.frames));
    assert_eq!(new.sync, old.sync);
    // The old take is as it was, and the clip is where it was with as many takes.
    assert!(old.fixes.is_empty());
    let (_, before) = doc.clip(clip).unwrap();
    let (_, after) = e.doc.clip(clip).unwrap();
    assert_eq!(after.takes.len(), before.takes.len());
    assert_eq!(after.active, before.active);
    assert_eq!(after.active_zero(), before.active_zero());
    assert_eq!((after.start, after.end), (before.start, before.end));
    assert_eq!(after.takes.shape(), before.takes.shape());

    // The same fixes again are no step.
    assert_eq!(
        fix_pitch(&e.doc, clip, id, fixes.clone()).unwrap_err(),
        EditError::Unchanged
    );
    // The take the fixes were made for is not the shown one any more: nothing.
    assert_eq!(
        fix_pitch(&e.doc, clip, old.id, Vec::new()).unwrap_err(),
        EditError::NoSuchTake(0)
    );
    // Taking every fix away is a step too, with one more id.
    let (none, next) = fix_pitch(&e.doc, clip, id, Vec::new()).unwrap();
    assert_eq!(next.0, id.0 + 1);
    assert!(shown(&none.doc, clip).fixes.is_empty());

    // Undo brings the old take back, redo the new one.
    let mut now = doc.clone();
    let mut history = History::new();
    history.apply(&mut now, e);
    assert_eq!(history.undo(&mut now), Some(StepKind::FixPitch { clip }));
    assert!(Arc::ptr_eq(&shown(&now, clip), &old));
    history.redo(&mut now);
    assert_eq!(shown(&now, clip).fixes, fixes);
}

#[test]
fn what_cannot_be_fixed() {
    let (doc, clip) = doc();
    let take = shown(&doc, clip).id;
    assert_eq!(
        fix_pitch(&doc, ClipId(999), take, Vec::new()).unwrap_err(),
        EditError::NoSuchClip(ClipId(999))
    );
    assert_eq!(
        fix_pitch(&doc, clip, take, Vec::new()).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        fix_pitch(&doc, clip, take, vec![fix(0, 10, 0, 0)]).unwrap_err(),
        EditError::BadTake(0)
    );
    assert_eq!(
        fix_pitch(&doc, clip, take, vec![fix(5, 10, 50, 0), fix(0, 6, 50, 0)]).unwrap_err(),
        EditError::BadTake(0)
    );
}

#[test]
fn the_fixes_stay_with_the_take_through_a_split_and_a_typed_tempo() {
    let (doc, clip) = doc();
    let take = shown(&doc, clip).id;
    let fixes = vec![fix(1000, 9000, 200, 30)];
    let (e, id) = fix_pitch(&doc, clip, take, fixes.clone()).unwrap();

    // Both halves of a split clip show the fixed take.
    let (_, c) = e.doc.clip(clip).unwrap();
    let track: TrackId = e.doc.clip(clip).unwrap().0.id;
    let split = split_clips(&e.doc, &[clip], c.start + BAR / 2).unwrap();
    let halves: Vec<_> = (split.edit.doc.tracks.iter())
        .filter(|t| t.id == track)
        .flat_map(|t| t.clips.iter())
        .collect();
    assert_eq!(halves.len(), 2);
    for half in halves {
        let shown = &half.active_audio().unwrap().take;
        assert_eq!((shown.id, &shown.fixes), (id, &fixes));
    }

    // 「この音のテンポ」 makes another take of the same audio: the fixes go with it.
    let tempo = Tempo::from_centi(9_600).unwrap();
    let (e, _) = set_source_tempo(&e.doc, clip, tempo).unwrap();
    assert_eq!(shown(&e.doc, clip).fixes, fixes);
}
