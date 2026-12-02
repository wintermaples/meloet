use super::*;
use crate::edit::{NewTake, add_recording};
use crate::song::ControlValue;
use crate::time::TICKS_PER_QUARTER;

const T1: TrackId = TrackId(1);
const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const S: u64 = Q / 4;

fn n(start: u64, length: u64, key: u8, velocity: u8) -> Note {
    Note {
        start,
        length,
        key,
        velocity,
        from: None,
        made: crate::Made::Person,
    }
}

fn h(start: u64, key: u8) -> Heard {
    Heard {
        index: 0,
        start,
        length: 100,
        key,
        velocity: 100,
        made: crate::Made::Person,
    }
}

fn indexed(mut notes: Vec<Heard>) -> Vec<Heard> {
    for (i, n) in notes.iter_mut().enumerate() {
        n.index = i;
    }
    notes
}

/// One clip [BAR, 3 * BAR) with the takes given, each from BAR (its notes from the take's
/// tick 0), showing take `active`.
fn clip_of(takes: Vec<Vec<Note>>, active: usize) -> (Doc, ClipId) {
    let takes = takes
        .into_iter()
        .map(|mut notes| {
            notes.sort_by_key(|n| n.start);
            NewTake {
                origin: BAR,
                length: 2 * BAR,
                notes,
                controls: Vec::new(),
            }
        })
        .collect();
    let (edit, added) = add_recording(&Doc::new_default(), T1, takes, active).unwrap();
    (edit.doc, added.clip)
}

fn the_clip(doc: &Doc, clip: ClipId) -> &Clip {
    doc.clip(clip).unwrap().1
}

fn ids_of(doc: &Doc, clip: ClipId) -> Vec<TakeId> {
    (the_clip(doc, clip).keys().iter())
        .map(|t| t.take.id)
        .collect()
}

/// (song start, length, key, velocity) of the shown take's notes.
fn shown_notes(doc: &Doc, clip: ClipId) -> Vec<(u64, u64, u8, u8)> {
    let c = the_clip(doc, clip);
    heard(c, c.active_take())
        .iter()
        .map(|h| (h.start, h.length, h.key, h.velocity))
        .collect()
}

#[test]
fn starts_pair_inside_the_window_only() {
    assert_eq!(match_starts(&[1000], &[1000 + MATCH_WINDOW]), [(0, 0)]);
    assert_eq!(match_starts(&[1000], &[1000 - MATCH_WINDOW]), [(0, 0)]);
    assert_eq!(match_starts(&[1000], &[1001 + MATCH_WINDOW]), []);
    assert_eq!(match_starts(&[1000], &[999 - MATCH_WINDOW]), []);
    assert_eq!(match_starts(&[], &[5]), []);
    assert_eq!(match_starts(&[5], &[]), []);
    assert_eq!(match_starts(&[], &[]), []);
}

#[test]
fn late_and_early_notes_pair_in_order() {
    // Sixteenths, the other take 200 late all along, then 200 early.
    let a = [0, S, 2 * S, 3 * S].map(|t| 2000 + t);
    let late = a.map(|t| t + 200);
    let early = a.map(|t| t - 200);
    let all = [(0, 0), (1, 1), (2, 2), (3, 3)];
    assert_eq!(match_starts(&a, &late), all);
    assert_eq!(match_starts(&a, &early), all);
}

#[test]
fn a_missing_note_leaves_its_partner_alone() {
    // The other take did not play the first of three repeated notes, and is a little late.
    let a = [1000, 1000 + S, 1000 + 2 * S];
    let b = [1000 + S + 30, 1000 + 2 * S + 30];
    assert_eq!(match_starts(&a, &b), [(1, 0), (2, 1)]);
    assert_eq!(match_starts(&b, &a), [(0, 1), (1, 2)]);
    // The one in the middle is missing.
    let b = [990, 1000 + 2 * S + 10];
    assert_eq!(match_starts(&a, &b), [(0, 0), (2, 1)]);
}

#[test]
fn an_extra_note_between_two_goes_alone() {
    let a = [1000, 1000 + S];
    let b = [1010, 1000 + S / 2, 1000 + S - 10];
    assert_eq!(match_starts(&a, &b), [(0, 0), (1, 2)]);
}

#[test]
fn one_near_pair_beats_a_far_one_and_no_pairs_cross() {
    // 100 and 340 are both in reach of 240: the nearer one is taken.
    assert_eq!(match_starts(&[240], &[100, 340]), [(0, 1)]);
    // Of two equally near, the earlier.
    assert_eq!(match_starts(&[1000], &[950, 1050]), [(0, 0)]);
    // Each could pair with the nearer one across, but pairs keep their order: two pairs
    // 90 apart are worth more than one pair 10 apart.
    assert_eq!(match_starts(&[1000, 1100], &[1010, 1090]), [(0, 0), (1, 1)]);
    // Fast repeats played twice at the same starts.
    let a: Vec<u64> = (0..200).map(|i| 500 + i * 60).collect();
    let same: Vec<(usize, usize)> = (0..200).map(|i| (i, i)).collect();
    assert_eq!(match_starts(&a, &a), same);
}

#[test]
fn notes_pair_only_on_the_same_key() {
    // A chord in both takes, the other spread a little; and a wrong note beside it.
    let a = indexed(vec![h(1000, 60), h(1000, 64), h(1000, 67)]);
    let b = indexed(vec![h(990, 60), h(1005, 65), h(1020, 67)]);
    assert_eq!(match_notes(&a, &b), [(0, 0), (2, 2)]);
}

#[test]
fn comparing_names_what_differs() {
    let mine = vec![
        n(0, 400, 60, 100),     // same
        n(Q, 400, 62, 100),     // the other is late
        n(2 * Q, 400, 64, 100), // the other is softer
        n(3 * Q, 400, 65, 100), // only here
        n(4 * Q, 400, 67, 100), // a little off, not enough to say
    ];
    let theirs = vec![
        n(10, 300, 60, 105),
        n(Q + MOVED_TICKS, 400, 62, 100),
        n(2 * Q, 400, 64, 100 - VELOCITY_STEP),
        n(4 * Q + MOVED_TICKS - 1, 400, 67, 100 + VELOCITY_STEP - 1),
        n(5 * Q, 400, 72, 100), // only there
    ];
    let (doc, clip) = clip_of(vec![mine, theirs], 0);
    let c = compare(the_clip(&doc, clip), 1).unwrap();
    let pair = |mine, theirs, moved, velocity| TakePair {
        mine,
        theirs,
        moved,
        velocity,
    };
    assert_eq!(
        c.pairs,
        [
            pair(0, 0, false, false),
            pair(1, 1, true, false),
            pair(2, 2, false, true),
            pair(4, 3, false, false),
        ]
    );
    assert_eq!(c.only_mine, [3]);
    assert_eq!(c.only_theirs, [4]);
    // The shown take against itself, and a take that is not there.
    assert_eq!(compare(the_clip(&doc, clip), 0), None);
    assert_eq!(compare(the_clip(&doc, clip), 2), None);
}

#[test]
fn notes_outside_the_clip_do_not_count() {
    let two = || vec![n(0, 100, 60, 100), n(2 * Q, 100, 62, 100)];
    let (doc, clip) = clip_of(vec![two(), two()], 0);
    // The head trimmed off: the first note of each take starts before the clip.
    let e = crate::arrange::trim_clip(&doc, clip, ClipEdge::Start, Q as i64).unwrap();
    let c = the_clip(&e.doc, clip);
    assert_eq!(c.start, BAR + Q);
    let got = compare(c, 1).unwrap();
    assert_eq!(got.pairs.len(), 1);
    assert_eq!((got.pairs[0].mine, got.pairs[0].theirs), (1, 1));
    assert!(got.only_mine.is_empty() && got.only_theirs.is_empty());
    // Picked all the same, they are left alone.
    let other = c.keys()[1].take.id;
    assert_eq!(
        take_from(&e.doc, clip, other, &[0], &[0]).err(),
        Some(EditError::Unchanged)
    );
}

#[test]
fn taking_puts_a_new_take_in_place_with_the_other_takes_notes() {
    let mine = vec![
        n(0, 400, 60, 100),
        n(Q, 400, 62, 100),
        n(2 * Q, 400, 64, 100),
        n(3 * Q, 400, 65, 100),
    ];
    let theirs = vec![
        n(20, 300, 60, 90),
        n(Q + 200, 500, 62, 70),
        n(2 * Q, 400, 64, 100),
        n(5 * Q, 600, 72, 80),
    ];
    let (doc, clip) = clip_of(vec![mine, theirs], 0);
    let before = the_clip(&doc, clip).clone();
    let other = before.keys()[1].take.id;
    // The late note by its place in the shown take, the note only there, and the note only
    // here.
    let e = take_from(&doc, clip, other, &[1, 3], &[3]).unwrap();
    let after = the_clip(&e.edit.doc, clip).clone();
    assert_eq!(after.takes.len(), 2);
    assert_eq!(after.active, 0);
    assert_ne!(after.active_take().take.id, before.active_take().take.id);
    assert!(Arc::ptr_eq(&after.keys()[1].take, &before.keys()[1].take));
    assert_eq!(e.edit.doc.next_id, doc.next_id + 1);
    assert_eq!(
        shown_notes(&e.edit.doc, clip),
        [
            (BAR, 400, 60, 100),
            (BAR + Q + 200, 500, 62, 70),
            (BAR + 2 * Q, 400, 64, 100),
            (BAR + 5 * Q, 600, 72, 80),
        ]
    );
    assert_eq!(e.selected, [1, 3]);
    assert_eq!(e.edit.step, StepKind::TakeFromTake { clip, count: 3 });
    // The takes then differ only in the first note, which was not picked.
    let c = compare(&after, 1).unwrap();
    assert!(c.only_mine.is_empty() && c.only_theirs.is_empty());
    assert!(c.pairs.iter().all(|p| !p.moved && !p.velocity));
    // The old take is as it was.
    assert_eq!(shown_notes(&doc, clip)[1], (BAR + Q, 400, 62, 100));
}

#[test]
fn a_pair_is_taken_from_either_side_and_a_same_note_changes_nothing() {
    let (doc, clip) = clip_of(
        vec![
            vec![n(0, 400, 60, 100), n(Q, 400, 62, 100)],
            vec![n(0, 400, 60, 100), n(Q + 50, 400, 62, 100)],
        ],
        0,
    );
    let other = ids_of(&doc, clip)[1];
    let by_theirs = take_from(&doc, clip, other, &[], &[1]).unwrap();
    let by_mine = take_from(&doc, clip, other, &[1], &[]).unwrap();
    assert_eq!(
        shown_notes(&by_theirs.edit.doc, clip),
        shown_notes(&by_mine.edit.doc, clip)
    );
    assert_eq!(shown_notes(&by_mine.edit.doc, clip)[1].0, BAR + Q + 50);
    assert_eq!(by_mine.edit.step, StepKind::TakeFromTake { clip, count: 1 });
    // The first note is the same in both.
    let same = take_from(&doc, clip, other, &[0], &[0]);
    assert_eq!(same.err(), Some(EditError::Unchanged));
    let none = take_from(&doc, clip, other, &[], &[]);
    assert_eq!(none.err(), Some(EditError::Unchanged));
}

#[test]
fn taking_is_turned_away_for_what_is_not_there() {
    let (doc, clip) = clip_of(vec![vec![n(0, 400, 60, 100)], vec![n(Q, 400, 62, 100)]], 0);
    let ids = ids_of(&doc, clip);
    let (shown, other) = (ids[0], ids[1]);
    let err = |r: Result<NotesEdited, EditError>| r.err();
    assert_eq!(
        err(take_from(&doc, clip, TakeId(9999), &[0], &[])),
        Some(EditError::NoSuchTake(2))
    );
    assert_eq!(
        err(take_from(&doc, clip, shown, &[0], &[])),
        Some(EditError::Unchanged)
    );
    assert_eq!(
        err(take_from(&doc, clip, other, &[1], &[])),
        Some(EditError::NoSuchNote(1))
    );
    assert_eq!(
        err(take_from(&doc, clip, other, &[], &[1])),
        Some(EditError::NoSuchNote(1))
    );
    assert_eq!(
        err(take_from(&doc, ClipId(9999), other, &[0], &[])),
        Some(EditError::NoSuchClip(ClipId(9999)))
    );
}

#[test]
fn taking_reads_each_take_from_its_own_tick_0() {
    // The second recording starts a bar later; its notes count from there.
    let (doc, clip) = clip_of(vec![vec![n(BAR + 100, 400, 60, 100)]], 0);
    let (edit, added) = add_recording(
        &doc,
        T1,
        vec![NewTake {
            origin: 2 * BAR,
            length: BAR,
            notes: vec![n(0, 300, 60, 50), n(Q, 300, 64, 50)],
            controls: Vec::new(),
        }],
        0,
    )
    .unwrap();
    assert_eq!(added.clip, clip);
    let doc = edit.doc;
    let c = the_clip(&doc, clip);
    assert_eq!(c.takes.len(), 2);
    let shown = c.active;
    let other = c.keys()[1 - shown].take.id;
    let got = compare(c, 1 - shown).unwrap();
    assert_eq!(got.pairs.len(), 1);
    // The new recording is shown: its second note is only there, and goes.
    assert_eq!((shown, &got.only_mine[..]), (1, &[1][..]));
    let e = take_from(&doc, clip, other, &[0, 1], &[]).unwrap();
    assert_eq!(
        shown_notes(&e.edit.doc, clip),
        [(2 * BAR + 100, 400, 60, 100)]
    );
    let c2 = the_clip(&e.edit.doc, clip);
    let now = compare(c2, 1 - shown).unwrap();
    assert!(now.only_mine.is_empty() && now.only_theirs.is_empty());
    assert!(now.pairs.iter().all(|p| !p.moved && !p.velocity));
    assert_eq!(now.pairs.len(), 1);
}

#[test]
fn the_middle_of_three_takes() {
    let takes = vec![
        vec![
            n(100, 400, 60, 90),
            n(Q, 300, 62, 100),
            n(2 * Q, 300, 64, 100),
        ],
        vec![n(130, 460, 60, 60), n(Q + 40, 500, 62, 80)],
        vec![
            n(90, 380, 60, 120),
            n(Q - 20, 400, 62, 110),
            n(3 * Q, 300, 70, 100),
        ],
    ];
    let (doc, clip) = clip_of(takes, 0);
    let before = the_clip(&doc, clip).clone();
    let ids = ids_of(&doc, clip);
    let e = median_take(&doc, clip, &ids).unwrap();
    let after = the_clip(&e.doc, clip);
    assert_eq!(after.takes.len(), 4);
    assert_eq!(after.active, 3);
    for i in 0..3 {
        assert!(Arc::ptr_eq(&after.keys()[i].take, &before.keys()[i].take));
    }
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    assert_eq!(e.step, StepKind::MedianTake { clip, takes: 3 });
    // Key 64 is in one take of three and key 70 too: they are left out.
    assert_eq!(
        shown_notes(&e.doc, clip),
        [(BAR + 100, 400, 60, 90), (BAR + Q, 400, 62, 100)]
    );
    assert_eq!(after.active_take().take.origin, None);
    // The same whatever the order the takes are named in.
    let back: Vec<TakeId> = ids.iter().rev().copied().collect();
    let e2 = median_take(&doc, clip, &back).unwrap();
    assert_eq!(shown_notes(&e2.doc, clip), shown_notes(&e.doc, clip));
}

#[test]
fn the_middle_of_two_takes_needs_both_and_is_their_mean() {
    let takes = vec![
        vec![n(100, 400, 60, 90), n(Q, 300, 62, 100)],
        vec![n(131, 461, 60, 61), n(2 * Q, 300, 64, 100)],
        vec![n(5 * Q, 300, 80, 100)],
    ];
    let (doc, clip) = clip_of(takes, 0);
    let ids = ids_of(&doc, clip);
    let e = median_take(&doc, clip, &ids[..2]).unwrap();
    // Rounded down.
    assert_eq!(shown_notes(&e.doc, clip), [(BAR + 115, 430, 60, 75)]);
    assert_eq!(e.step, StepKind::MedianTake { clip, takes: 2 });
    assert_eq!(the_clip(&e.doc, clip).takes.len(), 4);
    // Four takes: key 60 is in three of them, the others in one.
    let e4 = median_take(&e.doc, clip, &ids_of(&e.doc, clip)).unwrap();
    assert_eq!(shown_notes(&e4.doc, clip), [(BAR + 115, 430, 60, 75)]);
}

#[test]
fn a_note_in_half_of_the_takes_is_left_out() {
    let with = || vec![n(0, 400, 60, 100), n(Q, 400, 62, 100)];
    let without = || vec![n(0, 400, 60, 100)];
    let (doc, clip) = clip_of(vec![with(), with(), without(), without()], 0);
    let e = median_take(&doc, clip, &ids_of(&doc, clip)).unwrap();
    assert_eq!(shown_notes(&e.doc, clip), [(BAR, 400, 60, 100)]);
}

#[test]
fn the_middle_is_turned_away_without_two_takes_or_a_shared_note() {
    let (doc, clip) = clip_of(vec![vec![n(0, 400, 60, 100)], vec![n(Q, 400, 62, 100)]], 0);
    let ids = ids_of(&doc, clip);
    let err = |takes: &[TakeId]| median_take(&doc, clip, takes).err();
    assert_eq!(err(&ids), Some(EditError::Unchanged));
    assert_eq!(err(&ids[..1]), Some(EditError::Unchanged));
    assert_eq!(err(&[ids[0], ids[0]]), Some(EditError::Unchanged));
    assert_eq!(err(&[ids[0], TakeId(9999)]), Some(EditError::NoSuchTake(2)));
}

#[test]
fn repeated_notes_keep_their_count_and_do_not_run_into_each_other() {
    // Four sixteenths on one key, three times; the third take misses the second note, the
    // second holds every note too long.
    let list = |starts: Vec<u64>, length: u64| {
        indexed(
            starts
                .into_iter()
                .map(|start| Heard {
                    length,
                    ..h(start, 60)
                })
                .collect(),
        )
    };
    let a = list((0..4).map(|i| 1000 + i * S).collect(), 400);
    let b = list((0..4).map(|i| 1060 + i * S).collect(), 700);
    let c = list([0, 2, 3].iter().map(|&i| 950 + i * S).collect(), 900);
    let got = median_notes(&[a, b, c]);
    let starts: Vec<u64> = got.iter().map(|n| n.start).collect();
    assert_eq!(starts, [1000, 1000 + S + 30, 1000 + 2 * S, 1000 + 3 * S]);
    // 700 is the middle length (550 of the two that played the second note); each note ends
    // where the next one starts at the latest.
    let lengths: Vec<u64> = got.iter().map(|n| n.length).collect();
    assert_eq!(lengths, [S + 30, S - 30, S, 700]);
}

#[test]
fn the_new_take_keeps_the_shown_takes_control_points_in_place() {
    let pedal = ControlPoint {
        tick: 50,
        value: ControlValue::Cc {
            number: 64,
            value: 127,
        },
    };
    // The shown take starts a beat into the clip; the others have a note before that.
    let takes = vec![
        NewTake {
            origin: BAR + Q,
            length: BAR,
            notes: vec![n(Q, 400, 62, 100)],
            controls: vec![pedal],
        },
        NewTake {
            origin: BAR,
            length: 2 * BAR,
            notes: vec![n(100, 400, 60, 100), n(2 * Q, 400, 62, 100)],
            controls: Vec::new(),
        },
        NewTake {
            origin: BAR,
            length: 2 * BAR,
            notes: vec![n(120, 400, 60, 100), n(2 * Q + 10, 400, 62, 100)],
            controls: Vec::new(),
        },
    ];
    let (edit, added) = add_recording(&Doc::new_default(), T1, takes, 0).unwrap();
    let (doc, clip) = (edit.doc, added.clip);
    let e = median_take(&doc, clip, &ids_of(&doc, clip)).unwrap();
    let c = the_clip(&e.doc, clip);
    assert_eq!(
        shown_notes(&e.doc, clip),
        [(BAR + 110, 400, 60, 100), (BAR + 2 * Q, 400, 62, 100)]
    );
    let made = c.active_take();
    assert_eq!(made.take.controls.len(), 1);
    let at = c.zero(made) + made.take.controls.get(0).unwrap().tick as i64;
    assert_eq!(at as u64, BAR + Q + 50);
    assert!(made.take.notes.iter().all(|n| n.end() <= made.take.length));
}
