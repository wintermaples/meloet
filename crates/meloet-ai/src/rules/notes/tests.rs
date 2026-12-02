//! The note rules on a song alone: what they write, what they tell, and what they refuse.

use meloet_core::ai::{AiNoteWhy, AiRefusal, RuleView};
use meloet_model::history::StepKind;
use meloet_model::{ClipEdge, ClipId, Doc, Edit, Language, Made, Note, NoteField, arrange, edit};
use meloet_protocol::NoteShape;

use super::*;

/// A bar of the song a person starts from (4/4).
const BAR: u64 = 7_680;

fn note(start: u64, key: u8) -> Note {
    Note {
        start,
        length: 480,
        key,
        velocity: 90,
        from: None,
        made: Made::New,
    }
}

fn asked(start: i64, key: i32) -> AiNote {
    AiNote {
        start,
        length: 480,
        key,
        velocity: 90,
    }
}

/// The song the edit makes, and what the rule told.
fn taken((edit, wrote): (Edit, Wrote)) -> (Doc, Wrote) {
    (edit.doc, wrote)
}

fn told(wrote: &Wrote) -> &AiNotesDone {
    wrote
        .notes
        .as_deref()
        .expect("a write of notes tells of them")
}

fn write(doc: &Doc, at: AiPlace, notes: &[Note]) -> Result<(Doc, Wrote), AiRefusal> {
    write_notes(&RuleView::of(doc), at, notes).map(taken)
}

fn put(doc: &Doc, at: AiPlace, notes: &[AiNote]) -> Result<(Doc, Wrote), AiRefusal> {
    put_notes(&RuleView::of(doc), at, notes, None).map(taken)
}

fn copy(
    doc: &Doc,
    clip: u32,
    take: Option<u32>,
    pick: AiPick,
    to: AiPlace,
    shift: AiShift,
) -> Result<(Doc, Wrote), AiRefusal> {
    copy_notes(&RuleView::of(doc), clip, take, &pick, to, shift, 0).map(taken)
}

/// Start, end, and the starts and keys of the notes of the take the clip shows, at their
/// places in the song.
fn clip_of(doc: &Doc, clip: u32) -> (u64, u64, Vec<(i64, u8)>) {
    let (_, c) = doc.clip(ClipId(clip)).expect("the clip");
    let shown = c.active_take();
    let zero = c.zero(shown);
    let notes = (shown.take.notes.iter())
        .map(|n| (zero + n.start as i64, n.key))
        .collect();
    (c.start, c.end, notes)
}

fn take_of(doc: &Doc, clip: u32) -> u32 {
    doc.clip(ClipId(clip))
        .expect("the clip")
        .1
        .active_take_id()
        .0
}

/// The song with a second keys track, and a clip on track 1 over bars 1 to 4 that holds
/// C4 at its head and E4 a beat later. Returns the clip.
fn song() -> (Doc, u32) {
    let doc = Doc::new_default();
    let below = doc.tracks.last().map(|t| t.id);
    let piano = doc.tracks[0].instrument.clone();
    let (added, _) = edit::add_track(&doc, below, piano, Language::Ja).expect("a track");
    let (doc, wrote) = write(
        &added.doc,
        AiPlace::Track(1),
        &[note(0, 60), note(1920, 64)],
    )
    .expect("written");
    (doc, wrote.clip)
}

#[test]
fn notes_into_a_track_make_a_clip_of_four_bars_from_the_head_of_their_bar() {
    let doc = Doc::new_default();
    let rule = write_notes(
        &RuleView::of(&doc),
        AiPlace::Track(1),
        &[note(BAR + 480, 60), note(BAR + 960, 64)],
    );
    let (edit, wrote) = rule.expect("written");
    let n = told(&wrote).clone();
    assert!(
        matches!(edit.step, StepKind::WriteNote { clip, clip_made: true, count: 2 } if clip.0 == wrote.clip),
        "{:?}",
        edit.step
    );
    assert_eq!((n.clip, n.track, n.clip_made), (wrote.clip, 1, true));
    assert_eq!((n.was, n.now), (None, (BAR, 5 * BAR)));
    assert_eq!((n.written, n.not_written_count, n.cut_count), (2, 0, 0));
    let (start, end, notes) = clip_of(&edit.doc, wrote.clip);
    assert_eq!((start, end), n.now);
    assert_eq!(notes, [(BAR as i64 + 480, 60), (BAR as i64 + 960, 64)]);
    assert_eq!(wrote.take, Some(take_of(&edit.doc, wrote.clip)));
    // The song it read is as it was.
    assert_eq!(doc, Doc::new_default());
}

#[test]
fn the_clip_made_is_longer_when_the_notes_need_it_and_ends_at_the_next_clip() {
    let doc = Doc::new_default();
    let (long, wrote) = write(
        &doc,
        AiPlace::Track(1),
        &[note(0, 60), note(5 * BAR + 100, 62)],
    )
    .expect("written");
    assert_eq!(told(&wrote).now, (0, 6 * BAR));
    assert_eq!(clip_of(&long, wrote.clip).2.len(), 2);

    // Before a clip that starts two bars later: up to it, not four bars.
    let (later, there) = write(&doc, AiPlace::Track(1), &[note(2 * BAR, 60)]).expect("written");
    let (both, wrote) = write(&later, AiPlace::Track(1), &[note(0, 62)]).expect("written");
    assert_ne!(wrote.clip, there.clip);
    assert_eq!(told(&wrote).now, (0, 2 * BAR));
    assert!(told(&wrote).clip_made);
    assert_eq!(both.tracks[0].clips.len(), 2);
}

#[test]
fn notes_that_would_run_into_another_clip_are_refused_naming_it_and_none_is_written() {
    let doc = Doc::new_default();
    let (doc, there) = write(&doc, AiPlace::Track(1), &[note(2 * BAR, 60)]).expect("written");
    let in_the_way = AiRefusal::OverlapsClip {
        clip: there.clip,
        start: 2 * BAR,
        end: 6 * BAR,
    };
    // A new clip for a note before it and one inside it.
    let both = [note(0, 62), note(3 * BAR, 64)];
    assert_eq!(
        write(&doc, AiPlace::Track(1), &both).unwrap_err(),
        in_the_way
    );
    let put_both = [asked(0, 62), asked(3 * BAR as i64, 64)];
    assert_eq!(
        put(&doc, AiPlace::Track(1), &put_both).unwrap_err(),
        in_the_way
    );

    // A clip that would have to grow into it.
    let (doc, first) = write(&doc, AiPlace::Track(1), &[note(0, 62)]).expect("written");
    assert_eq!(told(&first).now, (0, 2 * BAR));
    let grow = [note(2 * BAR + 10, 65)];
    assert_eq!(
        write(&doc, AiPlace::Clip(first.clip), &grow).unwrap_err(),
        in_the_way
    );
}

#[test]
fn notes_into_a_clip_grow_it_by_bars_and_tell_what_it_was() {
    let (doc, clip) = song();
    let before = take_of(&doc, clip);
    let (grown, wrote) = write(&doc, AiPlace::Clip(clip), &[note(5 * BAR, 67)]).expect("written");
    let n = told(&wrote);
    assert_eq!((n.clip, n.clip_made), (clip, false));
    assert_eq!((n.was, n.now), (Some((0, 4 * BAR)), (0, 6 * BAR)));
    assert_eq!(clip_of(&grown, clip).2.len(), 3);
    // A new take in the same place, and the answer names it.
    assert_ne!(wrote.take, Some(before));
    assert_eq!(wrote.take, Some(take_of(&grown, clip)));
    assert_eq!(grown.clip(ClipId(clip)).unwrap().1.takes.len(), 1);

    // Into the track: the clip that holds the earliest start, not a new one.
    let (same, wrote) = write(&doc, AiPlace::Track(1), &[note(BAR, 67)]).expect("written");
    assert_eq!((wrote.clip, told(&wrote).clip_made), (clip, false));
    assert_eq!(told(&wrote).was, Some((0, 4 * BAR)));
    assert_eq!(same.tracks[0].clips.len(), 1);
}

#[test]
fn the_track_is_told_by_its_number_and_a_wrong_number_or_a_vocal_track_is_refused() {
    let (doc, _) = song();
    let (_, wrote) = write(&doc, AiPlace::Track(2), &[note(0, 48)]).expect("written");
    assert_eq!(told(&wrote).track, 2);
    for number in [0, 3, 99] {
        assert_eq!(
            write(&doc, AiPlace::Track(number), &[note(0, 48)]).unwrap_err(),
            AiRefusal::NoSuchTrack(number)
        );
        assert_eq!(
            put(&doc, AiPlace::Track(number), &[asked(0, 48)]).unwrap_err(),
            AiRefusal::NoSuchTrack(number)
        );
    }
    assert_eq!(
        write(&doc, AiPlace::Clip(9_999), &[note(0, 48)]).unwrap_err(),
        AiRefusal::NoSuchClip(9_999)
    );

    let below = doc.tracks.last().map(|t| t.id);
    let (vocal, _) = edit::add_vocal_track(&doc, below, Language::Ja).expect("a vocal track");
    assert_eq!(
        write(&vocal.doc, AiPlace::Track(3), &[note(0, 48)]).unwrap_err(),
        AiRefusal::NotKeys
    );
}

#[test]
fn no_notes_and_a_bad_note_write_nothing() {
    let doc = Doc::new_default();
    assert_eq!(
        write(&doc, AiPlace::Track(1), &[]).unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        put(&doc, AiPlace::Track(1), &[]).unwrap_err(),
        AiRefusal::Unchanged
    );
    let silent = Note {
        velocity: 0,
        ..note(0, 60)
    };
    assert_eq!(
        write(&doc, AiPlace::Track(1), &[note(0, 60), silent]).unwrap_err(),
        AiRefusal::BadNote
    );
    for bad in [
        AiNote {
            velocity: 0,
            ..asked(0, 60)
        },
        AiNote {
            velocity: 128,
            ..asked(0, 60)
        },
        AiNote {
            length: 0,
            ..asked(0, 60)
        },
    ] {
        assert_eq!(
            put(&doc, AiPlace::Track(1), &[asked(0, 60), bad]).unwrap_err(),
            AiRefusal::BadNote
        );
    }
}

#[test]
fn a_bulk_write_leaves_out_what_cannot_be_in_the_song_and_tells_it() {
    let doc = Doc::new_default();
    let past = MAX_TICK as i64;
    let notes = [
        asked(-1, 60),
        asked(0, 60),
        asked(480, 128),
        asked(960, -1),
        asked(past, 60),
        asked(1440, 127),
    ];
    let (made, wrote) = put(&doc, AiPlace::Track(1), &notes).expect("written");
    let n = told(&wrote);
    assert_eq!((n.written, n.not_written_count), (2, 4));
    let left_out: Vec<(u32, AiNoteWhy)> = n.not_written.iter().map(|w| (w.index, w.why)).collect();
    assert_eq!(
        left_out,
        [
            (0, AiNoteWhy::BeforeSongStart),
            (2, AiNoteWhy::KeyOutOfRange),
            (3, AiNoteWhy::KeyOutOfRange),
            (4, AiNoteWhy::PastSongEnd),
        ]
    );
    assert_eq!(n.not_written[0].note, notes[0]);
    // A clip made for a bulk write is as long as the notes need, to the end of a bar.
    assert_eq!((n.clip_made, n.now), (true, (0, BAR)));
    assert_eq!(clip_of(&made, wrote.clip).2, [(0, 60), (1440, 127)]);

    // None fits: why the first does not.
    assert_eq!(
        put(&doc, AiPlace::Track(1), &[asked(0, 200), asked(-5, 60)]).unwrap_err(),
        AiRefusal::NoNoteFits(AiNoteWhy::KeyOutOfRange)
    );
}

#[test]
fn only_the_first_two_hundred_left_out_are_listed() {
    let doc = Doc::new_default();
    let mut notes: Vec<AiNote> = (0..250).map(|i| asked(i * 10, 300)).collect();
    notes.push(asked(0, 60));
    let (_, wrote) = put(&doc, AiPlace::Track(1), &notes).expect("written");
    let n = told(&wrote);
    assert_eq!(n.written, 1);
    assert_eq!((n.not_written.len(), n.not_written_count), (MAX_TOLD, 250));
    assert_eq!(n.not_written[MAX_TOLD - 1].index, MAX_TOLD as u32 - 1);
}

#[test]
fn a_note_past_the_end_of_the_song_is_cut_and_told() {
    let doc = Doc::new_default();
    let last = MAX_TICK - 100;
    let long = AiNote {
        length: 1_000,
        ..asked(last as i64, 60)
    };
    let (_, wrote) = put(&doc, AiPlace::Track(1), &[long]).expect("written");
    let n = told(&wrote);
    assert_eq!((n.written, n.cut_count), (1, 1));
    assert_eq!(n.cut.len(), 1);
    assert_eq!((n.cut[0].index, n.cut[0].note), (0, long));
    assert_eq!((n.cut[0].length, n.cut[0].at_clip_end), (100, false));
}

#[test]
fn a_copy_puts_the_notes_that_sound_where_it_is_told() {
    let (doc, clip) = song();
    let take = take_of(&doc, clip);

    // To another track, in place.
    let to = AiPlace::Track(2);
    let (copied, wrote) =
        copy(&doc, clip, None, AiPick::All, to, AiShift::Ticks(0)).expect("copied");
    let n = told(&wrote);
    assert_eq!((n.track, n.clip_made, n.written), (2, true, 2));
    assert_eq!(clip_of(&copied, wrote.clip).2, [(0, 60), (1920, 64)]);
    assert_eq!(clip_of(&copied, clip), clip_of(&doc, clip));

    // Two bars later into the same clip: the rest before the first note stays.
    let (copied, wrote) = copy(
        &doc,
        clip,
        Some(take),
        AiPick::All,
        AiPlace::Clip(clip),
        AiShift::Bars(2),
    )
    .expect("copied");
    assert_eq!(wrote.clip, clip);
    let later = 2 * BAR as i64;
    assert_eq!(
        clip_of(&copied, clip).2,
        [(0, 60), (1920, 64), (later, 60), (later + 1920, 64)]
    );

    // A range goes with its head to `at`; the notes are told by their indexes in the take.
    let range = AiPick::Range {
        from: 1000,
        to: 4000,
    };
    let (copied, wrote) = copy(&doc, clip, None, range, to, AiShift::To(BAR)).expect("copied");
    assert_eq!(told(&wrote).written, 1);
    assert_eq!(clip_of(&copied, wrote.clip).2, [(BAR as i64 + 920, 64)]);

    // Transposed off the keyboard: left out, told by the index in the take.
    let up = copy_notes(
        &RuleView::of(&doc),
        clip,
        None,
        &AiPick::Notes(vec![1, 0, 1]),
        to,
        AiShift::Ticks(0),
        66,
    );
    let (_, wrote) = up.map(taken).expect("copied");
    let n = told(&wrote);
    assert_eq!((n.written, n.not_written_count), (1, 1));
    assert_eq!(n.not_written[0].index, 1);
    assert_eq!(n.not_written[0].why, AiNoteWhy::KeyOutOfRange);
    assert_eq!(n.not_written[0].note.key, 64 + 66);
}

#[test]
fn a_copy_that_changes_nothing_or_names_what_is_not_there_is_refused() {
    let (doc, clip) = song();
    let take = take_of(&doc, clip);
    let here = AiPlace::Clip(clip);
    let still = AiShift::Ticks(0);
    let all = || AiPick::All;
    assert_eq!(
        copy(&doc, clip, None, all(), here, still).unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        copy(&doc, clip, None, all(), AiPlace::Track(1), still).unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        copy(&doc, 9_999, None, all(), here, still).unwrap_err(),
        AiRefusal::NoSuchClip(9_999)
    );
    assert_eq!(
        copy(&doc, clip, None, all(), AiPlace::Track(9), still).unwrap_err(),
        AiRefusal::NoSuchTrack(9)
    );
    // An old take id does nothing.
    assert_eq!(
        copy(&doc, clip, Some(take + 1), all(), here, AiShift::Bars(1)).unwrap_err(),
        AiRefusal::NoSuchTake(take + 1)
    );
    assert_eq!(
        copy(
            &doc,
            clip,
            Some(take),
            AiPick::Notes(vec![0, 2]),
            here,
            AiShift::Bars(1)
        )
        .unwrap_err(),
        AiRefusal::NoSuchNote(2)
    );
    assert_eq!(
        copy(&doc, clip, None, all(), here, AiShift::Bars(-1)).unwrap_err(),
        AiRefusal::NoNoteFits(AiNoteWhy::BeforeSongStart)
    );
    assert_eq!(
        copy(&doc, clip, None, all(), here, AiShift::Ticks(-5000)).unwrap_err(),
        AiRefusal::NoNoteFits(AiNoteWhy::BeforeSongStart)
    );
    // Only the first would start before the song: the other is copied, and it is told.
    let (_, wrote) = copy(&doc, clip, None, all(), here, AiShift::Ticks(-1)).expect("copied");
    let n = told(&wrote);
    assert_eq!((n.written, n.not_written_count), (1, 1));
    assert_eq!(
        (n.not_written[0].index, n.not_written[0].why),
        (0, AiNoteWhy::BeforeSongStart)
    );
    // A range that holds no note.
    let empty = AiPick::Range { from: 100, to: 200 };
    assert_eq!(
        copy(&doc, clip, None, empty, here, AiShift::Bars(1)).unwrap_err(),
        AiRefusal::Unchanged
    );
}

#[test]
fn a_note_trimmed_off_its_clip_is_not_copied_and_one_that_ends_past_it_is_copied_as_it_sounds() {
    let (doc, clip) = song();
    // The clip ends in the middle of the second note.
    let trimmed = arrange::trim_clip(&doc, ClipId(clip), ClipEdge::End, -(4 * BAR as i64 - 2000))
        .expect("trimmed")
        .doc;
    assert_eq!(clip_of(&trimmed, clip).1, 2000);
    let (copied, wrote) = copy(
        &trimmed,
        clip,
        None,
        AiPick::All,
        AiPlace::Track(2),
        AiShift::Ticks(0),
    )
    .expect("copied");
    let (_, c) = copied.clip(ClipId(wrote.clip)).unwrap();
    let lengths: Vec<u64> = (c.active_take().take.notes.iter())
        .map(|n| n.length)
        .collect();
    assert_eq!(lengths, [480, 80], "as long as it sounds");

    // The clip ends before the second note.
    let trimmed = arrange::trim_clip(&doc, ClipId(clip), ClipEdge::End, -(4 * BAR as i64 - 1000))
        .expect("trimmed")
        .doc;
    let to = AiPlace::Track(2);
    let (_, wrote) =
        copy(&trimmed, clip, None, AiPick::All, to, AiShift::Ticks(0)).expect("copied");
    assert_eq!(
        (told(&wrote).written, told(&wrote).not_written_count),
        (1, 0)
    );
    // Asked for by its index, it is told.
    let both = AiPick::Notes(vec![0, 1]);
    let (_, wrote) = copy(&trimmed, clip, None, both, to, AiShift::Ticks(0)).expect("copied");
    let n = told(&wrote);
    assert_eq!((n.written, n.not_written_count), (1, 1));
    assert_eq!(
        (n.not_written[0].index, n.not_written[0].why),
        (1, AiNoteWhy::OutsideSourceClip)
    );
    let only = AiPick::Notes(vec![1]);
    assert_eq!(
        copy(&trimmed, clip, None, only, to, AiShift::Ticks(0)).unwrap_err(),
        AiRefusal::NoNoteFits(AiNoteWhy::OutsideSourceClip)
    );
}

#[test]
fn deleting_and_editing_point_at_the_take_shown_now_and_an_old_take_does_nothing() {
    let (doc, clip) = song();
    let take = take_of(&doc, clip);
    let view = RuleView::of(&doc);

    let (deleted, wrote) = delete_notes(&view, take, &[0]).map(taken).expect("deleted");
    assert_eq!((wrote.clip, wrote.notes), (clip, None));
    assert_eq!(wrote.take, Some(take_of(&deleted, clip)));
    assert_ne!(wrote.take, Some(take), "a new take in the same place");
    assert_eq!(clip_of(&deleted, clip).2, [(1920, 64)]);
    assert_eq!(deleted.clip(ClipId(clip)).unwrap().1.takes.len(), 1);

    // The song has moved on: the id read before names nothing.
    let later = RuleView::of(&deleted);
    assert_eq!(
        delete_notes(&later, take, &[0]).unwrap_err(),
        AiRefusal::NoSuchTake(take)
    );
    let up = AiNoteEdit::Move {
        ticks: 0,
        keys: 1,
        copy: false,
    };
    assert_eq!(
        edit_notes(&later, take, &[0], &up).unwrap_err(),
        AiRefusal::NoSuchTake(take)
    );
    assert_eq!(
        delete_notes(&view, take, &[2]).unwrap_err(),
        AiRefusal::NoSuchNote(2)
    );
    assert_eq!(
        edit_notes(&view, take, &[2], &up).unwrap_err(),
        AiRefusal::NoSuchNote(2)
    );
}

#[test]
fn each_edit_of_notes_is_the_models_edit_on_the_picked_notes() {
    let (doc, clip) = song();
    let take = take_of(&doc, clip);
    let view = RuleView::of(&doc);
    let edited = |how: AiNoteEdit, picked: &[u32]| {
        let (after, wrote) = edit_notes(&view, take, picked, &how)
            .map(taken)
            .unwrap_or_else(|e| panic!("{how:?}: {e:?}"));
        assert_eq!((wrote.clip, wrote.notes.clone()), (clip, None));
        assert_eq!(wrote.take, Some(take_of(&after, clip)));
        assert_ne!(wrote.take, Some(take));
        let (_, c) = after.clip(ClipId(clip)).unwrap();
        let notes: Vec<Note> = c.active_take().take.notes.iter().copied().collect();
        notes
    };
    let places = |notes: &[Note]| -> Vec<(u64, u64, u8, u8)> {
        (notes.iter())
            .map(|n| (n.start, n.length, n.key, n.velocity))
            .collect()
    };

    let moved = edited(
        AiNoteEdit::Move {
            ticks: 240,
            keys: 2,
            copy: false,
        },
        &[1],
    );
    assert_eq!(places(&moved), [(0, 480, 60, 90), (2160, 480, 66, 90)]);
    let copied = edited(
        AiNoteEdit::Move {
            ticks: 960,
            keys: 0,
            copy: true,
        },
        &[0],
    );
    assert_eq!(copied.len(), 3);
    let longer = edited(
        AiNoteEdit::Resize {
            edge: ClipEdge::End,
            ticks: 120,
        },
        &[0, 1],
    );
    assert_eq!(places(&longer), [(0, 600, 60, 90), (1920, 600, 64, 90)]);
    let louder = edited(AiNoteEdit::Velocity { delta: 10 }, &[0]);
    assert_eq!(places(&louder), [(0, 480, 60, 100), (1920, 480, 64, 90)]);
    let set = edited(
        AiNoteEdit::Set {
            field: NoteField::Velocity,
            value: 30,
        },
        &[0, 1],
    );
    assert_eq!(places(&set), [(0, 480, 60, 30), (1920, 480, 64, 30)]);
    let shaped = edited(
        AiNoteEdit::Shape(NoteShape::Transpose { semitones: -12 }),
        &[0, 1],
    );
    assert_eq!(places(&shaped), [(0, 480, 48, 90), (1920, 480, 52, 90)]);

    // What changes nothing is no edit.
    let nothing = AiNoteEdit::Move {
        ticks: 0,
        keys: 0,
        copy: false,
    };
    assert_eq!(
        edit_notes(&view, take, &[0], &nothing).unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        edit_notes(&view, take, &[0, 1], &AiNoteEdit::Unquantize).unwrap_err(),
        AiRefusal::Unchanged
    );
}
