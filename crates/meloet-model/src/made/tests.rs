use std::sync::Arc;

use super::*;
use crate::edit::{NewTake, add_punch_recording, add_recording};
use crate::effects::EffectKind;
use crate::id_book::{IdBook, held};
use crate::lyrics;
use crate::notes::{self, WriteAt};
use crate::record::overdub_recording;
use crate::song::Note;
use crate::{Edit, History, TICKS_PER_QUARTER, arrange, automation, edit, timeline};

const Q: u64 = TICKS_PER_QUARTER;
const T1: TrackId = TrackId(1);

fn n(start: u64, key: u8) -> Note {
    Note {
        start,
        length: 240,
        key,
        velocity: 90,
        from: None,
        made: Made::New,
    }
}

/// A song whose every step is checked: a take id never comes with a second content.
struct Song {
    doc: Doc,
    h: History,
    ids: IdBook,
}

impl Song {
    fn new() -> Song {
        let doc = Doc::new_default();
        Song {
            ids: IdBook::new(&doc),
            doc,
            h: History::new(),
        }
    }

    fn by(&mut self, author: Author, edit: Edit) {
        let before = self.doc.clone();
        self.h.set_author(author);
        self.h.apply(&mut self.doc, edit);
        self.h.set_author(Author::Person);
        self.ids.saw(&self.doc, Some(&before)).unwrap();
    }

    /// Undoes the last step and does it again: each brings the song of that moment back,
    /// marks and takes too.
    fn undo_and_redo(&mut self, before: &Doc) {
        let after = self.doc.clone();
        self.h.undo(&mut self.doc).unwrap();
        self.ids.saw(&self.doc, None).unwrap();
        assert!(held(&self.doc) == held(before), "undo");
        self.h.redo(&mut self.doc).unwrap();
        self.ids.saw(&self.doc, None).unwrap();
        assert!(held(&self.doc) == held(&after), "redo");
    }

    /// Every note of every take of track 1's clips, shown or not, trimmed off or not, by
    /// (start in the song, key, length, mark), in that order.
    fn every_note(&self) -> Vec<(i64, u8, u64, Made)> {
        let mut out: Vec<_> = (self.doc.tracks[0].clips.iter())
            .flat_map(|c| c.keys().iter().map(move |ct| (c.zero(ct), ct)))
            .flat_map(|(zero, ct)| {
                (ct.take.notes.iter())
                    .map(move |n| (zero + n.start as i64, n.key, n.length, n.made))
            })
            .collect();
        out.sort();
        out
    }

    /// The takes of track 1's clips.
    fn takes(&self) -> Vec<Arc<Take>> {
        (self.doc.tracks[0].clips.iter())
            .flat_map(|c| c.keys().iter().map(|ct| ct.take.clone()))
            .collect()
    }

    /// The notes of what the clip shows that start inside it, by (start in the song, key,
    /// mark).
    fn heard(&self, clip: ClipId) -> Vec<(u64, u8, Made)> {
        let (_, c) = self.doc.clip(clip).unwrap();
        (self.marks(clip).into_iter())
            .filter(|m| (c.start..c.end).contains(&m.0))
            .collect()
    }

    fn person(&mut self, edit: Edit) {
        self.by(Author::Person, edit);
    }

    fn ai(&mut self, edit: Edit) {
        self.by(Author::Ai, edit);
    }

    /// Writes notes on track 1 and returns their clip.
    fn write(&mut self, author: Author, notes: &[Note]) -> ClipId {
        let w = notes::write_notes(&self.doc, WriteAt::Track(T1), notes).unwrap();
        self.by(author, w.edit);
        w.clip
    }

    /// The marks of the shown take's notes, by (start in the song, key).
    fn marks(&self, clip: ClipId) -> Vec<(u64, u8, Made)> {
        let (_, c) = self.doc.clip(clip).unwrap();
        (notes::song_notes(c).iter())
            .map(|n| (n.start, n.key, n.made))
            .collect()
    }

    fn of(&self, thing: Thing) -> Made {
        self.doc.made.of(thing)
    }
}

use Made::{Ai, AiEdited, Person, PersonAiEdited};

#[test]
fn a_note_is_three_bytes_of_padding_no_bigger() {
    assert_eq!(std::mem::size_of::<Note>(), 24);
}

#[test]
fn what_the_person_writes_is_the_persons_and_the_book_stays_the_same_one() {
    let mut s = Song::new();
    let book = s.doc.made.clone();
    let clip = s.write(Author::Person, &[n(0, 60), n(Q, 62)]);
    assert_eq!(s.marks(clip), [(0, 60, Person), (Q, 62, Person)]);
    let g = mixer::set_gain(&s.doc, StripId::Track(T1), Gain::from_db(-6.0)).unwrap();
    s.person(g);
    assert!(Arc::ptr_eq(&book, &s.doc.made));
    assert!(record(&s.doc).all_person());
}

#[test]
fn what_the_ai_writes_is_the_ais_until_the_person_changes_it() {
    let mut s = Song::new();
    let clip = s.write(Author::Ai, &[n(0, 60), n(Q, 62), n(2 * Q, 64)]);
    assert_eq!(s.marks(clip), [(0, 60, Ai), (Q, 62, Ai), (2 * Q, 64, Ai)]);
    assert_eq!(s.of(Thing::Clip(clip)), Ai);

    // The person moves one note: only that one is both's.
    let m = notes::move_notes(&s.doc, clip, &[1], 0, 1, false).unwrap();
    s.person(m.edit);
    assert_eq!(
        s.marks(clip),
        [(0, 60, Ai), (Q, 63, AiEdited), (2 * Q, 64, Ai)]
    );
    assert_eq!(s.of(Thing::Clip(clip)), AiEdited);

    // Undo and redo bring the marks with the notes.
    s.h.undo(&mut s.doc);
    assert_eq!(s.marks(clip), [(0, 60, Ai), (Q, 62, Ai), (2 * Q, 64, Ai)]);
    assert_eq!(s.of(Thing::Clip(clip)), Ai);
    s.h.redo(&mut s.doc);
    assert_eq!(s.marks(clip)[1], (Q, 63, AiEdited));

    // A louder note is a changed note; the AI's own later change leaves it both's.
    let v = notes::change_velocity(&s.doc, clip, &[0], 10).unwrap();
    s.person(v.edit);
    assert_eq!(s.marks(clip)[0], (0, 60, AiEdited));
    let m = notes::move_notes(&s.doc, clip, &[0], 0, 12, false).unwrap();
    s.ai(m.edit);
    assert_eq!(s.marks(clip)[0], (0, 72, AiEdited));
    assert_eq!(s.marks(clip)[2], (2 * Q, 64, Ai));
}

#[test]
fn the_person_adds_and_deletes_next_to_the_ais_notes() {
    let mut s = Song::new();
    let clip = s.write(Author::Ai, &[n(0, 60), n(Q, 62), n(2 * Q, 64)]);
    let w = notes::write_notes(&s.doc, WriteAt::Clip(clip), &[n(3 * Q, 65)]).unwrap();
    s.person(w.edit);
    assert_eq!(
        s.marks(clip),
        [
            (0, 60, Ai),
            (Q, 62, Ai),
            (2 * Q, 64, Ai),
            (3 * Q, 65, Person)
        ]
    );
    let d = notes::delete_notes(&s.doc, clip, &[1], false).unwrap();
    s.person(d.edit);
    assert_eq!(
        s.marks(clip),
        [(0, 60, Ai), (2 * Q, 64, Ai), (3 * Q, 65, Person)]
    );
    let r = record(&s.doc);
    assert_eq!(
        r.notes,
        Counts {
            person: 1,
            ai: 2,
            ai_edited: 0,
            person_ai_edited: 0
        }
    );
    assert_eq!(r.tracks[0].notes, r.notes);
}

#[test]
fn the_ai_changes_the_persons_notes_and_writes_its_own() {
    let mut s = Song::new();
    let clip = s.write(Author::Person, &[n(0, 60), n(Q, 62)]);
    let m = notes::move_notes(&s.doc, clip, &[0], 120, 0, false).unwrap();
    s.ai(m.edit);
    assert_eq!(s.marks(clip), [(120, 60, PersonAiEdited), (Q, 62, Person)]);
    assert_eq!(s.of(Thing::Clip(clip)), PersonAiEdited);
    let w = notes::write_notes(&s.doc, WriteAt::Clip(clip), &[n(2 * Q, 67)]).unwrap();
    s.ai(w.edit);
    assert_eq!(
        s.marks(clip),
        [(120, 60, PersonAiEdited), (Q, 62, Person), (2 * Q, 67, Ai)]
    );
    // The person's later change leaves what both made both's.
    let m = notes::move_notes(&s.doc, clip, &[0], -120, 0, false).unwrap();
    s.person(m.edit);
    assert_eq!(s.marks(clip)[0], (0, 60, PersonAiEdited));
    let r = record(&s.doc).notes;
    assert_eq!(
        (r.person, r.ai, r.ai_edited, r.person_ai_edited),
        (1, 1, 0, 1)
    );
    assert_eq!((r.total(), r.with_ai()), (3, 2));
}

#[test]
fn moving_trimming_splitting_and_copying_a_clip_keeps_the_notes_marks() {
    let mut s = Song::new();
    let clip = s.write(Author::Ai, &[n(0, 60), n(Q, 62), n(5 * Q, 64)]);
    let m = arrange::set_clip_start(&s.doc, clip, 8 * Q).unwrap();
    s.person(m.edit);
    assert_eq!(
        s.marks(clip),
        [(8 * Q, 60, Ai), (9 * Q, 62, Ai), (13 * Q, 64, Ai)]
    );
    // The clip itself is one the person moved.
    assert_eq!(s.of(Thing::Clip(clip)), AiEdited);

    let split = arrange::split_clips(&s.doc, &[clip], 12 * Q).unwrap();
    s.person(split.edit);
    assert_eq!(s.doc.tracks[0].clips.len(), 2);
    let r = record(&s.doc);
    assert_eq!((r.notes.ai, r.notes.total()), (3, 3));

    let ids: Vec<ClipId> = s.doc.tracks[0].clips.iter().map(|c| c.id).collect();
    let d = arrange::duplicate_clips(&s.doc, &ids).unwrap();
    s.person(d.edit);
    let r = record(&s.doc);
    assert_eq!((r.notes.ai, r.notes.total()), (6, 6));
    // The copies are clips the person made, of notes the AI wrote.
    let copies = (s.doc.tracks[0].clips.iter())
        .filter(|c| !ids.contains(&c.id))
        .map(|c| s.of(Thing::Clip(c.id)))
        .collect::<Vec<_>>();
    assert_eq!(copies, [Person, Person]);
}

fn author_of(made: Made) -> Author {
    match made {
        Ai => Author::Ai,
        _ => Author::Person,
    }
}

/// A played take as the recorder hands it in, or one the AI link writes.
fn new_take(by: Made, origin: u64, length: u64, starts_keys: &[(u64, u8)]) -> NewTake {
    let made = match by {
        Ai => Made::New,
        made => made,
    };
    NewTake {
        origin,
        length,
        notes: (starts_keys.iter())
            .map(|&(start, key)| Note {
                made,
                ..n(start, key)
            })
            .collect(),
        controls: Vec::new(),
    }
}

/// The two orders of an AI clip and a person's clip on a track, and who gathers them.
fn orders_and_authors() -> impl Iterator<Item = (Made, Made, Made)> {
    [(Ai, Person), (Person, Ai)]
        .into_iter()
        .flat_map(|(first, second)| [Person, Ai].map(|by| (first, second, by)))
}

#[test]
fn joined_clips_keep_each_notes_mark() {
    for (first, second, by) in orders_and_authors() {
        let mut s = Song::new();
        let a = s.write(author_of(first), &[n(0, 60), n(Q, 61)]);
        let b = s.write(author_of(second), &[n(64 * Q, 62), n(65 * Q, 63)]);
        assert_ne!(a, b);
        let before = s.doc.clone();
        let (e, joined) = arrange::join_clips(&s.doc, &[a, b]).unwrap();
        s.by(author_of(by), e);
        let marks = [
            (0, 60, first),
            (Q, 61, first),
            (64 * Q, 62, second),
            (65 * Q, 63, second),
        ];
        assert_eq!(s.marks(joined), marks, "{first:?} {second:?} by {by:?}");
        s.undo_and_redo(&before);

        // A note of the other side that is then really changed still turns.
        let (other, turned) = match by {
            Ai => (Person, PersonAiEdited),
            _ => (Ai, AiEdited),
        };
        let at = marks.iter().position(|m| m.2 == other).unwrap();
        let m = notes::move_notes(&s.doc, joined, &[at], 0, 12, false).unwrap();
        s.by(author_of(by), m.edit);
        let now = s.marks(joined);
        assert_eq!(now.iter().filter(|m| m.2 == turned).count(), 1);
        assert_eq!(now.iter().filter(|m| m.2 == other).count(), 1);
    }
}

#[test]
fn clips_joined_after_a_trim_keep_the_marks_of_the_notes_left() {
    for (first, second, by) in orders_and_authors() {
        let mut s = Song::new();
        let a = s.write(author_of(first), &[n(0, 60), n(Q, 61), n(3 * Q, 62)]);
        let b = s.write(
            author_of(second),
            &[n(64 * Q, 63), n(65 * Q, 64), n(67 * Q, 65)],
        );
        // The first clip ends before its last note, the second starts after its first.
        s.person(arrange::set_clip_length(&s.doc, a, 3 * Q).unwrap());
        s.person(arrange::trim_clip(&s.doc, b, arrange::ClipEdge::Start, Q as i64).unwrap());
        let before = s.doc.clone();
        let heard: Vec<_> = [s.heard(a), s.heard(b)].concat();
        assert_eq!(
            heard,
            [
                (0, 60, first),
                (Q, 61, first),
                (65 * Q, 64, second),
                (67 * Q, 65, second)
            ]
        );
        let (e, joined) = arrange::join_clips(&s.doc, &[a, b]).unwrap();
        s.by(author_of(by), e);
        assert_eq!(s.marks(joined), heard, "{first:?} {second:?} by {by:?}");
        s.undo_and_redo(&before);
    }
}

#[test]
fn a_recording_over_two_clips_leaves_their_takes_and_marks_as_they_were() {
    for (first, second, by) in orders_and_authors() {
        let mut s = Song::new();
        s.write(author_of(first), &[n(0, 60), n(Q, 61)]);
        s.write(author_of(second), &[n(64 * Q, 62), n(65 * Q, 63)]);
        let before = s.doc.clone();
        let (old_notes, old_takes) = (s.every_note(), s.takes());
        let played = new_take(by, 0, 128 * Q, &[(2 * Q, 70)]);
        let (e, added) = add_recording(&s.doc, T1, vec![played], 0).unwrap();
        s.by(author_of(by), e);

        let now = s.takes();
        assert_eq!(now.len(), 3);
        for old in &old_takes {
            assert!(
                now.iter().any(|t| Arc::ptr_eq(t, old)),
                "the take {:?} is the one it was ({first:?} {second:?} by {by:?})",
                old.id
            );
        }
        let mut want = old_notes.clone();
        want.push((2 * Q as i64, 70, 240, by));
        want.sort();
        assert_eq!(s.every_note(), want, "{first:?} {second:?} by {by:?}");
        assert_eq!(s.marks(added.clip), [(2 * Q, 70, by)]);
        s.undo_and_redo(&before);
    }
}

#[test]
fn a_recording_over_a_part_of_a_clip_leaves_its_take_and_marks_as_they_were() {
    for (made, by) in [(Ai, Person), (Person, Ai)] {
        let mut s = Song::new();
        let clip = s.write(author_of(made), &[n(0, 60), n(Q, 61), n(3 * Q, 62)]);
        let before = s.doc.clone();
        let (old_notes, old_takes) = (s.every_note(), s.takes());
        let played = new_take(by, Q, Q, &[(0, 70)]);
        let (e, added) = add_recording(&s.doc, T1, vec![played], 0).unwrap();
        s.by(author_of(by), e);
        assert_eq!(added.clip, clip);
        assert!(s.takes().iter().any(|t| Arc::ptr_eq(t, &old_takes[0])));
        let mut want = old_notes.clone();
        want.push((Q as i64, 70, 240, by));
        want.sort();
        assert_eq!(s.every_note(), want, "{made:?} by {by:?}");
        s.undo_and_redo(&before);
    }
}

#[test]
fn a_punch_recording_that_cuts_a_clip_keeps_the_marks_of_its_notes() {
    for (first, second, by) in orders_and_authors() {
        let mut s = Song::new();
        s.write(author_of(first), &[n(0, 60), n(Q, 61)]);
        // The second clip has a note that sounds over the place where it is cut.
        let long = Note {
            length: Q,
            ..n(65 * Q + Q / 2, 63)
        };
        s.write(author_of(second), &[n(64 * Q, 62), long, n(67 * Q, 64)]);
        let before = s.doc.clone();
        let old_notes = s.every_note();
        // From the head of the song to the middle of the second clip.
        let played = new_take(by, 0, 66 * Q, &[(2 * Q, 70)]);
        let (e, _) = add_punch_recording(&s.doc, T1, vec![played], 0).unwrap();
        s.by(author_of(by), e);

        // Every note that was there is there with its mark, in one half of the cut clip
        // or in both; only the note the cut ended may have turned.
        let whole = |n: &&(i64, u8, u64, Made)| n.1 != 63;
        let mut now: Vec<_> = s.every_note().into_iter().filter(|n| n.1 != 70).collect();
        now.dedup();
        assert_eq!(
            now.iter().filter(whole).collect::<Vec<_>>(),
            old_notes.iter().filter(whole).collect::<Vec<_>>(),
            "{first:?} {second:?} by {by:?}"
        );
        s.undo_and_redo(&before);
    }
}

#[test]
fn an_overdub_keeps_the_marks_of_the_notes_it_is_played_onto() {
    // Onto one clip.
    for (made, by) in [(Ai, Person), (Person, Ai)] {
        let mut s = Song::new();
        let clip = s.write(author_of(made), &[n(0, 60), n(Q, 61), n(3 * Q, 62)]);
        let before = s.doc.clone();
        let played = new_take(by, 0, 4 * Q, &[(2 * Q, 70)]);
        let (e, added) = overdub_recording(&s.doc, T1, played).unwrap();
        s.by(author_of(by), e);
        assert_eq!(added.clip, clip);
        assert_eq!(
            s.marks(clip),
            [
                (0, 60, made),
                (Q, 61, made),
                (2 * Q, 70, by),
                (3 * Q, 62, made)
            ],
            "{made:?} by {by:?}"
        );
        s.undo_and_redo(&before);
    }

    // Onto two clips, each with a take that is not shown.
    for (first, second, by) in orders_and_authors() {
        let mut s = Song::new();
        let a = s.write(author_of(first), &[n(0, 60), n(Q, 61)]);
        let b = s.write(author_of(second), &[n(64 * Q, 62), n(65 * Q, 63)]);
        for (clip, made) in [(a, first), (b, second)] {
            let (_, c) = s.doc.clip(clip).unwrap();
            let again = new_take(made, c.start, c.end - c.start, &[(2 * Q, 50)]);
            let (e, _) = add_recording(&s.doc, T1, vec![again], 0).unwrap();
            s.by(author_of(made), e);
        }
        let before = s.doc.clone();
        let shown: Vec<_> = [s.marks(a), s.marks(b)].concat();
        assert_eq!(shown, [(2 * Q, 50, first), (66 * Q, 50, second)]);
        let hidden: Vec<Arc<Take>> = (s.doc.tracks[0].clips.iter())
            .map(|c| c.keys()[0].take.clone())
            .collect();
        let played = new_take(by, 0, 128 * Q, &[(3 * Q, 70), (67 * Q, 71)]);
        let (e, added) = overdub_recording(&s.doc, T1, played).unwrap();
        s.by(author_of(by), e);
        assert_eq!(added.clip, a);
        assert_eq!(s.doc.tracks[0].clips.len(), 1);

        let mut want = shown.clone();
        want.extend([(3 * Q, 70, by), (67 * Q, 71, by)]);
        want.sort();
        assert_eq!(s.marks(a), want, "{first:?} {second:?} by {by:?}");
        let now = s.takes();
        assert_eq!(now.len(), 3);
        for old in &hidden {
            assert!(
                now.iter().any(|t| Arc::ptr_eq(t, old)),
                "the take {:?} is the one it was ({first:?} {second:?} by {by:?})",
                old.id
            );
        }
        s.undo_and_redo(&before);
    }
}

#[test]
fn a_take_two_clips_share_stays_one_take() {
    let mut s = Song::new();
    let clip = s.write(Author::Person, &[n(0, 60), n(5 * Q, 64)]);
    let split = arrange::split_clips(&s.doc, &[clip], 4 * Q).unwrap();
    s.ai(split.edit);
    let takes: Vec<_> = (s.doc.tracks[0].clips.iter())
        .map(|c| c.active_take().take.clone())
        .collect();
    for (i, a) in takes.iter().enumerate() {
        for b in &takes[i + 1..] {
            assert!(a.id != b.id || Arc::ptr_eq(a, b), "one id, one take");
        }
    }
}

#[test]
fn single_values_are_whoever_set_them_last() {
    let mut s = Song::new();
    let strip = StripId::Track(T1);
    s.ai(mixer::set_gain(&s.doc, strip, Gain::from_db(-6.0)).unwrap());
    assert_eq!(s.of(Thing::Volume(strip)), Ai);
    assert_eq!(s.of(Thing::Pan(strip)), Person);
    s.person(mixer::set_gain(&s.doc, strip, Gain::from_db(-4.0)).unwrap());
    assert_eq!(s.of(Thing::Volume(strip)), AiEdited);
    s.ai(mixer::set_gain(&s.doc, strip, Gain::from_db(-9.0)).unwrap());
    assert_eq!(s.of(Thing::Volume(strip)), Ai);
    s.ai(mixer::set_send(&s.doc, T1, Bus::B, Gain::from_db(-12.0)).unwrap());
    assert_eq!(s.of(Thing::Send(T1, Bus::B)), Ai);
    assert_eq!(s.of(Thing::Send(T1, Bus::A)), Person);
    s.ai(timeline::set_tempo(&s.doc, Tempo::from_centi(12_000).unwrap()).unwrap());
    assert_eq!(s.of(Thing::Tempo(0)), Ai);

    let r = record(&s.doc);
    let kinds: Vec<_> = r
        .values
        .iter()
        .map(|g| (g.kind, g.ai, g.ai_edited))
        .collect();
    assert_eq!(
        kinds,
        [
            (ValueKind::Volume, 1, 0),
            (ValueKind::Send, 1, 0),
            (ValueKind::Tempo, 1, 0)
        ]
    );
    assert_eq!(r.value_counts(), (3, 0));
    assert!(!r.all_person());
}

#[test]
fn an_effect_the_ai_puts_and_the_values_it_sets() {
    let mut s = Song::new();
    let strip = StripId::Track(T1);
    s.ai(mixer::add_effect(&s.doc, strip, 0, EffectKind::Compressor).unwrap());
    let id = s.doc.tracks[0].channel.inserts[0].as_ref().unwrap().id;
    assert_eq!(s.of(Thing::Effect(id)), Ai);
    // The values it starts with are nobody's decision.
    assert_eq!(record(&s.doc).value_counts(), (0, 0));

    s.ai(mixer::set_param(&s.doc, strip, 0, EffectKind::Compressor, 0, -30.0).unwrap());
    s.ai(mixer::set_param(&s.doc, strip, 0, EffectKind::Compressor, 1, 6.0).unwrap());
    assert_eq!(s.of(Thing::Param(id, 0)), Ai);
    s.person(mixer::set_param(&s.doc, strip, 0, EffectKind::Compressor, 1, 3.0).unwrap());
    s.person(mixer::set_param(&s.doc, strip, 0, EffectKind::Compressor, 2, 20.0).unwrap());
    assert_eq!(s.of(Thing::Param(id, 1)), AiEdited);
    assert_eq!(s.of(Thing::Param(id, 2)), Person);
    assert_eq!(s.of(Thing::Effect(id)), Ai);
    let r = record(&s.doc);
    assert_eq!(
        r.values,
        [ValueGroup {
            kind: ValueKind::Effect(EffectKind::Compressor),
            ai: 1,
            ai_edited: 1
        }]
    );
    assert_eq!((r.effects.ai, r.effects.with_ai()), (1, 1));

    // Another effect in the slot is a new effect, the person's: the AI's is gone, and
    // undo brings it back.
    s.person(mixer::replace_effect(&s.doc, strip, 0, EffectKind::Reverb).unwrap());
    assert!(s.doc.made.is_empty());
    s.h.undo(&mut s.doc);
    assert_eq!(s.of(Thing::Effect(id)), Ai);
    assert_eq!(s.of(Thing::Param(id, 1)), AiEdited);
    s.person(mixer::remove_effect(&s.doc, strip, 0).unwrap());
    assert!(s.doc.made.is_empty());
}

#[test]
fn an_effect_the_person_puts_has_no_mark_until_the_ai_sets_a_value() {
    let mut s = Song::new();
    let strip = StripId::Master;
    s.person(mixer::add_effect(&s.doc, strip, 1, EffectKind::Compressor).unwrap());
    assert!(s.doc.made.is_empty());
    let id = s.doc.master.inserts[1].as_ref().unwrap().id;
    s.ai(mixer::set_param(&s.doc, strip, 1, EffectKind::Compressor, 0, -24.0).unwrap());
    assert_eq!(s.of(Thing::Param(id, 0)), Ai);
    assert_eq!(s.of(Thing::Effect(id)), Person);
    s.ai(mixer::toggle_bypass(&s.doc, strip, 1).unwrap());
    assert_eq!(s.of(Thing::Effect(id)), PersonAiEdited);
}

#[test]
fn lyric_lines_and_lanes() {
    let mut s = Song::new();
    let (e, mine) = lyrics::add_lyric(&s.doc, 0, "きみの声が").unwrap();
    s.person(e);
    let (e, its) = lyrics::add_lyric(&s.doc, 4 * Q, "夜をこえて").unwrap();
    s.ai(e);
    assert_eq!(
        (s.of(Thing::Lyric(mine)), s.of(Thing::Lyric(its))),
        (Person, Ai)
    );
    s.ai(lyrics::set_lyric(&s.doc, mine, "きみの声は").unwrap());
    s.person(lyrics::set_lyric(&s.doc, its, "夜をこえた").unwrap());
    assert_eq!(
        (s.of(Thing::Lyric(mine)), s.of(Thing::Lyric(its))),
        (PersonAiEdited, AiEdited)
    );
    let r = record(&s.doc);
    assert_eq!((r.lyrics.ai_edited, r.lyrics.person_ai_edited), (1, 1));
    s.person(lyrics::delete_lyric(&s.doc, its).unwrap());
    assert_eq!(s.of(Thing::Lyric(its)), Person);
    assert_eq!(s.doc.made.iter().count(), 1);

    let lane = Thing::Lane(LaneHome::Track(T1), AutoTarget::Volume);
    let (e, _) =
        automation::add_lane(&s.doc, LaneHome::Track(T1), AutoTarget::Volume, false).unwrap();
    s.ai(e);
    assert_eq!(s.of(lane), Ai);
    assert_eq!(record(&s.doc).lanes.ai, 1);
    // Taken away and made again by the person, it is the person's.
    s.person(automation::delete_lane(&s.doc, LaneHome::Track(T1), AutoTarget::Volume).unwrap());
    let (e, _) =
        automation::add_lane(&s.doc, LaneHome::Track(T1), AutoTarget::Volume, false).unwrap();
    s.person(e);
    assert_eq!(s.of(lane), Person);
}

#[test]
fn a_track_the_ai_adds_has_its_sound_and_a_changed_step_keeps_its_author() {
    let mut s = Song::new();
    let (e, track) = edit::add_track(
        &s.doc,
        None,
        crate::InstrumentRef::GRAND_PIANO,
        crate::Language::Ja,
    )
    .unwrap();
    s.ai(e);
    assert_eq!(s.of(Thing::Instrument(track)), Ai);
    // What a new track starts with is nobody's decision.
    assert_eq!(s.of(Thing::Volume(StripId::Track(track))), Person);
    assert_eq!(s.of(Thing::Send(track, Bus::A)), Person);

    // The last step, made by the AI, is changed afterwards (as a plugin's first state
    // is): what it holds now is still the AI's, whoever is at the screen.
    let w = notes::write_notes(&s.doc, WriteAt::Track(track), &[n(0, 60)]).unwrap();
    let clip = w.clip;
    s.ai(w.edit);
    let more = notes::write_notes(&s.doc, WriteAt::Clip(clip), &[n(Q, 64)]).unwrap();
    assert_eq!(s.h.author(), Author::Person);
    assert!(s.h.amend(&mut s.doc, more.edit.doc));
    assert_eq!(s.marks(clip), [(0, 60, Ai), (Q, 64, Ai)]);
    s.h.undo(&mut s.doc);
    assert!(s.doc.clip(clip).is_none());
}

#[test]
fn a_mixed_history_gives_the_shares() {
    let mut s = Song::new();
    // 6 notes played, 4 written by the AI, of which the person fixes 1.
    let mine = s.write(
        Author::Person,
        &(0..6).map(|i| n(i * Q, 60 + i as u8)).collect::<Vec<_>>(),
    );
    let its = s.write(
        Author::Ai,
        &(0..4)
            .map(|i| n((64 + i) * Q, 48 + i as u8))
            .collect::<Vec<_>>(),
    );
    assert_ne!(mine, its);
    let m = notes::move_notes(&s.doc, its, &[3], 0, 2, false).unwrap();
    s.person(m.edit);
    let r = record(&s.doc);
    assert_eq!(
        r.notes,
        Counts {
            person: 6,
            ai: 3,
            ai_edited: 1,
            person_ai_edited: 0
        }
    );
    // A trimmed-off note does not count, as it does not sound.
    let t = arrange::set_clip_length(&s.doc, its, 2 * Q).unwrap();
    s.person(t);
    let r = record(&s.doc);
    assert_eq!((r.notes.ai, r.notes.ai_edited), (2, 0));
    // Back at the first step everything is the person's again.
    s.h.jump(&mut s.doc, 1);
    assert!(record(&s.doc).all_person());
}

#[test]
fn the_book_of_a_read_song_keeps_only_what_the_song_has() {
    let s = Song::new();
    let book = MadeBook::for_doc(
        &s.doc,
        [
            (Thing::Volume(StripId::Track(T1)), Ai),
            (Thing::Volume(StripId::Track(TrackId(9))), Ai),
            (Thing::Clip(ClipId(77)), AiEdited),
            (Thing::Tempo(0), AiEdited),
            (Thing::Pan(StripId::Master), Person),
        ],
    );
    assert_eq!(
        book.iter().collect::<Vec<_>>(),
        [
            (Thing::Volume(StripId::Track(T1)), Ai),
            (Thing::Tempo(0), AiEdited)
        ]
    );
}
