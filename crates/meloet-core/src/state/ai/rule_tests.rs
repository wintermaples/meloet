//! A rule handed to the core thread (`crate::ai::Rule`): one step of the AI link's, or
//! nothing, under the conditions of every other write.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use meloet_model::edit;
use meloet_model::made::Made;
use meloet_model::{BuiltinInstrument, ClipId, Doc, Note, TrackId};
use meloet_protocol::{
    ArrangeCommand, Command, MixerCommand, NotesCommand, SongCommand, TracksCommand,
    TransportCommand,
};

use crate::ai::rule::testing::{write_clip, write_track};
use crate::ai::{AiAnswer, AiAsk, AiBusy, AiDone, AiInstrument, AiRefusal, Rule, refusal};
use crate::settings::Settings;
use crate::state::{Input, Model};

fn ask(m: &mut Model, ask: AiAsk) -> AiAnswer {
    m.handle(Input::Ai(ask));
    m.take_ai_answer().expect("an answer")
}

fn done(m: &mut Model, a: AiAsk) -> AiDone {
    match ask(m, a.clone()) {
        AiAnswer::Done(done) => *done,
        other => panic!("{a:?}: {other:?}"),
    }
}

fn refused(m: &mut Model, a: AiAsk) -> AiRefusal {
    match ask(m, a.clone()) {
        AiAnswer::Refused(refusal) => refusal,
        other => panic!("{a:?}: {other:?}"),
    }
}

fn in_batch(batch: u64, ask: AiAsk) -> AiAsk {
    AiAsk::InBatch {
        batch,
        ask: Box::new(ask),
    }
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

/// The song, but for the ids it has given out: those never come back.
fn doc(m: &Model) -> Doc {
    Doc {
        next_id: 0,
        ..m.ai_song().song.doc
    }
}

/// Steps done, steps that can be redone.
fn counts(m: &Model) -> (u32, u32) {
    let history = m.view().history;
    (history.current, history.redo)
}

/// The marks of the notes of the first clip of the first track, with their keys.
fn marks(m: &Model) -> Vec<(u8, Made)> {
    let doc = doc(m);
    let take = &doc.tracks[0].clips[0].active_take().take;
    take.notes.iter().map(|n| (n.key, n.made)).collect()
}

/// A rule that writes one note into track 1 and counts how often it was run.
fn counted(runs: &Arc<AtomicU32>, key: u8) -> AiAsk {
    let runs = runs.clone();
    AiAsk::Rule(Rule::new("write notes", move |view| {
        runs.fetch_add(1, Ordering::Relaxed);
        let at = meloet_model::notes::WriteAt::Track(view.doc.tracks[0].id);
        let edited = meloet_model::notes::write_notes(view.doc, at, &[note(0, key)]);
        Ok(edited.map_err(refusal)?.edit)
    }))
}

fn delete_clip(clip: u32) -> AiAsk {
    AiAsk::Rule(Rule::new("delete clips", move |view| {
        edit::delete_clips(view.doc, &[ClipId(clip)], false).map_err(refusal)
    }))
}

fn rename(track: u32, name: &str) -> Command {
    Command::Tracks(TracksCommand::RenameTrack {
        track,
        name: name.into(),
    })
}

#[test]
fn a_rule_is_one_step_with_the_ai_mark() {
    let m = &mut Model::new(Settings::default());
    let wrote = done(m, write_track(1, vec![note(0, 60), note(480, 64)]));
    assert_eq!(counts(m), (1, 0));
    assert_eq!(wrote.undo_count, 1);
    assert_eq!(
        wrote.step.as_ref(),
        m.play.history_rows(1, 1).first(),
        "the answer names the step's row"
    );
    assert_eq!(
        (wrote.clip, wrote.take, wrote.track),
        (None, None, None),
        "what a rule wrote, only the rule knows"
    );
    assert!(wrote.ticket.is_none() && !wrote.pending);
    assert_eq!(marks(m), [(60, Made::Ai), (64, Made::Ai)]);

    // The next step of the person is the person's.
    m.handle(Input::Command(Command::Arrange(
        ArrangeCommand::OpenPianoRoll { track: 1 },
    )));
    let take = doc(m).tracks[0].clips[0].active_take_id().0;
    m.handle(Input::Command(Command::Notes(NotesCommand::AddNote {
        take: Some(take),
        start: 960,
        length: 480,
        key: 67,
        velocity: 90,
    })));
    assert_eq!(counts(m), (2, 0));
    assert_eq!(
        marks(m),
        [(60, Made::Ai), (64, Made::Ai), (67, Made::Person)]
    );
}

#[test]
fn a_rule_that_refuses_is_no_step() {
    let m = &mut Model::new(Settings::default());
    let before = doc(m);
    let place = m.play.song_place();
    for refusal in [
        AiRefusal::NoSuchTrack(9),
        AiRefusal::Unchanged,
        AiRefusal::Cannot("no".into()),
    ] {
        let said = refusal.clone();
        let rule = Rule::new("write notes", move |_| Err(said.clone()));
        assert_eq!(refused(m, AiAsk::Rule(rule)), refusal);
    }
    // The model's own "nothing to do".
    assert_eq!(refused(m, write_track(1, Vec::new())), AiRefusal::Unchanged);
    assert_eq!(refused(m, write_track(9, vec![note(0, 60)])), {
        AiRefusal::NoSuchTrack(9)
    });
    assert_eq!(counts(m), (0, 0));
    assert_eq!(doc(m), before);
    assert_eq!(m.play.song_place(), place, "the history is where it was");
    assert!(!m.ai_song().unsaved);
}

#[test]
fn a_rule_in_a_batch_merges_and_rewinds_with_the_batch() {
    let m = &mut Model::new(Settings::default());
    let t = doc(m).tracks[0].id.0;
    done(m, write_track(1, vec![note(0, 60)]));
    let before = doc(m);
    let clip = before.tracks[0].clips[0].id.0;

    done(m, AiAsk::Begin { batch: 1 });
    done(m, in_batch(1, write_clip(clip, vec![note(480, 64)])));
    done(m, in_batch(1, AiAsk::Screen(rename(t, "a"))));
    done(m, in_batch(1, write_clip(clip, vec![note(960, 67)])));
    assert_eq!(
        counts(m),
        (4, 0),
        "steps as usual until the batch is closed"
    );
    let after = doc(m);
    let closed = done(m, AiAsk::Commit { batch: 1 });
    assert_eq!(closed.undo_count, 2);
    assert_eq!(counts(m), (2, 0));
    assert_eq!(closed.step.as_ref(), m.play.history_rows(2, 2).first());
    assert_eq!(doc(m), after);
    m.handle(Input::Command(Command::Song(SongCommand::Undo)));
    assert_eq!(doc(m), before);
    assert_eq!(counts(m), (1, 1));
    m.handle(Input::Command(Command::Song(SongCommand::Redo)));
    assert_eq!(doc(m), after);
    assert_eq!(marks(m), [(60, Made::Ai), (64, Made::Ai), (67, Made::Ai)]);
    m.handle(Input::Command(Command::Song(SongCommand::Undo)));

    // Taken back: the song, the steps, and the step that could be redone.
    done(m, AiAsk::Begin { batch: 2 });
    done(m, in_batch(2, write_clip(clip, vec![note(480, 72)])));
    done(m, in_batch(2, write_clip(clip, vec![note(960, 74)])));
    assert_eq!(counts(m), (3, 0));
    done(m, AiAsk::Rollback { batch: 2 });
    assert_eq!(doc(m), before);
    assert_eq!(counts(m), (1, 1));
    m.handle(Input::Command(Command::Song(SongCommand::Redo)));
    assert_eq!(doc(m), after);
}

#[test]
fn a_rule_is_not_run_where_no_write_is_taken() {
    let runs = Arc::new(AtomicU32::new(0));

    // While a batch is open, only as an ask of that batch.
    let m = &mut Model::new(Settings::default());
    done(m, AiAsk::Begin { batch: 1 });
    assert_eq!(refused(m, counted(&runs, 60)), AiRefusal::BatchOpen);
    assert_eq!(
        refused(m, in_batch(2, counted(&runs, 60))),
        AiRefusal::BatchLost
    );
    done(m, AiAsk::Commit { batch: 1 });
    assert_eq!(
        refused(m, in_batch(1, counted(&runs, 60))),
        AiRefusal::BatchLost
    );
    assert_eq!(counts(m), (0, 0));
    assert_eq!(runs.load(Ordering::Relaxed), 0);

    done(m, counted(&runs, 60));
    assert_eq!(runs.load(Ordering::Relaxed), 1, "run once");
}

#[test]
fn a_rule_while_recording_is_refused() {
    let runs = Arc::new(AtomicU32::new(0));
    let m = &mut crate::state::tests::playing();
    m.handle(Input::Command(Command::Transport(TransportCommand::Record)));
    let busy = m.ai_song().busy.expect("counting in or recording");
    assert!(
        matches!(busy, AiBusy::CountingIn | AiBusy::Recording),
        "{busy:?}"
    );
    assert_eq!(refused(m, counted(&runs, 60)), AiRefusal::Busy(busy));
    // The same refusal as an ask core knows.
    let added = AiAsk::AddTrack {
        instrument: AiInstrument::Builtin(BuiltinInstrument::GrandPiano),
    };
    assert_eq!(refused(m, added), AiRefusal::Busy(busy));
    assert_eq!(m.ai_song().undo_count, 0);
    assert_eq!(runs.load(Ordering::Relaxed), 0);
}

#[test]
fn a_held_intent_waits_for_a_batch_of_rules() {
    let m = &mut Model::new(Settings::default());
    let t = doc(m).tracks[0].id.0;
    done(m, AiAsk::Begin { batch: 1 });
    done(m, in_batch(1, write_track(1, vec![note(0, 60)])));
    assert!(m.handle(Input::Command(rename(t, "p"))).is_empty());
    assert!(
        m.handle(Input::Command(Command::Mixer(MixerCommand::ToggleMute {
            track: t
        })))
        .is_empty()
    );
    let clip = doc(m).tracks[0].clips[0].id.0;
    done(m, in_batch(1, write_clip(clip, vec![note(480, 64)])));
    assert_eq!(counts(m), (2, 0), "only the batch's steps so far");
    assert_ne!(doc(m).tracks[0].name, "p");
    assert_eq!(m.held_counts(), (2, 0));
    assert_eq!(m.take_held(), None, "nothing is served while it is open");

    let closed = done(m, AiAsk::Commit { batch: 1 });
    assert_eq!(counts(m), (1, 0));
    let mut served = 0;
    while let Some(held) = m.take_held() {
        m.handle(held);
        served += 1;
    }
    assert_eq!(served, 2);
    assert_eq!(counts(m), (3, 0), "the name and the mute, each a step");
    assert_eq!(m.play.history_rows(1, 1).pop(), closed.step);
    let now = doc(m);
    assert_eq!(now.tracks[0].name, "p");
    assert!(now.tracks[0].muted);
    assert_eq!(marks(m), [(60, Made::Ai), (64, Made::Ai)]);
}

#[test]
fn undo_after_a_rule_brings_back_the_song_and_the_selection() {
    let m = &mut Model::new(Settings::default());
    let t = TrackId(doc(m).tracks[0].id.0);
    m.handle(Input::Command(Command::Arrange(
        ArrangeCommand::OpenPianoRoll { track: t.0 },
    )));
    for (take, start) in [(false, 0), (true, 480)] {
        let take = take.then(|| doc(m).tracks[0].clips[0].active_take_id().0);
        m.handle(Input::Command(Command::Notes(NotesCommand::AddNote {
            take,
            start,
            length: 480,
            key: 60,
            velocity: 90,
        })));
    }
    let clip = doc(m).tracks[0].clips[0].id.0;
    m.handle(Input::Command(Command::Arrange(
        ArrangeCommand::SelectClip { clip: Some(clip) },
    )));
    let before = doc(m);
    let notes = m.view().piano_roll.selected_notes;
    assert_eq!(notes.len(), 1, "the note drawn last is selected");
    assert_eq!(m.view().arrange.selected_clips, [clip]);

    // A rule that takes away the selected note.
    let picked = notes[0].start as usize;
    done(
        m,
        AiAsk::Rule(Rule::new("delete notes", move |view| {
            let deleted =
                meloet_model::notes::delete_notes(view.doc, ClipId(clip), &[picked], false);
            Ok(deleted.map_err(refusal)?.edit)
        })),
    );
    assert_eq!(counts(m), (3, 0));
    assert_ne!(doc(m), before);
    assert!(
        m.view().piano_roll.selected_notes.is_empty(),
        "the note is gone, and what was selected with it"
    );
    m.handle(Input::Command(Command::Song(SongCommand::Undo)));
    assert_eq!(doc(m), before);
    assert_eq!(counts(m), (2, 1));
    assert_eq!(m.view().piano_roll.selected_notes, notes);
    assert_eq!(m.view().arrange.selected_clips, [clip]);

    // A rule that takes away the selected clip.
    done(m, delete_clip(clip));
    assert_eq!(counts(m), (3, 0));
    assert!(doc(m).tracks[0].clips.is_empty());
    assert!(m.view().arrange.selected_clips.is_empty());
    m.handle(Input::Command(Command::Song(SongCommand::Undo)));
    assert_eq!(doc(m), before);
    assert_eq!(m.view().arrange.selected_clips, [clip]);
    assert_eq!(m.view().arrange.selected_clip, Some(clip));
    m.handle(Input::Command(Command::Song(SongCommand::Redo)));
    assert!(m.view().arrange.selected_clips.is_empty());
    // The AI link's own undo, too.
    done(m, AiAsk::Undo);
    assert_eq!(doc(m), before);
    assert_eq!(m.view().arrange.selected_clips, [clip]);
}
