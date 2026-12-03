use meloet_protocol::{
    ArrangeCommand, ChordAt, ChordName, ChordQuality as Q, ClipView, Command, KeyName, NoteAt,
    NotesCommand, ScaleMode, SongCommand, StepName, StepWhat, TakeNotes, TimelineCommand,
    TimelineRef, TrackRef, TransportCommand, TransportState, WorkspaceCommand,
};

use super::super::tests::{cmd, ready, status};
use super::*;
use crate::state::Model;

const BEAT: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * BEAT;

fn name(root: u8, quality: Q) -> ChordName {
    ChordName { root, quality }
}

fn lane(m: &Model) -> Vec<(u64, u64, ChordName)> {
    (m.view().timeline.chords.chords.iter())
        .map(|c| (c.tick, c.end, c.chord))
        .collect()
}

fn id_at(m: &Model, tick: u64) -> u32 {
    (m.view().timeline.chords.chords.iter())
        .find(|c| c.tick == tick)
        .unwrap()
        .id
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn add(m: &mut Model, tick: u64, chord: ChordName) {
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddChord { tick, chord }),
    );
}

fn clips(m: &Model) -> Vec<ClipView> {
    m.view().song.tracks[0].clips.clone()
}

fn keys_of(m: &Model, clip: &ClipView) -> Vec<(u64, u8)> {
    let notes = TakeNotes::decode(&m.take_notes(clip.take_id).unwrap()).unwrap();
    let zero = (clip.start as i64 + clip.take_offset) as u64;
    (notes.notes.iter())
        .map(|n| (zero + u64::from(n.start), n.key))
        .collect()
}

fn triad(start: u64, keys: [u8; 3]) -> Vec<NoteAt> {
    keys.map(|key| NoteAt {
        start,
        length: BAR,
        key,
        velocity: 100,
    })
    .to_vec()
}

/// The piano's clip of bars 1–4, with a C triad in each of its first two bars.
fn with_notes() -> Model {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    let take = m.view().piano_roll.take;
    let mut notes = triad(0, [60, 64, 67]);
    notes.extend(triad(BAR, [60, 64, 67]));
    cmd(
        &mut m,
        Command::Notes(NotesCommand::AddNotesAt { take, notes }),
    );
    m
}

#[test]
fn a_chord_goes_to_the_head_of_its_beat_and_is_selected() {
    let m = &mut ready();
    add(m, 2 * BAR + BEAT + 7, name(9, Q::Minor));
    let id = id_at(m, 2 * BAR + BEAT);
    assert_eq!(m.view().timeline.selected, Some(TimelineRef::Chord { id }));
    assert_eq!(steps(m), 1);
    // The song has no clips: it lasts to the end of its bar.
    assert_eq!(lane(m), [(2 * BAR + BEAT, 3 * BAR, name(9, Q::Minor))]);
    assert!(m.view().workspace.layout.chords_lane, "the lane is shown");
    // A root past 11, or a tick with a chord: nothing.
    add(m, 0, name(12, Q::Major));
    add(m, 2 * BAR + BEAT + 100, name(0, Q::Major));
    assert_eq!(steps(m), 1);
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(lane(m).is_empty());
    assert_eq!(m.view().timeline.selected, None);
    assert!(!m.view().workspace.layout.chords_lane);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(m.view().timeline.selected, Some(TimelineRef::Chord { id }));
}

#[test]
fn change_move_and_delete_are_steps_with_their_names() {
    let m = &mut ready();
    add(m, 0, name(0, Q::Major));
    add(m, BAR, name(7, Q::Major));
    let (a, b) = (id_at(m, 0), id_at(m, BAR));
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetChord {
            id: a,
            chord: name(9, Q::MinorSeventh),
        }),
    );
    cmd(
        m,
        Command::Timeline(TimelineCommand::MoveChord {
            id: b,
            tick: 2 * BAR,
        }),
    );
    cmd(
        m,
        Command::Timeline(TimelineCommand::DeleteTimeline {
            target: TimelineRef::Chord { id: a },
        }),
    );
    assert_eq!(lane(m), [(2 * BAR, 3 * BAR, name(7, Q::Major))]);
    let rows = m.history_rows(0, 10);
    let names: Vec<StepName> = rows.iter().map(|r| r.name.clone()).collect();
    assert_eq!(
        names,
        [
            StepName::WriteChord,
            StepName::WriteChord,
            StepName::ChangeChord,
            StepName::MoveChord,
            StepName::DeleteChord
        ]
    );
    assert_eq!(
        rows[2].what,
        StepWhat::ChordChange {
            from: name(0, Q::Major),
            to: name(9, Q::MinorSeventh)
        }
    );
    assert_eq!(
        rows[4].what,
        StepWhat::Chord {
            chord: name(9, Q::MinorSeventh)
        }
    );
}

#[test]
fn key_changes_go_to_the_head_of_their_bar() {
    let m = &mut ready();
    let g = KeyName {
        root: 7,
        mode: ScaleMode::Major,
    };
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddKeyChange {
            tick: BAR + BEAT,
            key: g,
        }),
    );
    let keys = m.view().timeline.chords.keys.clone();
    assert_eq!(keys.len(), 1);
    assert_eq!((keys[0].tick, keys[0].key), (BAR, g));
    let id = keys[0].id;
    assert_eq!(
        m.view().timeline.selected,
        Some(TimelineRef::KeyChange { id })
    );
    let am = KeyName {
        root: 9,
        mode: ScaleMode::Minor,
    };
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetKeyChange { id, key: am }),
    );
    cmd(
        m,
        Command::Timeline(TimelineCommand::MoveKeyChange { id, tick: 4 * BAR }),
    );
    assert_eq!(m.view().timeline.chords.keys[0].tick, 4 * BAR);
    cmd(
        m,
        Command::Timeline(TimelineCommand::DeleteTimeline {
            target: TimelineRef::KeyChange { id },
        }),
    );
    assert!(m.view().timeline.chords.keys.is_empty());
    let rows = m.history_rows(0, 10);
    assert_eq!(rows[0].what, StepWhat::Key { key: g });
    assert_eq!(rows[1].what, StepWhat::KeyChange { from: g, to: am });
    assert_eq!(
        rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>(),
        [
            StepName::WriteKeyChange,
            StepName::ChangeKeyChange,
            StepName::MoveKeyChange,
            StepName::DeleteKeyChange
        ]
    );
}

#[test]
fn a_following_track_moves_with_a_changed_chord() {
    let m = &mut with_notes();
    add(m, 0, name(0, Q::Major));
    add(m, BAR, name(0, Q::Major));
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetFollowChords { track: 1, on: true }),
    );
    assert_eq!(m.view().timeline.chords.followers, [1]);
    let n = steps(m);
    let take = clips(m)[0].take_id;
    let second = id_at(m, BAR);
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetChord {
            id: second,
            chord: name(5, Q::Major),
        }),
    );
    assert_eq!(steps(m), n + 1, "the chord and the notes: one step");
    let clip = clips(m)[0].clone();
    assert_ne!(clip.take_id, take, "a new take");
    assert_eq!(
        keys_of(m, &clip),
        [(0, 60), (0, 64), (0, 67), (BAR, 65), (BAR, 69), (BAR, 72)]
    );
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(clips(m)[0].take_id, take);
    // Off: the notes stay.
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetFollowChords {
            track: 1,
            on: false,
        }),
    );
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetChord {
            id: second,
            chord: name(5, Q::Major),
        }),
    );
    assert_eq!(clips(m)[0].take_id, take);
    let rows = m.history_rows(0, 20);
    assert!(rows.iter().any(|r| r.name == StepName::FollowChords));
    assert!(rows.iter().any(|r| r.name == StepName::UnfollowChords
        && matches!(
            r.what,
            StepWhat::Track {
                track: TrackRef { .. }
            }
        )));
}

#[test]
fn reading_the_notes_puts_their_chords_in_the_lane() {
    let m = &mut with_notes();
    let n = steps(m);
    cmd(
        m,
        Command::Timeline(TimelineCommand::ReadChords { track: 1 }),
    );
    assert_eq!(steps(m), n + 1);
    assert_eq!(lane(m), [(0, 4 * BAR, name(0, Q::Major))]);
    assert_eq!(
        m.history_rows(0, 20).last().unwrap().name,
        StepName::ReadChords
    );
    // Reading again changes nothing, and the status line says so.
    cmd(
        m,
        Command::Timeline(TimelineCommand::ReadChords { track: 1 }),
    );
    assert_eq!(steps(m), n + 1);
    assert_eq!(status(m), Some(StatusMessage::NoChordsRead));
}

#[test]
fn a_progression_is_its_notes_and_its_chords_in_one_step() {
    let mut m = ready();
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track: 1, tick: 0 }),
    );
    let take = m.view().piano_roll.take;
    let m = &mut m;
    add(m, 3 * BAR, name(2, Q::Minor));
    let n = steps(m);
    let mut notes = triad(0, [53, 57, 60]);
    notes.extend(triad(BAR, [55, 59, 62]));
    cmd(
        m,
        Command::Timeline(TimelineCommand::PlaceProgression {
            take,
            notes,
            chords: vec![
                ChordAt {
                    tick: 0,
                    chord: name(5, Q::Major),
                },
                ChordAt {
                    tick: BAR,
                    chord: name(7, Q::Major),
                },
            ],
        }),
    );
    assert_eq!(steps(m), n + 1);
    assert_eq!(
        lane(m),
        [
            (0, BAR, name(5, Q::Major)),
            (BAR, 3 * BAR, name(7, Q::Major)),
            (3 * BAR, 4 * BAR, name(2, Q::Minor))
        ]
    );
    assert_eq!(keys_of(m, &clips(m)[0]).len(), 6);
    let row = m.history_rows(0, 20).last().unwrap().clone();
    assert_eq!(row.name, StepName::PlaceProgression);
    assert_eq!(row.what, StepWhat::Chords { count: 2 });
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(lane(m).len(), 1);
    assert!(keys_of(m, &clips(m)[0]).is_empty());
}

#[test]
fn nothing_changes_while_counting_in() {
    let m = &mut with_notes();
    add(m, 0, name(0, Q::Major));
    let id = id_at(m, 0);
    cmd(m, Command::Transport(TransportCommand::Record));
    assert_eq!(m.view().transport.state, TransportState::CountIn);
    let n = steps(m);
    for command in [
        Command::Timeline(TimelineCommand::AddChord {
            tick: BAR,
            chord: name(7, Q::Major),
        }),
        Command::Timeline(TimelineCommand::SetChord {
            id,
            chord: name(7, Q::Major),
        }),
        Command::Timeline(TimelineCommand::MoveChord { id, tick: BAR }),
        Command::Timeline(TimelineCommand::DeleteTimeline {
            target: TimelineRef::Chord { id },
        }),
        Command::Timeline(TimelineCommand::ReadChords { track: 1 }),
        Command::Timeline(TimelineCommand::SetFollowChords { track: 1, on: true }),
        Command::Timeline(TimelineCommand::AddKeyChange {
            tick: 0,
            key: KeyName {
                root: 7,
                mode: ScaleMode::Major,
            },
        }),
    ] {
        cmd(m, command);
    }
    assert_eq!(steps(m), n);
    assert_eq!(lane(m).len(), 1);
}

#[test]
fn the_lane_setting_shows_the_lane_and_is_kept() {
    let m = &mut ready();
    let height = m.view().workspace.layout.arrange_height;
    assert!(!m.view().workspace.layout.chords_lane);
    let effects = cmd(
        m,
        Command::Workspace(WorkspaceCommand::SetChordsLane { on: true }),
    );
    assert!(m.view().workspace.chords_lane);
    assert!(m.view().workspace.layout.chords_lane);
    assert_eq!(m.view().workspace.layout.arrange_height, height);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SaveSettings(s) if s.chords_lane))
    );
}

#[test]
fn a_chord_a_frozen_follower_refuses_leaves_the_selection_and_the_step_before() {
    let m = &mut with_notes();
    add(m, 0, name(0, Q::Major));
    add(m, BAR, name(0, Q::Major));
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetFollowChords { track: 1, on: true }),
    );
    cmd(
        m,
        Command::Tracks(meloet_protocol::TracksCommand::SetFrozen { track: 1, on: true }),
    );
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddMarker {
            name: "A".into(),
            tick: Some(2 * BAR),
        }),
    );
    let selected = m.view().timeline.selected;
    assert!(matches!(selected, Some(TimelineRef::Marker { .. })));
    let (n, take) = (steps(m), clips(m)[0].take_id);
    let second = id_at(m, BAR);
    let set = TimelineCommand::SetChord {
        id: second,
        chord: name(5, Q::Major),
    };
    cmd(m, Command::Timeline(set));
    assert_eq!((steps(m), clips(m)[0].take_id), (n, take), "refused");
    assert!(matches!(status(m), Some(StatusMessage::FrozenTrack { .. })));
    assert_eq!(m.view().timeline.selected, selected);
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(m.view().timeline.selected, selected);
}
