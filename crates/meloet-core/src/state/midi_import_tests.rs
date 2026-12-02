//! 「MIDI を読みこむ…」, a MIDI file dropped, and the question about the file's
//! tempo and meter.

use meloet_protocol::{DropMode, Event, StepName, StepWhat};
use meloet_smf::smf::{Smf, SmfNote, SmfTrack};

use super::*;
use meloet_protocol::AudioCommand;
use meloet_protocol::SongCommand;
use meloet_protocol::TransportCommand;
use meloet_protocol::WorkspaceCommand;

const BAR: u64 = 7_680;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

/// Two parts, 480 a quarter note; `bpm` at the start, 4/4.
fn file(bpm: Option<u32>) -> Box<Smf> {
    let note = |start, channel, key| SmfNote {
        start,
        end: start + 480,
        channel,
        key,
        velocity: 90,
    };
    Box::new(Smf {
        format: 1,
        division: 480,
        tracks: vec![
            SmfTrack {
                tempos: bpm.map(|b| (0, 60_000_000 / b)).into_iter().collect(),
                ..SmfTrack::default()
            },
            SmfTrack {
                name: Some("Lead".into()),
                notes: vec![note(0, 0, 72), note(480, 0, 74)],
                programs: vec![(0, 0, 81)],
                ..SmfTrack::default()
            },
            SmfTrack {
                notes: vec![note(0, 9, 36)],
                ..SmfTrack::default()
            },
        ],
    })
}

fn read(m: &mut Model, origin: u64, file: Option<Box<Smf>>) -> Vec<Effect> {
    m.handle(Input::MidiRead {
        name: "song.mid".into(),
        origin,
        file,
    })
}

#[test]
fn the_menu_opens_the_window_and_the_file_chosen_is_read_for_bar_1() {
    let mut m = Model::new(Settings::default());
    assert_eq!(
        cmd(&mut m, Command::Song(SongCommand::ImportMidi)),
        [Effect::PickMidi]
    );
    assert!(m.handle(Input::MidiPicked(None)).is_empty());
    let path = PathBuf::from("/home/me/song.mid");
    assert_eq!(
        m.handle(Input::MidiPicked(Some(path.clone()))),
        [Effect::ReadMidi { path, origin: 0 }]
    );
}

#[test]
fn a_file_like_the_song_goes_in_at_once_as_one_step() {
    let mut m = Model::new(Settings::default());
    // The new song is 96 bpm in 4/4.
    read(&mut m, 0, Some(file(Some(96))));
    let view = m.view();
    assert_eq!(view.workspace.midi_ask, None);
    assert_eq!(view.song.tracks.len(), 3);
    assert_eq!(
        view.status.message,
        Some(StatusMessage::MidiImported {
            file: "song.mid".into(),
            tracks: 2,
            notes: 3
        })
    );
    let rows = m.history_rows(0, u32::MAX);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, StepName::ImportMidi);
    assert_eq!(rows[0].what, StepWhat::Notes { count: 3 });
    // One undo takes both tracks away.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.view().song.tracks.len(), 1);
}

#[test]
fn another_tempo_is_asked_about_first() {
    let mut m = Model::new(Settings::default());
    read(&mut m, 0, Some(file(None)));
    let ask = m.view().workspace.midi_ask.expect("asked");
    assert_eq!((ask.bpm, ask.num, ask.den, ask.changes), (120.0, 4, 4, 0));
    assert_eq!((ask.song_bpm, ask.song_num, ask.song_den), (96.0, 4, 4));
    assert_eq!(m.view().song.tracks.len(), 1);
    // Another question's answer, or a file read meanwhile, does nothing.
    cmd(
        &mut m,
        Command::Song(SongCommand::AnswerMidiImport {
            ask: ask.id + 1,
            take_timeline: true,
        }),
    );
    read(&mut m, 0, Some(file(Some(96))));
    assert_eq!(m.view().song.tracks.len(), 1);
    cmd(
        &mut m,
        Command::Song(SongCommand::AnswerMidiImport {
            ask: ask.id,
            take_timeline: true,
        }),
    );
    let view = m.view();
    assert_eq!(view.workspace.midi_ask, None);
    assert_eq!(view.song.tracks.len(), 3);
    assert_eq!(m.history_rows(0, u32::MAX).len(), 1);
    assert_eq!(m.play.song().doc.timeline.tempo.bpm(), 120.0);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(m.play.song().doc.timeline.tempo.bpm(), 96.0);

    // Keeping the song's tempo.
    read(&mut m, 0, Some(file(None)));
    let ask = m.view().workspace.midi_ask.expect("asked");
    cmd(
        &mut m,
        Command::Song(SongCommand::AnswerMidiImport {
            ask: ask.id,
            take_timeline: false,
        }),
    );
    assert_eq!(m.view().song.tracks.len(), 3);
    assert_eq!(m.play.song().doc.timeline.tempo.bpm(), 96.0);
}

#[test]
fn esc_or_cancel_brings_nothing_in() {
    let mut m = Model::new(Settings::default());
    read(&mut m, 0, Some(file(None)));
    assert!(m.view().workspace.midi_ask.is_some());
    cmd(&mut m, Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(m.view().workspace.midi_ask, None);
    read(&mut m, 0, Some(file(None)));
    cmd(&mut m, Command::Song(SongCommand::CancelMidiImport));
    assert_eq!(m.view().workspace.midi_ask, None);
    assert_eq!(m.view().song.tracks.len(), 1);
    assert_eq!(m.history_rows(0, u32::MAX).len(), 0);
}

#[test]
fn a_file_that_does_not_read_or_has_no_notes_says_so() {
    let mut m = Model::new(Settings::default());
    read(&mut m, 0, None);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MidiUnreadable {
            file: "song.mid".into()
        })
    );
    let empty = Box::new(Smf {
        format: 0,
        division: 96,
        tracks: vec![SmfTrack {
            tempos: vec![(0, 625_000)],
            ..SmfTrack::default()
        }],
    });
    read(&mut m, 0, Some(empty));
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MidiNoNotes {
            file: "song.mid".into()
        })
    );
}

#[test]
fn a_midi_file_dropped_goes_in_at_the_head_of_the_bar() {
    let mut m = Model::new(Settings::default());
    let held = vec![
        PathBuf::from("/home/me/memo.txt"),
        PathBuf::from("/home/me/a.MID"),
    ];
    m.handle(Input::FilesOver(held.clone()));
    let drop = m.view().workspace.file_drop.expect("held");
    assert_eq!((drop.name.as_str(), drop.midi, drop.audio), ("a.MID", 1, 0));
    assert!(drop.addable);
    assert_eq!(m.view().status.message, Some(StatusMessage::MidiDragging));
    assert_eq!(
        m.handle(Input::FilesAt { x: 10, y: 20 }),
        [Effect::FileEvent(Event::FileDrag { x: 10, y: 20 })]
    );
    let effects = m.handle(Input::FilesDropped(held.clone()));
    let Some(Effect::FileEvent(Event::FileDrop { drop, .. })) = effects.first() else {
        panic!("no drop: {effects:?}");
    };
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::DropAudio {
            drop: *drop,
            track: None,
            tick: 2 * BAR + 1920,
            mode: DropMode::InRow,
        }),
    );
    assert_eq!(
        effects,
        [Effect::ReadMidi {
            path: held[1].clone(),
            origin: 2 * BAR
        }]
    );
}

#[test]
fn several_midi_files_dropped_go_nowhere() {
    let mut m = Model::new(Settings::default());
    let held = vec![
        PathBuf::from("/home/me/a.mid"),
        PathBuf::from("/home/me/b.mid"),
    ];
    m.handle(Input::FilesOver(held.clone()));
    let drop = m.view().workspace.file_drop.expect("held");
    assert_eq!((drop.midi, drop.audio, drop.addable), (2, 0, false));
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MidiManyDragging)
    );
    assert!(m.handle(Input::FilesAt { x: 10, y: 20 }).is_empty());
    assert!(m.handle(Input::FilesDropped(held)).is_empty());
    assert_eq!(m.view().song.tracks.len(), 1);
}

#[test]
fn audio_dropped_with_several_midi_files_still_goes_in() {
    let mut m = Model::new(Settings::default());
    let held = vec![
        PathBuf::from("/home/me/a.mid"),
        PathBuf::from("/home/me/kick.wav"),
        PathBuf::from("/home/me/b.mid"),
    ];
    m.handle(Input::FilesOver(held.clone()));
    let drop = m.view().workspace.file_drop.expect("held");
    assert_eq!(
        (drop.name.as_str(), drop.midi, drop.audio),
        ("kick.wav", 2, 1)
    );
    assert!(matches!(
        m.view().status.message,
        Some(StatusMessage::AudioDragging { audio: 1, sf2: 0 })
    ));
    let effects = m.handle(Input::FilesDropped(held));
    let Some(Effect::FileEvent(Event::FileDrop { drop, .. })) = effects.first() else {
        panic!("no drop: {effects:?}");
    };
    let effects = cmd(
        &mut m,
        Command::Audio(AudioCommand::DropAudio {
            drop: *drop,
            track: None,
            tick: 0,
            mode: DropMode::InRow,
        }),
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::ReadMidi { .. })));
    assert!(
        !effects.is_empty(),
        "the audio file is brought in: {effects:?}"
    );
}

#[test]
fn nothing_while_recording() {
    let mut m = super::tests::playing();
    cmd(&mut m, Command::Transport(TransportCommand::Record));
    assert!(m.play.busy());
    assert!(cmd(&mut m, Command::Song(SongCommand::ImportMidi)).is_empty());
    let tracks = m.view().song.tracks.len();
    read(&mut m, 0, Some(file(Some(96))));
    assert_eq!(m.view().song.tracks.len(), tracks);
}
