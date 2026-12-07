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
    let serial = m.play().serial();
    m.handle(Input::MidiRead {
        name: "song.mid".into(),
        origin,
        goes: MidiGoes::Asking,
        file,
        too_many: false,
        serial,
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
        [Effect::ReadMidi {
            path,
            origin: 0,
            goes: MidiGoes::Asking,
            serial: m.play().serial()
        }]
    );
}

#[test]
fn a_file_read_for_the_song_before_does_not_go_into_this_one() {
    let mut m = Model::new(Settings::default());
    let path = PathBuf::from("/home/me/song.mid");
    let effects = m.handle(Input::MidiPicked(Some(path)));
    let [Effect::ReadMidi { origin, serial, .. }] = effects[..] else {
        panic!("{effects:?}")
    };
    (m.play_mut()).replace_song(meloet_model::Song::new_default(), false, &mut Vec::new());
    m.handle(Input::MidiRead {
        name: "song.mid".into(),
        origin,
        goes: MidiGoes::Asking,
        file: Some(file(Some(96))),
        too_many: false,
        serial,
    });
    assert_eq!(m.view().song.tracks.len(), 1);
    assert_eq!(m.play().undo_count(), 0);
    assert_eq!(m.view().workspace.midi_ask, None);
    // One that does not read says nothing in a song it was not read for.
    let status = m.view().status.message;
    m.handle(Input::MidiRead {
        name: "song.mid".into(),
        origin,
        goes: MidiGoes::Asking,
        file: None,
        too_many: false,
        serial,
    });
    assert_eq!(m.view().status.message, status);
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

/// A file of `notes` notes in one part, 480 a quarter note, at the new song's 96 bpm.
fn file_of(notes: usize) -> Vec<u8> {
    use meloet_smf::smf::{OutFile, OutNote, OutTrack};
    meloet_smf::smf::write(&OutFile {
        division: 480,
        name: String::new(),
        tempos: vec![(0, 625_000)],
        meters: Vec::new(),
        length: 0,
        tracks: vec![OutTrack {
            name: String::new(),
            channel: 0,
            notes: (0..notes as u64)
                .map(|start| OutNote {
                    start,
                    length: 1,
                    key: 60,
                    velocity: 90,
                })
                .collect(),
        }],
    })
}

/// A file read as the core thread reads it, and its answer handed to `m`.
fn read_from_disk(m: &mut Model, path: &std::path::Path) {
    let (file, too_many) = crate::service::read_midi(path);
    let serial = m.play().serial();
    m.handle(Input::MidiRead {
        name: meloet_smf::import::file_name(path),
        origin: 0,
        goes: MidiGoes::Asking,
        file,
        too_many,
        serial,
    });
}

#[test]
fn a_file_over_what_a_read_takes_says_too_many_notes_as_one_over_an_import() {
    use meloet_smf::import::{MAX_IMPORT_NOTES, MAX_READ_NOTES};
    let dir = crate::settings::temp_dir("midi-too-many");
    let too_many = |file: &str| {
        Some(StatusMessage::MidiTooManyNotes {
            file: file.into(),
            max: MAX_IMPORT_NOTES as u32,
        })
    };
    let mut m = Model::new(Settings::default());
    let over_import = dir.join("over-import.mid");
    std::fs::write(&over_import, file_of(MAX_IMPORT_NOTES + 1)).unwrap();
    read_from_disk(&mut m, &over_import);
    assert_eq!(m.view().status.message, too_many("over-import.mid"));

    let mut m = Model::new(Settings::default());
    let over_read = dir.join("over-read.mid");
    std::fs::write(&over_read, file_of(MAX_READ_NOTES + 1)).unwrap();
    read_from_disk(&mut m, &over_read);
    assert_eq!(m.view().status.message, too_many("over-read.mid"));
    assert_eq!(m.view().song.tracks.len(), 1);

    let mut m = Model::new(Settings::default());
    let broken = dir.join("broken.mid");
    std::fs::write(&broken, b"MThd broken").unwrap();
    read_from_disk(&mut m, &broken);
    assert_eq!(
        m.view().status.message,
        Some(StatusMessage::MidiUnreadable {
            file: "broken.mid".into()
        })
    );
    let _ = std::fs::remove_dir_all(dir);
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
            origin: 2 * BAR,
            goes: MidiGoes::Asking,
            serial: m.play().serial()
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
    // Nor a file a plugin dragged out.
    let track = m.play().song().doc.tracks[0].id;
    let place = meloet_model::PluginPlace::Instrument(track);
    let path = PathBuf::from("/home/me/phrase.mid");
    let mut effects = Vec::new();
    (m.play_mut()).plugin_files_dragged_out(place, vec![path], &mut effects);
    let [Effect::FileEvent(Event::PluginDrop { drop })] = effects[..] else {
        panic!("{effects:?}")
    };
    let placed = meloet_protocol::PluginsCommand::PlacePluginDrop {
        drop,
        track: Some(track.0),
        tick: 0,
    };
    assert!(cmd(&mut m, placed).is_empty());
}
