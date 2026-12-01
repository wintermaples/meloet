//! Round 14 N7 in the song file: the marks come back as they were, a song that is all the
//! person's is written as before, and a mark that is not understood reads as the person's.

use serde_json::{Value, json};

use meloet_model::made::{Made, Thing, record};
use meloet_model::mixer::{self, Gain};
use meloet_model::{Author, Bus, Edit, History, Note, StripId, TrackId, WriteAt, lyrics, notes};

use super::*;

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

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

fn by(song: &mut Song, h: &mut History, author: Author, edit: Edit) {
    h.set_author(author);
    h.apply(&mut song.doc, edit);
}

/// The person plays 4 notes; the AI link writes 6 after them, of which the person moves 2
/// that are not next to each other; the AI link sets the fader, a send and a value of a
/// compressor it puts in, writes a lyric line and moves one of the person's notes.
fn song() -> Song {
    let mut song = Song::new_default();
    let h = &mut History::new();
    let t1 = TrackId(1);
    let mine: Vec<Note> = (0..4).map(|i| n(i * Q, 60 + i as u8)).collect();
    let w = notes::write_notes(&song.doc, WriteAt::Track(t1), &mine).unwrap();
    let clip = w.clip;
    by(&mut song, h, Author::Person, w.edit);
    let its: Vec<Note> = (4..10).map(|i| n(i * Q, 60 + i as u8)).collect();
    let w = notes::write_notes(&song.doc, WriteAt::Clip(clip), &its).unwrap();
    by(&mut song, h, Author::Ai, w.edit);
    let m = notes::move_notes(&song.doc, clip, &[5, 8], 0, 12, false).unwrap();
    by(&mut song, h, Author::Person, m.edit);
    let m = notes::move_notes(&song.doc, clip, &[0], 0, -12, false).unwrap();
    by(&mut song, h, Author::Ai, m.edit);

    let strip = StripId::Track(t1);
    let e = mixer::set_gain(&song.doc, strip, Gain::from_db(-6.0)).unwrap();
    by(&mut song, h, Author::Ai, e);
    let e = mixer::set_send(&song.doc, t1, Bus::B, Gain::from_db(-12.0)).unwrap();
    by(&mut song, h, Author::Ai, e);
    let e = mixer::add_effect(&song.doc, strip, 0, EffectKind::Compressor).unwrap();
    by(&mut song, h, Author::Ai, e);
    let e = mixer::set_param(&song.doc, strip, 0, EffectKind::Compressor, 0, -30.0).unwrap();
    by(&mut song, h, Author::Ai, e);
    let e = mixer::set_param(&song.doc, strip, 0, EffectKind::Compressor, 0, -28.0).unwrap();
    by(&mut song, h, Author::Person, e);
    let (e, _) = lyrics::add_lyric(&song.doc, 0, "夜をこえて").unwrap();
    by(&mut song, h, Author::Ai, e);
    song
}

#[test]
fn the_marks_come_back_as_they_were() {
    let song = song();
    let before = record(&song.doc);
    assert_eq!(
        (
            before.notes.person,
            before.notes.ai,
            before.notes.ai_edited,
            before.notes.person_ai_edited
        ),
        (3, 4, 2, 1)
    );
    let bytes = encode(&song);
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["version"], json!(7));
    // Runs of the notes that are not the person's alone: first, count, mark.
    let take = (v["takes"].as_array().unwrap().iter())
        .find(|t| t.get("made").is_some())
        .unwrap();
    assert_eq!(
        take["made"],
        json!([
            [0, 1, 3],
            [4, 1, 1],
            [5, 1, 2],
            [6, 2, 1],
            [8, 1, 2],
            [9, 1, 1]
        ]),
        "{}",
        take["notes"]
    );
    let made = v["song"]["made"].as_array().unwrap();
    let insert = song.doc.tracks[0].channel.inserts[0].as_ref().unwrap().id.0;
    assert!(made.contains(&json!({"what": "volume", "strip": {"track": 1}, "by": 1})));
    assert!(made.contains(&json!({"what": "send", "track": 1, "bus": 1, "by": 1})));
    assert!(made.contains(&json!({"what": "effect", "insert": insert, "by": 1})));
    assert!(
        made.contains(&json!({"what": "param", "insert": insert, "param": "threshold", "by": 2}))
    );

    assert!(made.contains(&json!({"what": "lyric", "tick": 0, "by": 1})));

    let back = decode(&bytes).unwrap();
    // A line gets a new id when it is read; its mark is found by its tick.
    assert_eq!(
        back.doc.made.of(Thing::Lyric(back.doc.lyrics[0].id)),
        Made::Ai
    );
    assert_eq!(back.doc.made.iter().count(), song.doc.made.iter().count());
    assert_eq!(back.doc.tracks, song.doc.tracks);
    assert_eq!(record(&back.doc), before);
    let again: Value = serde_json::from_slice(&encode(&back)).unwrap();
    assert!(again["song"]["made"] == v["song"]["made"] && again["takes"] == v["takes"]);
}

#[test]
fn a_song_that_is_all_the_persons_is_written_as_before() {
    let mut song = Song::new_default();
    let h = &mut History::new();
    let w = notes::write_notes(&song.doc, WriteAt::Track(TrackId(1)), &[n(0, 60)]).unwrap();
    by(&mut song, h, Author::Person, w.edit);
    let v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    assert!(v["song"].get("made").is_none());
    assert!(v["takes"][0].get("made").is_none());
    assert_eq!(v["takes"][0]["notes"], json!([[0, 240, 60, 90]]));
}

#[test]
fn a_mark_that_is_not_understood_reads_as_the_persons() {
    let song = song();
    let mut v: Value = serde_json::from_slice(&encode(&song)).unwrap();
    let take = (v["takes"].as_array_mut().unwrap().iter_mut())
        .find(|t| t.get("made").is_some())
        .unwrap();
    // A run past the notes, a mark that is none, and something that is no run.
    take["made"] = json!([[4, 2, 1], [9, 5, 1], [0, 1, 9], "x", [6, 1, 2]]);
    let insert = song.doc.tracks[0].channel.inserts[0].as_ref().unwrap().id.0;
    v["song"]["made"] = json!([
        {"what": "volume", "strip": {"track": 1}, "by": 1},
        {"what": "volume", "strip": {"track": 99}, "by": 1},
        {"what": "clip", "id": 9999, "by": 1},
        {"what": "param", "insert": insert, "param": "noSuchParam", "by": 1},
        {"what": "pan", "strip": "master", "by": 7},
        {"what": "somethingNew", "by": 1},
        "x",
        {"what": "tempo", "tick": 0, "by": 2},
    ]);
    let back = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
    let marks: Vec<Made> = (back.doc.tracks[0].clips[0].active_take().take.notes.iter())
        .map(|n| n.made)
        .collect();
    use Made::{Ai, AiEdited, Person};
    assert_eq!(
        marks,
        [
            Person, Person, Person, Person, Ai, Ai, AiEdited, Person, Person, Person
        ]
    );
    assert_eq!(
        back.doc.made.iter().collect::<Vec<_>>(),
        [
            (Thing::Volume(StripId::Track(TrackId(1))), Ai),
            (Thing::Tempo(0), AiEdited)
        ]
    );
    // `made` that is no list at all.
    v["song"]["made"] = json!({"a": 1});
    v["takes"][0]["made"] = json!(3);
    assert!(decode(&serde_json::to_vec(&v).unwrap()).is_ok());
}
