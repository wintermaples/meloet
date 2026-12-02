//! Through the rules, with made histories: which steps can be part of a macro,
//! what a macro does to another selection, that a run is one step, and what happens when a
//! step changes nothing.

use meloet_model::effects::EffectKind as ModelEffect;
use meloet_model::{Doc, Gain, Note, StripId, TrackId, mixer};
use meloet_protocol::{
    ArrangeCommand, Command, EffectKind, EffectRef, EffectsCommand, HistoryRow, InsertRef, MacroNo,
    MacroOn, MixerCommand, NotesCommand, QuantizeAlign, SelectMode, SendBus, ShelfCommand,
    ShelfMode, SongCommand, StatusMessage, StepName, StripRef, TimelineCommand, TracksCommand,
    TransportCommand, WorkspaceCommand,
};

use crate::macros::Macros;
use crate::play::tests::{cmd, open_song, ready, record_once, song_of, started, status};
use crate::state::{Effect, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const T1: StripRef = StripRef::Track { id: 1 };

/// A recording of three notes (keys 60, 64, 67; one step), shown in the piano roll.
fn recorded() -> Model {
    let mut m = ready();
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

fn doc(m: &Model) -> &Doc {
    &m.play.song().doc
}

fn notes(m: &Model) -> Vec<Note> {
    let take = &doc(m).tracks[0].clips[0].active_take().take;
    take.notes.to_vec()
}

fn take(m: &Model) -> u32 {
    m.view().piano_roll.take.expect("a take shown")
}

fn select(m: &mut Model, picked: &[u32]) {
    let command = Command::Notes(NotesCommand::SelectNotes {
        take: take(m),
        notes: picked.to_vec(),
        mode: SelectMode::Replace,
    });
    cmd(m, command);
}

fn selected(m: &Model) -> Vec<u32> {
    let ranges = m.view().piano_roll.selected_notes;
    ranges.iter().flat_map(|r| r.start..r.end).collect()
}

fn undo_count(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn rows(m: &Model) -> Vec<HistoryRow> {
    m.history_rows(1, m.view().history.total)
}

fn last_row(m: &Model) -> HistoryRow {
    let n = m.view().history.current;
    m.history_rows(n, n).pop().expect("a row")
}

fn saved(effects: &[Effect]) -> Option<Macros> {
    effects.iter().find_map(|e| match e {
        Effect::SaveMacros(kept) => Some((**kept).clone()),
        _ => None,
    })
}

fn keep(m: &mut Model, steps: &[u64], name: &str) -> Vec<Effect> {
    let (steps, name) = (steps.to_vec(), name.to_owned());
    cmd(m, Command::Song(SongCommand::KeepMacro { steps, name }))
}

fn run(m: &mut Model, name: &str) -> Vec<Effect> {
    let name = name.to_owned();
    cmd(m, Command::Song(SongCommand::RunMacro { name }))
}

/// Copies the selected notes an octave up, then makes the copies 20 softer: two steps.
/// Returns their numbers.
fn octave_up_and_softer(m: &mut Model) -> [u64; 2] {
    let command = Command::Notes(NotesCommand::MoveNotes {
        take: take(m),
        notes: selected(m),
        ticks: 0,
        keys: 12,
        copy: true,
    });
    cmd(m, command);
    let copied = last_row(m).step;
    let command = Command::Notes(NotesCommand::ChangeVelocity {
        take: take(m),
        notes: selected(m),
        delta: -20,
    });
    cmd(m, command);
    [copied, last_row(m).step]
}

/// The recording, the first note copied an octave up and the copy made softer, and those
/// two steps kept as the macro 「重ねる」; then both undone.
fn with_macro() -> Model {
    let mut m = recorded();
    select(&mut m, &[0]);
    let steps = octave_up_and_softer(&mut m);
    keep(&mut m, &steps, "重ねる");
    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(notes(&m).len(), 3);
    m
}

#[test]
fn a_row_says_whether_its_step_can_be_part_of_a_macro() {
    let m = &mut recorded();
    select(m, &[0]);
    octave_up_and_softer(m);
    let command = Command::Notes(NotesCommand::AddNote {
        take: Some(take(m)),
        start: 10,
        length: 10,
        key: 72,
        velocity: 100,
    });
    cmd(m, command);
    let rows = rows(m);
    assert_eq!(rows.len(), 4);
    // Recorded: no intent made it.
    assert_eq!(rows[0].name, StepName::Record);
    assert_eq!(rows[0].no_macro, Some(MacroNo::NoRecord));
    assert_eq!(rows[1].no_macro, None);
    assert_eq!(rows[2].no_macro, None);
    // Written at a tick of this song.
    assert_eq!(rows[3].no_macro, Some(MacroNo::OnlyHere));
    // Undone steps keep what they are; a new step drops them and what was noted of them.
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(self::rows(m)[2].no_macro, None);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(self::rows(m)[2].no_macro, None);
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    select(m, &[1]);
    let command = Command::Notes(NotesCommand::DeleteNotes {
        take: take(m),
        notes: vec![1],
    });
    cmd(m, command);
    let rows = self::rows(m);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].name, StepName::DeleteNotes);
    assert_eq!(rows[1].no_macro, None);
}

#[test]
fn keeping_is_no_step_and_is_written() {
    let m = &mut recorded();
    select(m, &[0]);
    let steps = octave_up_and_softer(m);
    let before = undo_count(m);
    // In whatever order they are named, the steps are kept in the history's.
    let effects = keep(m, &[steps[1], steps[0], steps[1]], "  重ねる  ");
    let kept = saved(&effects).expect("written");
    assert_eq!(kept.list().len(), 1);
    assert_eq!(kept.list()[0].name, "重ねる");
    assert_eq!(kept.list()[0].acts.len(), 2);
    assert!(kept.list()[0].acts[0].makes());
    assert!(!kept.list()[0].acts[1].makes());
    let name = "重ねる".to_owned();
    assert_eq!(status(m), Some(StatusMessage::MacroKept { name, steps: 2 }));
    assert_eq!(undo_count(m), before);
    let view = m.view().library.macros.list;
    assert_eq!(view.len(), 1);
    assert_eq!((view[0].name.as_str(), view[0].steps), ("重ねる", 2));
    assert_eq!(view[0].needs, vec![MacroOn::Notes]);
}

#[test]
fn nothing_is_kept_of_steps_that_cannot_be_or_are_gone() {
    let m = &mut recorded();
    select(m, &[0]);
    let steps = octave_up_and_softer(m);
    let record = rows(m)[0].step;
    let not_kept = |reason| Some(StatusMessage::MacroNotKept { reason });
    assert!(saved(&keep(m, &[record, steps[0]], "a")).is_none());
    assert_eq!(status(m), not_kept(Some(MacroNo::NoRecord)));
    assert!(saved(&keep(m, &[steps[0], 9999], "a")).is_none());
    assert_eq!(status(m), not_kept(None));
    assert!(saved(&keep(m, &[], "a")).is_none());
    assert_eq!(status(m), not_kept(None));
    // No name: nothing at all.
    assert!(saved(&keep(m, &steps, "  ")).is_none());
    assert!(saved(&keep(m, &steps, "a")).is_some());
    // A name a macro has is not taken twice.
    assert!(saved(&keep(m, &steps[..1], "a")).is_none());
    let name = "a".to_owned();
    assert_eq!(status(m), Some(StatusMessage::MacroNameTaken { name }));
    assert_eq!(m.view().library.macros.list[0].steps, 2);
    // A step undone and dropped by a new one is gone.
    cmd(m, Command::Song(SongCommand::Undo));
    select(m, &[1]);
    let command = Command::Notes(NotesCommand::DeleteNotes {
        take: take(m),
        notes: vec![1],
    });
    cmd(m, command);
    assert!(saved(&keep(m, &steps[1..], "b")).is_none());
    assert_eq!(status(m), not_kept(None));
}

#[test]
fn a_macro_is_done_to_what_is_selected_and_is_one_step() {
    let m = &mut with_macro();
    let before = doc(m).clone();
    let was = notes(m);
    select(m, &[1, 2]);
    let done = undo_count(m);
    run(m, "重ねる");
    let name = "重ねる".to_owned();
    let ran = StatusMessage::MacroRan {
        name: name.clone(),
        steps: 2,
        done: 2,
    };
    assert_eq!(status(m), Some(ran));
    assert_eq!(undo_count(m), done + 1);
    assert_eq!(m.view().history.redo, 0);
    let now = notes(m);
    assert_eq!(now.len(), 5);
    for old in &was {
        assert!(
            now.iter()
                .any(|n| (n.start, n.key, n.velocity) == (old.start, old.key, old.velocity))
        );
    }
    for old in &was[1..] {
        let copy = now.iter().find(|n| n.key == old.key + 12).expect("a copy");
        assert_eq!((copy.start, copy.length), (old.start, old.length));
        assert_eq!(copy.velocity, old.velocity - 20);
    }
    assert!(!now.iter().any(|n| n.key == was[0].key + 12));
    // The copies are selected, as after the steps by hand.
    assert_eq!(selected(m).len(), 2);
    let row = last_row(m);
    assert_eq!(row.name, StepName::RunMacro { name, count: 2 });
    assert_eq!(row.place, None);
    // The run of a macro is not the step of one intent.
    assert_eq!(row.no_macro, Some(MacroNo::NoRecord));
    // One undo takes it all back and selects what was selected; one redo does it again.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(doc(m).tracks, before.tracks);
    assert_eq!(selected(m), vec![1, 2]);
    assert_eq!(undo_count(m), done);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(notes(m).len(), 5);
    assert_eq!(undo_count(m), done + 1);
    assert!(matches!(last_row(m).name, StepName::RunMacro { .. }));
}

#[test]
fn a_macro_needs_what_it_is_done_to() {
    let m = &mut with_macro();
    let before = doc(m).clone();
    let done = undo_count(m);
    cmd(m, Command::Notes(NotesCommand::ClearNoteSelection));
    run(m, "重ねる");
    let needs = StatusMessage::MacroNeeds {
        name: "重ねる".into(),
        on: MacroOn::Notes,
    };
    assert_eq!(status(m), Some(needs));
    assert_eq!(doc(m).tracks, before.tracks);
    assert_eq!((undo_count(m), m.view().history.redo), (done, 2));
    // A name no macro has: nothing.
    run(m, "ない");
    assert_eq!(undo_count(m), done);
    // Not while recording.
    select(m, &[0]);
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    run(m, "重ねる");
    assert_eq!(doc(m).tracks, before.tracks);
}

#[test]
fn a_step_that_changes_nothing_is_passed_over_and_said() {
    let m = &mut recorded();
    select(m, &[0, 1]);
    let command = Command::Notes(NotesCommand::MatchVelocity {
        take: take(m),
        notes: vec![0, 1],
        value: 90,
    });
    cmd(m, command);
    let first = last_row(m).step;
    let command = Command::Notes(NotesCommand::MoveNotes {
        take: take(m),
        notes: vec![0, 1],
        ticks: 0,
        keys: 2,
        copy: false,
    });
    cmd(m, command);
    keep(m, &[first, last_row(m).step], "そろえて上げる");
    // The two notes have the velocity 90 already: only the second step changes them.
    let done = undo_count(m);
    let was = notes(m);
    run(m, "そろえて上げる");
    let name = "そろえて上げる".to_owned();
    let ran = StatusMessage::MacroRan {
        name: name.clone(),
        steps: 2,
        done: 1,
    };
    assert_eq!(status(m), Some(ran));
    assert_eq!(undo_count(m), done + 1);
    assert_eq!(notes(m)[0].key, was[0].key + 2);
    assert_eq!(last_row(m).name, StepName::RunMacro { name, count: 1 });
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(notes(m), was);
}

#[test]
fn when_no_step_changes_anything_no_step_is_made() {
    let m = &mut recorded();
    select(m, &[0]);
    let command = Command::Notes(NotesCommand::MatchVelocity {
        take: take(m),
        notes: vec![0],
        value: 90,
    });
    cmd(m, command);
    keep(m, &[last_row(m).step], "90");
    let done = undo_count(m);
    run(m, "90");
    let nothing = StatusMessage::MacroDidNothing {
        name: "90".into(),
        steps: 1,
    };
    assert_eq!(status(m), Some(nothing));
    assert_eq!(undo_count(m), done);
}

#[test]
fn quantize_is_done_with_the_settings_it_was_made_with() {
    let m = &mut recorded();
    let set = |division, strength| {
        Command::Notes(NotesCommand::SetQuantize {
            division,
            triplet: false,
            strength,
            swing: 0,
            align: QuantizeAlign::Start,
        })
    };
    // Notes 1 and 2 start on beats; move them off the grid first.
    select(m, &[1, 2]);
    let command = Command::Notes(NotesCommand::MoveNotes {
        take: take(m),
        notes: vec![1, 2],
        ticks: 50,
        keys: 0,
        copy: false,
    });
    cmd(m, command);
    cmd(m, set(4, 100));
    select(m, &[1]);
    let command = Command::Notes(NotesCommand::Quantize {
        take: take(m),
        notes: vec![1],
    });
    cmd(m, command);
    assert_eq!(last_row(m).name, StepName::Quantize);
    assert_eq!(notes(m)[1].start, Q);
    keep(m, &[last_row(m).step], "4 分に寄せる");
    // The panel says something else when the macro runs, and says it afterwards too.
    cmd(m, set(16, 10));
    let panel = m.view().piano_roll.quantize;
    select(m, &[2]);
    run(m, "4 分に寄せる");
    assert_eq!(notes(m)[2].start, 2 * Q);
    assert_eq!(m.view().piano_roll.quantize, panel);
    assert!(matches!(last_row(m).name, StepName::RunMacro { .. }));
}

/// Two tracks. On track 1: the fader to −6 dB, the send A to −12 dB, a compressor from the
/// shelf (into slot 0) and its first parameter changed. Returns the numbers of the four
/// steps.
fn mix_steps(m: &mut Model) -> Vec<u64> {
    let mut steps = Vec::new();
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip: T1,
            db: Some(-9.0),
            commit: false,
        }),
    );
    cmd(
        m,
        Command::Mixer(MixerCommand::SetGain {
            strip: T1,
            db: Some(-6.0),
            commit: true,
        }),
    );
    steps.push(last_row(m).step);
    cmd(
        m,
        Command::Mixer(MixerCommand::SetSend {
            track: 1,
            bus: SendBus::A,
            db: Some(-12.0),
            commit: true,
        }),
    );
    steps.push(last_row(m).step);
    let mode = ShelfMode::InsertEffect { strip: T1, slot: 0 };
    cmd(m, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let effect = Some(EffectRef::Builtin {
        effect: EffectKind::Compressor,
    });
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfChooseEffect { effect }),
    );
    cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
    assert_eq!(last_row(m).name, StepName::AddEffect);
    steps.push(last_row(m).step);
    cmd(
        m,
        Command::Effects(EffectsCommand::SetParam {
            insert: InsertRef { strip: T1, slot: 0 },
            effect: EffectKind::Compressor,
            param: 0,
            value: -30.0,
            commit: true,
        }),
    );
    steps.push(last_row(m).step);
    assert_eq!(steps.len(), 4);
    steps
}

#[test]
fn a_mix_macro_goes_to_the_selected_track_and_its_free_slot() {
    let m = &mut ready();
    let mut song = song_of(3);
    // Track 2 has an effect in its first slot already.
    let t2 = StripId::Track(TrackId(2));
    song.doc = (mixer::add_effect(&song.doc, t2, 0, ModelEffect::Reverb).unwrap()).doc;
    open_song(m, song);
    let steps = mix_steps(m);
    assert!(rows(m).iter().all(|row| row.no_macro.is_none()));
    keep(m, &steps, "歌の下ごしらえ");
    assert_eq!(m.view().library.macros.list[0].needs, vec![MacroOn::Track]);
    let t1 = doc(m).tracks[0].clone();
    let done = undo_count(m);
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 2,
            from_arm: false,
        }),
    );
    run(m, "歌の下ごしらえ");
    let ran = StatusMessage::MacroRan {
        name: "歌の下ごしらえ".into(),
        steps: 4,
        done: 4,
    };
    assert_eq!(status(m), Some(ran));
    assert_eq!(undo_count(m), done + 1);
    let d = doc(m);
    assert_eq!(d.tracks[0], t1);
    let channel = d.channel(t2).unwrap();
    assert_eq!(channel.gain, Gain::from_db(-6.0));
    assert_eq!(d.tracks[1].sends[0], Gain::from_db(-12.0));
    // The reverb stays where it was; the compressor went into the next slot, and the
    // parameter was changed there.
    assert_eq!(d.insert(t2, 0).unwrap().kind(), Some(ModelEffect::Reverb));
    let put = d.insert(t2, 1).expect("the compressor");
    assert_eq!(put.kind(), Some(ModelEffect::Compressor));
    assert_eq!(put.value(0), Some(-30.0));
    assert!(d.insert(t2, 2).is_none());
    // Track 3, with every slot free: slot 0 again.
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 3,
            from_arm: false,
        }),
    );
    run(m, "歌の下ごしらえ");
    let t3 = StripId::Track(TrackId(3));
    assert_eq!(doc(m).insert(t3, 0).unwrap().value(0), Some(-30.0));
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(doc(m).insert(t3, 0).is_none());
    assert_eq!(doc(m).channel(t3).unwrap().gain, Gain::default());
}

#[test]
fn when_the_strip_has_no_free_slot_the_macro_is_taken_back() {
    let m = &mut ready();
    let mut song = song_of(2);
    let t2 = StripId::Track(TrackId(2));
    for slot in 0..meloet_protocol::INSERT_SLOTS {
        song.doc = (mixer::add_effect(&song.doc, t2, slot, ModelEffect::Reverb).unwrap()).doc;
    }
    open_song(m, song);
    let steps = mix_steps(m);
    keep(m, &steps, "歌の下ごしらえ");
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track: 2,
            from_arm: false,
        }),
    );
    let before = doc(m).clone();
    let done = undo_count(m);
    // The fader and the send are done, then the effect has nowhere to go.
    run(m, "歌の下ごしらえ");
    let stopped = StatusMessage::MacroStopped {
        name: "歌の下ごしらえ".into(),
        at: 3,
        steps: 4,
    };
    assert_eq!(status(m), Some(stopped));
    assert_eq!(doc(m).tracks, before.tracks);
    assert_eq!(doc(m).channel(t2).unwrap().gain, Gain::default());
    // No step is left, and the steps that could be redone before can be still.
    assert_eq!((undo_count(m), m.view().history.redo), (done, 2));
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(last_row(m).name, StepName::AddEffect);
    assert_eq!(last_row(m).no_macro, None);
}

#[test]
fn a_clip_macro_goes_on_with_the_copy_it_made() {
    let m = &mut recorded();
    let clip = m.view().arrange.selected_clips[0];
    let command = Command::Arrange(ArrangeCommand::MoveClips {
        clips: vec![clip],
        ticks: 8 * Q as i64,
        tracks: 0,
        copy: true,
    });
    cmd(m, command);
    let copied = last_row(m).step;
    let copy = m.view().arrange.selected_clips[0];
    assert_ne!(copy, clip);
    let name = "くり返し".to_owned();
    cmd(
        m,
        Command::Arrange(ArrangeCommand::RenameClip { clip: copy, name }),
    );
    keep(m, &[copied, last_row(m).step], "後ろに写す");
    assert_eq!(m.view().library.macros.list[0].needs, vec![MacroOn::Clips]);
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    let before = doc(m).clone();
    cmd(
        m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: Some(clip) }),
    );
    run(m, "後ろに写す");
    let clips = &doc(m).tracks[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!(clips[0], before.tracks[0].clips[0]);
    assert_eq!(clips[1].name, "くり返し");
    assert_eq!(clips[1].start, clips[0].start + 8 * Q);
    assert_eq!(undo_count(m), 2);
    // No clip selected: nothing.
    cmd(
        m,
        Command::Arrange(ArrangeCommand::SelectClip { clip: None }),
    );
    run(m, "後ろに写す");
    let needs = StatusMessage::MacroNeeds {
        name: "後ろに写す".into(),
        on: MacroOn::Clips,
    };
    assert_eq!(status(m), Some(needs));
    assert_eq!(undo_count(m), 2);
}

#[test]
fn deleting_a_macro_is_written_and_takes_its_key_along() {
    let m = &mut with_macro();
    let id = "macro:重ねる".to_owned();
    let key = Some("Mod+Alt+K".to_owned());
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::SetShortcut { id, key }),
    );
    assert_eq!(m.view().workspace.shortcuts.len(), 1);
    let name = "重ねる".to_owned();
    let effects = cmd(
        m,
        Command::Song(SongCommand::DeleteMacro { name: name.clone() }),
    );
    assert_eq!(saved(&effects).expect("written").list().len(), 0);
    assert!(effects.iter().any(|e| matches!(e, Effect::SaveSettings(_))));
    assert!(m.view().library.macros.list.is_empty());
    assert!(m.view().workspace.shortcuts.is_empty());
    // Gone: nothing more is written.
    assert!(saved(&cmd(m, Command::Song(SongCommand::DeleteMacro { name }))).is_none());
}

#[test]
fn an_intent_handled_through_a_drag_is_noted_once_it_is_decided() {
    let m = &mut ready();
    open_song(m, song_of(1));
    let heard = Command::Mixer(MixerCommand::SetPan {
        strip: T1,
        pan: 20,
        commit: false,
    });
    cmd(m, heard);
    assert_eq!(undo_count(m), 0);
    let decided = Command::Mixer(MixerCommand::SetPan {
        strip: T1,
        pan: 30,
        commit: true,
    });
    cmd(m, decided);
    assert_eq!(undo_count(m), 1);
    assert_eq!(last_row(m).no_macro, None);
    // A marker is a place of this song.
    let name = "サビ".to_owned();
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddMarker { name, tick: None }),
    );
    assert_eq!(last_row(m).no_macro, Some(MacroNo::OnlyHere));
}
