//! Who made what, through the whole of the rules: asks of the AI link and intents of the
//! screen on one song, the record's box, and the note beside an export.

use std::path::PathBuf;

use meloet_model::made::{Made, Thing};
use meloet_model::{Doc, Note, StripId, TrackId};
use meloet_protocol::{
    AiCommand, AiCounts, ArrangeCommand, Command, ExportCommand, MixerCommand, NotesCommand,
    SongCommand, StripRef,
};

use crate::ai::rule::testing::write_track;
use crate::ai::{AiAnswer, AiAsk, AiDone};
use crate::exporting::{ExportAsk, ExportDirs, ExportNews};
use crate::settings::Settings;
use crate::state::{Effect, Input, Model};

use Made::{Ai, AiEdited, Person};

fn done(m: &mut Model, ask: AiAsk) -> AiDone {
    m.handle(Input::Ai(ask.clone()));
    match m.take_ai_answer().expect("an answer") {
        AiAnswer::Done(done) => *done,
        other => panic!("{ask:?}: {other:?}"),
    }
}

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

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

fn doc(m: &Model) -> Doc {
    m.ai_song().song.doc
}

/// The marks of the notes of the first clip of the first track, with their keys.
fn marks(m: &Model) -> Vec<(u8, Made)> {
    let doc = doc(m);
    let take = &doc.tracks[0].clips[0].active_take().take;
    take.notes.iter().map(|n| (n.key, n.made)).collect()
}

fn take(m: &Model) -> u32 {
    doc(m).tracks[0].clips[0].active_take_id().0
}

#[test]
fn asks_of_the_ai_link_and_intents_of_the_screen_on_one_song() {
    let m = &mut Model::new(Settings::default());
    done(
        m,
        write_track(1, vec![note(0, 60), note(480, 64), note(960, 67)]),
    );
    assert_eq!(marks(m), [(60, Ai), (64, Ai), (67, Ai)]);
    let clip = doc(m).tracks[0].clips[0].id.0;
    cmd(
        m,
        Command::Arrange(ArrangeCommand::OpenPianoRoll { track: 1 }),
    );

    // The person moves one note and writes one.
    cmd(
        m,
        Command::Notes(NotesCommand::MoveNotes {
            take: take(m),
            notes: vec![1],
            ticks: 0,
            keys: 1,
            copy: false,
        }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::AddNote {
            take: Some(take(m)),
            start: 1440,
            length: 480,
            key: 72,
            velocity: 100,
        }),
    );
    assert_eq!(marks(m), [(60, Ai), (65, AiEdited), (67, Ai), (72, Person)]);
    assert_eq!(
        doc(m).made.of(Thing::Clip(meloet_model::ClipId(clip))),
        AiEdited
    );

    // A fader the AI link sets through an intent of the screen, and the person afterwards.
    let strip = StripRef::Track { id: 1 };
    let gain = |db: f32| {
        Command::Mixer(MixerCommand::SetGain {
            strip,
            db: Some(db),
            commit: true,
        })
    };
    done(m, AiAsk::Screen(gain(-3.0)));
    let volume = Thing::Volume(StripId::Track(TrackId(1)));
    assert_eq!(doc(m).made.of(volume), Ai);
    cmd(m, gain(-5.0));
    assert_eq!(doc(m).made.of(volume), AiEdited);

    // Undo goes back through all of it, and redo forward.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(doc(m).made.of(volume), Ai);
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(marks(m), [(60, Ai), (64, Ai), (67, Ai)]);
    assert_eq!(doc(m).made.of(volume), Person);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(marks(m), [(60, Ai), (65, AiEdited), (67, Ai)]);

    // What the person does after an ask is the person's again.
    cmd(
        m,
        Command::Notes(NotesCommand::AddNote {
            take: Some(take(m)),
            start: 3840,
            length: 480,
            key: 50,
            velocity: 100,
        }),
    );
    assert!(marks(m).contains(&(50, Person)));
}

#[test]
fn a_batch_of_the_ai_link_is_one_step_of_the_ai_links() {
    let m = &mut Model::new(Settings::default());
    cmd(
        m,
        Command::Notes(NotesCommand::AddNote {
            take: None,
            start: 0,
            length: 480,
            key: 60,
            velocity: 100,
        }),
    );
    let in_batch = |ask: AiAsk| AiAsk::InBatch {
        batch: 3,
        ask: Box::new(ask),
    };
    done(m, AiAsk::Begin { batch: 3 });
    done(m, in_batch(write_track(1, vec![note(480, 64)])));
    done(m, in_batch(write_track(1, vec![note(960, 67)])));
    let closed = done(m, AiAsk::Commit { batch: 3 });
    assert_eq!(closed.undo_count, 2);
    assert_eq!(marks(m), [(60, Person), (64, Ai), (67, Ai)]);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(marks(m), [(60, Person)]);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(marks(m), [(60, Person), (64, Ai), (67, Ai)]);
}

#[test]
fn the_box_shows_the_record_while_it_is_open() {
    let m = &mut Model::new(Settings::default());
    done(m, write_track(1, vec![note(0, 60), note(480, 64)]));
    assert_eq!(m.view().ai_help.record, None);
    cmd(m, Command::Ai(AiCommand::OpenAiRecord));
    let record = m.view().ai_help.record.expect("the record");
    let notes = AiCounts {
        person: 0,
        ai: 2,
        ai_edited: 0,
        person_ai_edited: 0,
    };
    assert_eq!(record.notes, notes);
    assert_eq!((record.tracks.len(), record.tracks[0].notes), (1, notes));
    assert!(record.text.contains("演奏：AI の助けを使いました"));
    // It follows the song.
    cmd(
        m,
        Command::Arrange(ArrangeCommand::OpenPianoRoll { track: 1 }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::MoveNotes {
            take: take(m),
            notes: vec![0],
            ticks: 0,
            keys: 2,
            copy: false,
        }),
    );
    let record = m.view().ai_help.record.expect("the record");
    assert_eq!((record.notes.ai, record.notes.ai_edited), (1, 1));
    // Opening and closing it is no step.
    let steps = m.view().history.total;
    cmd(m, Command::Ai(AiCommand::CloseAiRecord));
    assert_eq!(m.view().ai_help.record, None);
    assert_eq!(m.view().history.total, steps);
}

fn notes_of(effects: &[Effect]) -> Vec<(PathBuf, bool, String)> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::WriteAiNote {
                shown,
                several,
                text,
                ..
            } => Some((shown.clone(), *several, text.clone())),
            _ => None,
        })
        .collect()
}

/// Exports the song as one wav and returns what the news of its end asked for.
fn export(m: &mut Model) -> Vec<Effect> {
    let opened = cmd(m, Command::Export(ExportCommand::OpenExport));
    let job = (opened.iter())
        .find_map(|e| match e {
            Effect::Export(ExportAsk::Render(job)) => Some(job.id),
            _ => None,
        })
        .expect("a job");
    m.handle(Input::Export(ExportNews::Counted {
        job,
        percent: 100,
        peak_db: Some(-6.0),
        over: 0,
        length_s: 10,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: true,
    }));
    let started = cmd(m, Command::Export(ExportCommand::StartExport));
    let path = (started.iter())
        .find_map(|e| match e {
            Effect::Export(ExportAsk::Finish { target, .. }) => Some(target.path.clone()),
            _ => None,
        })
        .expect("a file to write");
    let ended = m.handle(Input::Export(ExportNews::Finished {
        job,
        files: vec![path],
        wave: vec![1; meloet_protocol::EXPORT_WAVE_BARS],
    }));
    cmd(m, Command::Export(ExportCommand::CloseExport));
    ended
}

#[test]
fn the_note_is_written_beside_an_export_only_while_the_switch_is_on() {
    let m = &mut Model::new(Settings::default()).with_export_dirs(ExportDirs {
        home: Some(PathBuf::from("/home/me")),
        usual: Some(PathBuf::from("/home/me/音楽")),
    });
    done(m, write_track(1, vec![note(0, 60)]));
    assert!(!m.view().ai_help.note_on_export);
    assert_eq!(notes_of(&export(m)), []);

    cmd(m, Command::Ai(AiCommand::SetAiNoteOnExport { on: true }));
    assert!(m.view().ai_help.note_on_export);
    let name = m.view().song.name;
    let written = notes_of(&export(m));
    assert_eq!(written.len(), 1);
    let (shown, several, text) = &written[0];
    assert_eq!(*shown, PathBuf::from(format!("/home/me/音楽/{name}.wav")));
    assert!(!several);
    assert!(text.starts_with(&format!("AI の使い方（「{name}」）\n")));
    assert!(text.contains("ノート 1 個のうち、AI が書いた音 1"));
    // News that comes after the run is done writes nothing again.
    let late = m.handle(Input::Export(ExportNews::PlacePicked(None)));
    assert_eq!(notes_of(&late), []);
}
