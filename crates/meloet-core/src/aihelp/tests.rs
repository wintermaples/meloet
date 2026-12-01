use std::path::Path;

use meloet_model::effects::EffectKind;
use meloet_model::made::{Made, record};
use meloet_model::mixer::{self, Gain};
use meloet_model::{
    Author, Doc, Edit, History, Language, Note, StripId, TrackId, WriteAt, lyrics, notes,
};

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

struct Song {
    doc: Doc,
    h: History,
}

impl Song {
    fn by(&mut self, author: Author, edit: Edit) {
        self.h.set_author(author);
        self.h.apply(&mut self.doc, edit);
    }
}

/// 8 notes played and 4 written by the AI link, of which the person fixes 1; the lyrics
/// are the person's; the AI link sets a fader and a value of a compressor it puts in.
fn mixed() -> Song {
    let mut s = Song {
        doc: Doc::new_default(),
        h: History::new(),
    };
    let t1 = TrackId(1);
    let mine: Vec<Note> = (0..8).map(|i| n(i * Q, 60)).collect();
    let w = notes::write_notes(&s.doc, WriteAt::Track(t1), &mine).unwrap();
    let clip = w.clip;
    s.by(Author::Person, w.edit);
    let its: Vec<Note> = (8..12).map(|i| n(i * Q, 48)).collect();
    let w = notes::write_notes(&s.doc, WriteAt::Clip(clip), &its).unwrap();
    s.by(Author::Ai, w.edit);
    let m = notes::move_notes(&s.doc, clip, &[9], 0, 3, false).unwrap();
    s.by(Author::Person, m.edit);
    let (e, _) = lyrics::add_lyric(&s.doc, 0, "きみの声が").unwrap();
    s.by(Author::Person, e);
    let strip = StripId::Track(t1);
    let e = mixer::set_gain(&s.doc, strip, Gain::from_db(-6.0)).unwrap();
    s.by(Author::Ai, e);
    let e = mixer::add_effect(&s.doc, strip, 0, EffectKind::Compressor).unwrap();
    s.by(Author::Ai, e);
    let e = mixer::set_param(&s.doc, strip, 0, EffectKind::Compressor, 0, -30.0).unwrap();
    s.by(Author::Ai, e);
    s
}

#[test]
fn the_note_of_a_mixed_song() {
    let s = mixed();
    let r = record(&s.doc);
    assert_eq!(
        note_text("はじめての曲", &r, Language::Ja),
        "AI の使い方（「はじめての曲」）\n\
         meloet が、曲の中の記録から書きました。\n\
         \n\
         作詞：AI は使っていません。\n\
         歌：歌はありません。\n\
         演奏：AI の助けを使いました（ノート 12 個のうち、AI が書いた音 3、AI が書いて人が直した音 1）。\n\
         制作：AI の助けを使いました（AI が決めた値 2、AI が入れたエフェクト 1）。\n\
         \n\
         「AI」は AI リンクから入った変更、「人」は画面と鍵盤からの変更です。\n"
    );
    assert_eq!(
        note_text("First song", &r, Language::En),
        "Use of AI (\"First song\")\n\
         Written by meloet from the record kept in the song.\n\
         \n\
         Lyrics: No AI was used.\n\
         Vocals: There are no vocals.\n\
         Performance: AI helped (of 12 notes, 3 written by AI, 1 written by AI and changed by a person).\n\
         Production: AI helped (2 values set by AI, 1 effects put in by AI).\n\
         \n\
         \"AI\" is a change that came through the AI link; \"a person\" is a change from the screen or the keyboard.\n"
    );
}

#[test]
fn the_note_of_a_song_that_is_all_the_persons_and_of_an_empty_one() {
    let mut s = Song {
        doc: Doc::new_default(),
        h: History::new(),
    };
    let empty = note_text("a", &record(&s.doc), Language::Ja);
    assert!(empty.contains("作詞：歌詞はありません。\n"));
    assert!(empty.contains("演奏：ノートはありません。\n"));
    assert!(empty.contains("制作：AI は使っていません。\n"));
    let w = notes::write_notes(&s.doc, WriteAt::Track(TrackId(1)), &[n(0, 60)]).unwrap();
    s.by(Author::Person, w.edit);
    let text = note_text("a", &record(&s.doc), Language::Ja);
    assert!(text.contains("演奏：AI は使っていません。\n"));
    assert!(!text.contains("助け"));
}

#[test]
fn the_view_has_the_counts_and_the_note() {
    let s = mixed();
    let view = record_view(&s.doc, Language::Ja);
    assert_eq!(view.tracks.len(), 1);
    let notes = view.tracks[0].notes;
    assert_eq!(
        (
            notes.person,
            notes.ai,
            notes.ai_edited,
            notes.person_ai_edited
        ),
        (8, 3, 1, 0)
    );
    assert_eq!(view.notes, notes);
    assert_eq!(view.lyrics.person, 1);
    assert_eq!(
        view.values,
        [
            AiValueGroup {
                kind: AiValueKind::Volume,
                ai: 1,
                ai_edited: 0
            },
            AiValueGroup {
                kind: AiValueKind::Effect {
                    effect: meloet_protocol::EffectKind::Compressor
                },
                ai: 1,
                ai_edited: 0
            }
        ]
    );
    assert!(view.text.starts_with("AI の使い方（「"));
}

#[test]
fn where_the_note_goes_and_that_it_is_written_whole() {
    let dir = std::env::temp_dir().join(format!("r14aiwho-note-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("渡す用")).unwrap();
    let file = dir.join("はじめての曲.wav");
    assert_eq!(
        note_path(&file, false, Language::Ja),
        dir.join("はじめての曲（AI の使い方）.txt")
    );
    assert_eq!(
        note_path(&file, false, Language::En),
        dir.join("はじめての曲 (AI use).txt")
    );
    // Several files: one note in their folder.
    assert_eq!(
        note_path(&dir.join("はじめての曲 1 ピアノ.wav"), true, Language::Ja),
        dir.join("AI の使い方.txt")
    );
    // A folder the export made: inside it.
    assert_eq!(
        note_path(&dir.join("渡す用"), true, Language::Ja),
        dir.join("渡す用").join("AI の使い方.txt")
    );
    let path = note_path(&file, false, Language::Ja);
    write_note(&path, "a\n").unwrap();
    write_note(&path, "b\n").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "b\n");
    let left: Vec<_> = (std::fs::read_dir(&dir).unwrap())
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(write_note(Path::new("/no/such/folder/x.txt"), "a").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
