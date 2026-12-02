//! Through the rules: what a point keeps, that it is no step, and when it goes.

use meloet_protocol::{
    AiCommand, AiPointView, Command, NotesCommand, SelectMode, SongCommand, StatusMessage,
};

use crate::ai::{AiAnswer, AiAsk};
use crate::ai_point::AiPointed;
use crate::play::tests::{cmd, open_song, ready, record_once, status};
use crate::state::{Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;

fn recorded() -> Model {
    let mut m = ready();
    cmd(&mut m, Command::Ai(AiCommand::SetAiLink { on: true }));
    record_once(
        &mut m,
        &[
            (60, 0.0, 100.0),
            (64, Q as f64, (Q + 120) as f64),
            (67, (2 * Q) as f64, (2 * Q + 40) as f64),
        ],
        (5 * Q / 2) as f64,
    );
    m
}

fn pointed(m: &mut Model) -> Option<AiPointed> {
    m.handle(Input::Ai(AiAsk::Pointed));
    match m.take_ai_answer() {
        Some(AiAnswer::Pointed(p)) => p.map(|p| *p),
        other => panic!("{other:?}"),
    }
}

fn select_notes(m: &mut Model, notes: &[u32]) {
    let take = m.view().piano_roll.take.expect("a take shown");
    cmd(
        m,
        Command::Notes(NotesCommand::SelectNotes {
            take,
            notes: notes.to_vec(),
            mode: SelectMode::Replace,
        }),
    );
}

#[test]
fn a_point_keeps_the_selection_the_play_line_and_the_note_and_is_no_step() {
    let mut m = recorded();
    select_notes(&mut m, &[1, 2]);
    let steps = m.view().song.undo_count;
    let changes = m.play.changes();

    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi {
            note: "  ここを跳ねさせて  ".into(),
        }),
    );
    assert_eq!(status(&m), Some(StatusMessage::PointedForAi));
    assert_eq!(
        m.view().workspace.ai_point,
        Some(AiPointView {
            note: "ここを跳ねさせて".into()
        })
    );
    assert_eq!(m.view().song.undo_count, steps, "no step");
    assert_eq!(m.play.changes(), changes, "the song did not change");

    let p = pointed(&mut m).expect("a point");
    assert_eq!(p.note, "ここを跳ねさせて");
    let doc = &m.play.song().doc;
    assert_eq!(p.track, Some(doc.tracks[0].id));
    let notes = p.notes.expect("notes");
    assert_eq!(notes.clip, doc.tracks[0].clips[0].id);
    assert_eq!(notes.total, 2);
    let keys: Vec<u8> = notes.notes.iter().map(|n| n.key).collect();
    assert_eq!(keys, [64, 67]);
    assert_eq!(notes.notes[0].index, 1);
    assert!(!p.changed_since);
    // The recording is the newest step.
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].index, 1);
}

#[test]
fn the_note_is_cut_at_its_longest() {
    let mut m = recorded();
    let long = "あ".repeat(meloet_protocol::AI_NOTE_MAX + 10);
    cmd(&mut m, Command::Ai(AiCommand::PointForAi { note: long }));
    let note = m.view().workspace.ai_point.expect("a point").note;
    assert_eq!(note.chars().count(), meloet_protocol::AI_NOTE_MAX);
}

#[test]
fn a_change_after_the_point_is_said_and_the_point_stays() {
    let mut m = recorded();
    select_notes(&mut m, &[0]);
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi {
            note: String::new(),
        }),
    );
    cmd(&mut m, Command::Song(SongCommand::Undo));
    let p = pointed(&mut m).expect("still kept");
    assert!(p.changed_since);
    assert_eq!(p.notes.expect("notes").notes[0].key, 60);
}

#[test]
fn a_new_point_takes_the_place_of_the_last_and_clear_takes_it_away() {
    let mut m = recorded();
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi { note: "1".into() }),
    );
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi { note: "2".into() }),
    );
    assert_eq!(pointed(&mut m).expect("a point").note, "2");
    cmd(&mut m, Command::Ai(AiCommand::ClearAiPoint));
    assert_eq!(m.view().workspace.ai_point, None);
    assert_eq!(pointed(&mut m), None);
}

#[test]
fn another_song_takes_the_point_away() {
    // Nothing unsaved, so that opening asks nothing.
    let mut m = ready();
    cmd(&mut m, Command::Ai(AiCommand::SetAiLink { on: true }));
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi { note: "x".into() }),
    );
    assert!(m.view().workspace.ai_point.is_some());
    let song = m.play.song().clone();
    open_song(&mut m, song);
    assert_eq!(m.view().workspace.ai_point, None);
    assert_eq!(pointed(&mut m), None);
}

#[test]
fn nothing_is_kept_while_the_link_is_off() {
    let mut m = recorded();
    cmd(&mut m, Command::Ai(AiCommand::SetAiLink { on: false }));
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi { note: "x".into() }),
    );
    assert_eq!(m.view().workspace.ai_point, None);
    assert_ne!(status(&m), Some(StatusMessage::PointedForAi));

    cmd(&mut m, Command::Ai(AiCommand::SetAiLink { on: true }));
    cmd(
        &mut m,
        Command::Ai(AiCommand::PointForAi { note: "x".into() }),
    );
    cmd(&mut m, Command::Ai(AiCommand::SetAiLink { on: false }));
    assert_eq!(m.view().workspace.ai_point, None, "not shown while off");
}

#[test]
fn a_point_is_not_a_write_of_a_batch() {
    assert!(!crate::ai::batchable(&AiAsk::Pointed));
}
