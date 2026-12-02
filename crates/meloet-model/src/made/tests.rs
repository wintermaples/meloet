use std::sync::Arc;

use super::*;
use crate::effects::EffectKind;
use crate::lyrics;
use crate::notes::{self, WriteAt};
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

struct Song {
    doc: Doc,
    h: History,
}

impl Song {
    fn new() -> Song {
        Song {
            doc: Doc::new_default(),
            h: History::new(),
        }
    }

    fn by(&mut self, author: Author, edit: Edit) {
        self.h.set_author(author);
        self.h.apply(&mut self.doc, edit);
        self.h.set_author(Author::Person);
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

#[test]
fn joined_clips_keep_each_notes_mark() {
    let mut s = Song::new();
    let a = s.write(Author::Ai, &[n(0, 60)]);
    let b = s.write(Author::Person, &[n(64 * Q, 62)]);
    assert_ne!(a, b);
    let (e, joined) = arrange::join_clips(&s.doc, &[a, b]).unwrap();
    s.person(e);
    let marks: Vec<Made> = s.marks(joined).iter().map(|m| m.2).collect();
    assert_eq!(marks, [Ai, Person]);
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
