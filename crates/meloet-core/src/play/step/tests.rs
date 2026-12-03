use meloet_model::BuiltinInstrument as B;
use meloet_protocol::{
    ArrangeCommand, Band, ClipView, Command, NotesCommand, SongCommand, StatusMessage, StepName,
    TakeNotes, TransportCommand, TransportState, WorkspaceCommand,
};

use crate::ai::{AiAnswer, AiAsk, AiInstrument};
use crate::play::tests::{cmd, ready, status};
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const SIXTEENTH: u64 = Q / 4;

fn key(m: &mut Model, key: u8, down: bool) -> Vec<Effect> {
    m.handle(Input::StepKey {
        key,
        velocity: if down { 90 } else { 0 },
        down,
    })
}

fn chord(m: &mut Model, keys: &[u8]) {
    for &k in keys {
        key(m, k, true);
    }
    for &k in keys {
        key(m, k, false);
    }
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn line(m: &Model) -> u64 {
    m.view().transport.position
}

fn on(m: &Model) -> bool {
    m.view().piano_roll.step_input
}

fn clips(m: &Model, track: usize) -> Vec<ClipView> {
    m.view().song.tracks[track].clips.clone()
}

/// (song start, key, length, velocity) of the clip's shown take, in its order.
fn notes_of(m: &Model, clip: &ClipView) -> Vec<(u64, u8, u64, u8)> {
    let notes = TakeNotes::decode(&m.take_notes(clip.take_id).unwrap()).unwrap();
    let zero = (clip.start as i64 + clip.take_offset) as u64;
    (notes.notes.iter())
        .map(|n| {
            (
                zero + u64::from(n.start),
                n.key,
                u64::from(n.length),
                n.velocity,
            )
        })
        .collect()
}

fn selected(m: &Model) -> u32 {
    (m.view().piano_roll.selected_notes.iter())
        .map(|r| r.end - r.start)
        .sum()
}

/// The new song, its first track's clip of bars 1–4 shown in the piano roll, and 「1 音ずつ」
/// on with the play line at the song's head.
fn with_clip() -> (Model, ClipView) {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetStepInput { on: true }),
    );
    assert!(on(&m));
    let clip = clips(&m, 0)[0].clone();
    assert_eq!((clip.start, clip.end), (0, 4 * BAR));
    (m, clip)
}

#[test]
fn keys_held_together_are_one_step_written_as_they_come() {
    let (mut m, clip) = with_clip();
    let m = &mut m;
    let n = steps(m);
    key(m, 60, true);
    assert_eq!(steps(m), n + 1, "the first key writes at once");
    let now = clips(m, 0)[0].clone();
    assert_eq!(notes_of(m, &now), [(0, 60, SIXTEENTH, 90)]);
    key(m, 64, true);
    key(m, 67, true);
    assert_eq!(
        steps(m),
        n + 1,
        "the keys held with it are in the same step"
    );
    let now = clips(m, 0)[0].clone();
    assert_eq!(now.id, clip.id);
    assert_ne!(now.take_id, clip.take_id);
    assert_eq!(
        notes_of(m, &now),
        [
            (0, 60, SIXTEENTH, 90),
            (0, 64, SIXTEENTH, 90),
            (0, 67, SIXTEENTH, 90)
        ]
    );
    assert_eq!(selected(m), 3, "the chord is selected");
    let row = m.history_rows(n + 1, n + 1).pop().unwrap();
    assert_eq!(row.name, StepName::WriteNote);
    assert_eq!(line(m), 0, "not before all are let go");
    key(m, 64, false);
    key(m, 60, false);
    assert_eq!(line(m), 0);
    key(m, 67, false);
    assert_eq!(line(m), SIXTEENTH, "one grid step on");
    // A key let go again, or one never pressed here, does nothing.
    key(m, 67, false);
    key(m, 50, false);
    assert_eq!(line(m), SIXTEENTH);

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(steps(m), n);
    let back = clips(m, 0)[0].clone();
    assert_eq!(back.take_id, clip.take_id, "one undo takes the whole chord");
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(notes_of(m, &clips(m, 0)[0]).len(), 3);
}

#[test]
fn chords_follow_each_other_one_grid_step_apart() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    let n = steps(m);
    chord(m, &[60]);
    chord(m, &[62, 65]);
    chord(m, &[64]);
    assert_eq!(steps(m), n + 3);
    assert_eq!(line(m), 3 * SIXTEENTH);
    let starts: Vec<(u64, u8)> = (notes_of(m, &clips(m, 0)[0]).into_iter())
        .map(|(s, k, ..)| (s, k))
        .collect();
    assert_eq!(
        starts,
        [
            (0, 60),
            (SIXTEENTH, 62),
            (SIXTEENTH, 65),
            (2 * SIXTEENTH, 64)
        ]
    );
}

#[test]
fn the_grid_as_set_triplets_too_and_the_arrows() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    cmd(
        m,
        Command::Notes(NotesCommand::SetGrid {
            division: 8,
            triplet: true,
        }),
    );
    let third = Q / 3;
    chord(m, &[60]);
    assert_eq!(line(m), third);
    let notes = notes_of(m, &clips(m, 0)[0]);
    assert_eq!(notes[0].2, third, "an eighth triplet long");
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    assert_eq!(line(m), 2 * third);
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: false }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: false }),
    );
    assert_eq!(line(m), 0);
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: false }),
    );
    assert_eq!(line(m), 0, "not before the song's head");
    // Off the grid: to the line before or after.
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: third + 10 }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    assert_eq!(line(m), 2 * third);
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: third + 10 }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: false }),
    );
    assert_eq!(line(m), third);
    // A bar.
    cmd(
        m,
        Command::Notes(NotesCommand::SetGrid {
            division: 0,
            triplet: false,
        }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    assert_eq!(line(m), BAR);
    // Off, the arrows do nothing.
    cmd(m, Command::Notes(NotesCommand::SetStepInput { on: false }));
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    assert_eq!(line(m), BAR);
}

#[test]
fn the_shown_clip_grows_as_pasting_does() {
    let (mut m, clip) = with_clip();
    let m = &mut m;
    cmd(
        m,
        Command::Transport(TransportCommand::Locate {
            tick: 4 * BAR - SIXTEENTH,
        }),
    );
    chord(m, &[60]);
    chord(m, &[62]);
    let now = clips(m, 0)[0].clone();
    assert_eq!((now.id, now.start, now.end), (clip.id, 0, 5 * BAR));
    assert_eq!(
        (notes_of(m, &now).iter())
            .map(|n| (n.0, n.1))
            .collect::<Vec<_>>(),
        [(4 * BAR - SIXTEENTH, 60), (4 * BAR, 62)]
    );
    assert_eq!(line(m), 4 * BAR + SIXTEENTH);
}

#[test]
fn with_no_clip_shown_the_notes_go_on_the_play_target_track() {
    let mut m = ready();
    let m = &mut m;
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: Band::PianoRoll,
        }),
    );
    cmd(m, Command::Notes(NotesCommand::SetStepInput { on: true }));
    assert!(on(m));
    assert!(clips(m, 0).is_empty());
    cmd(
        m,
        Command::Transport(TransportCommand::Locate { tick: BAR + Q }),
    );
    let n = steps(m);
    key(m, 60, true);
    let made = clips(m, 0)[0].clone();
    assert_eq!(
        (made.start, made.end),
        (BAR, 5 * BAR),
        "a clip as the write tool makes"
    );
    assert_eq!(m.view().arrange.piano_roll_clip, Some(made.id), "and shown");
    key(m, 64, true);
    let now = clips(m, 0)[0].clone();
    assert_eq!(now.id, made.id, "the clip stays the one made");
    assert_eq!(notes_of(m, &now).len(), 2);
    assert_eq!(selected(m), 2);
    key(m, 60, false);
    key(m, 64, false);
    assert_eq!(steps(m), n + 1);
    assert_eq!(line(m), BAR + Q + SIXTEENTH);
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(clips(m, 0).is_empty(), "the clip goes with the chord");
}

#[test]
fn not_while_the_song_moves_and_off_when_play_starts() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    assert_eq!(m.view().transport.state, TransportState::Playing);
    assert!(!on(m), "play turns it off");
    let n = steps(m);
    chord(m, &[60]);
    assert_eq!(steps(m), n);
    cmd(m, Command::Notes(NotesCommand::SetStepInput { on: true }));
    assert!(!on(m), "not while playing");
    cmd(m, Command::Transport(TransportCommand::PlayStop));
    assert!(!on(m), "it stays off after the stop");
    cmd(m, Command::Notes(NotesCommand::SetStepInput { on: true }));
    assert!(on(m));
    // The band closed: off.
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::ToggleBand {
            band: Band::PianoRoll,
        }),
    );
    assert!(!on(m));
}

#[test]
fn a_recording_turns_it_off() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    cmd(m, Command::Transport(TransportCommand::Record));
    assert!(matches!(
        m.view().transport.state,
        TransportState::CountIn | TransportState::Recording
    ));
    assert!(!on(m));
    let n = steps(m);
    chord(m, &[60]);
    assert_eq!(steps(m), n);
}

#[test]
fn the_line_stays_when_it_was_moved_or_the_chord_undone_meanwhile() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    key(m, 60, true);
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    cmd(
        m,
        Command::Notes(NotesCommand::StepPlayLine { forward: true }),
    );
    key(m, 60, false);
    assert_eq!(line(m), 2 * SIXTEENTH, "where the arrows put it");
    cmd(m, Command::Transport(TransportCommand::Locate { tick: 0 }));
    key(m, 62, true);
    cmd(m, Command::Song(SongCommand::Undo));
    let n = steps(m);
    key(m, 62, false);
    assert_eq!(line(m), 0, "the chord is undone: no step on");
    assert_eq!(steps(m), n);
    // A key that comes after the undo is a step of its own.
    key(m, 64, true);
    key(m, 65, true);
    assert_eq!(steps(m), n + 1);
    key(m, 64, false);
    key(m, 65, false);
    assert_eq!(line(m), SIXTEENTH);
}

#[test]
fn keys_let_go_unsaid_end_the_chord_where_it_is() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    key(m, 60, true);
    m.handle(Input::MidiStopped);
    assert_eq!(line(m), 0);
    let n = steps(m);
    key(m, 62, true);
    assert_eq!(steps(m), n + 1, "a new chord, a new step");
    key(m, 62, false);
    assert_eq!(line(m), SIXTEENTH);
    key(m, 60, false);
    assert_eq!(line(m), SIXTEENTH, "the key let go before is not held here");
}

#[test]
fn the_scale_lock_holds_as_for_the_write_tool() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    cmd(
        m,
        Command::Notes(NotesCommand::SetMusicalScale {
            root: 0,
            mode: meloet_protocol::ScaleMode::Major,
            lock: true,
            highlight: true,
        }),
    );
    let n = steps(m);
    key(m, 61, true);
    assert!(matches!(
        status(m),
        Some(StatusMessage::OutOfScale { key: 61, .. })
    ));
    assert_eq!(steps(m), n);
    key(m, 60, true);
    assert_eq!(steps(m), n + 1);
    assert!(!matches!(status(m), Some(StatusMessage::OutOfScale { .. })));
    key(m, 60, false);
    key(m, 61, false);
    assert_eq!(line(m), SIXTEENTH);
    assert_eq!(notes_of(m, &clips(m, 0)[0]).len(), 1);
}

/// A studio kit track, selected and shown with a clip of bars 1–4; 「1 音ずつ」 on.
fn kit_with_clip() -> (Model, usize) {
    let mut m = ready().with_sounds(vec![B::GrandPiano, B::StudioKit]);
    m.handle(Input::Ai(AiAsk::AddTrack {
        instrument: AiInstrument::Builtin(B::StudioKit),
    }));
    let number = match m.take_ai_answer() {
        Some(AiAnswer::Done(done)) => done.track.expect("a track"),
        other => panic!("{other:?}"),
    };
    let id = m.view().song.tracks[number as usize - 1].id;
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: id, tick: 0 }),
    );
    cmd(
        &mut m,
        Command::Notes(NotesCommand::SetStepInput { on: true }),
    );
    (m, number as usize - 1)
}

#[test]
fn drum_rows_take_their_keys_scale_or_not() {
    let (mut m, at) = kit_with_clip();
    let m = &mut m;
    cmd(
        m,
        Command::Notes(NotesCommand::SetMusicalScale {
            root: 0,
            mode: meloet_protocol::ScaleMode::Major,
            lock: true,
            highlight: true,
        }),
    );
    chord(m, &[36, 42]);
    chord(m, &[38, 42]);
    let notes: Vec<(u64, u8)> = (notes_of(m, &clips(m, at)[0]).into_iter())
        .map(|(s, k, ..)| (s, k))
        .collect();
    assert_eq!(notes, [(0, 36), (0, 42), (SIXTEENTH, 38), (SIXTEENTH, 42)]);
    assert!(!matches!(status(m), Some(StatusMessage::OutOfScale { .. })));
}

#[test]
fn what_is_played_while_on_is_not_kept_to_keep_later() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    let played = |m: &mut Model, t_us: u64| {
        m.handle(Input::Played {
            items: vec![crate::play::Played::Key {
                kind: meloet_model::record::RecEventKind::NoteOn {
                    key: 60,
                    velocity: 90,
                },
                t_us,
                run: 1,
                at: None,
            }],
            held: crate::play::HeldNow::default(),
        });
    };
    played(m, 1_000);
    assert!(!m.view().transport.can_keep_played);
    cmd(m, Command::Notes(NotesCommand::SetStepInput { on: false }));
    played(m, 2_000);
    assert!(m.view().transport.can_keep_played, "kept again once off");
}

#[test]
fn a_key_while_the_ai_link_writes_is_not_written() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    m.handle(Input::Ai(AiAsk::Begin { batch: 7 }));
    assert!(matches!(m.take_ai_answer(), Some(AiAnswer::Done(_))));
    let n = steps(m);
    chord(m, &[60]);
    assert_eq!(steps(m), n);
    assert_eq!(line(m), 0);
    m.handle(Input::Ai(AiAsk::Commit { batch: 7 }));
    chord(m, &[60]);
    assert_eq!(steps(m), n + 1, "written once the batch is closed");
}

#[test]
fn a_chord_on_a_frozen_clip_writes_nothing_and_leaves_the_step_before() {
    let (mut m, _) = with_clip();
    let m = &mut m;
    cmd(
        m,
        Command::Tracks(meloet_protocol::TracksCommand::SetFrozen { track: 1, on: true }),
    );
    assert!(on(m));
    let n = steps(m);
    let name = m.history_rows(n, n).pop().unwrap().name;
    key(m, 60, true);
    key(m, 64, true);
    key(m, 60, false);
    key(m, 64, false);
    assert_eq!(steps(m), n);
    assert_eq!(m.history_rows(n, n).pop().unwrap().name, name);
    let clip = clips(m, 0)[0].clone();
    assert!(notes_of(m, &clip).is_empty());
    assert_eq!(
        line(m),
        0,
        "the play line does not step on for a chord not written"
    );
}
