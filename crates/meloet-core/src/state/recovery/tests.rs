use std::fs;
use std::path::{Path, PathBuf};

use meloet_model::{Song, StepKind};
use meloet_protocol::{
    Command, Hint, RecoveryCause, RecoveryView, SongAnswer, SongCommand, SongDialogKind, SongFile,
    StatusMessage, TimelineCommand, TransportCommand, WorkspaceCommand,
};
use meloet_songfile::recovery;

use super::{QUIET_US, cause_file};
use crate::play::tests::{
    cmd, event, new_song_without_pack, on, ready, record_once, report, started, status,
};
use crate::play::{Heard, RecordReport};
use crate::service::{look_at_save_place, recovery_start, save_song};
use crate::settings::temp_dir;
use crate::state::{Effect, Input, Model};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn at(m: &mut Model, t_us: u64, input: Input) -> Vec<Effect> {
    m.set_now(t_us, None);
    m.handle(input)
}

fn tick(m: &mut Model, t_us: u64) -> Vec<Effect> {
    at(m, t_us, Input::Tick)
}

/// The recovery files asked for: (tempo of the song, cause, ending).
fn writes(effects: &[Effect]) -> Vec<(f64, RecoveryCause, bool)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::WriteRecovery {
                song,
                cause,
                ending,
                ..
            } => Some((song.doc.timeline.tempo.bpm(), *cause, *ending)),
            _ => None,
        })
        .collect()
}

fn removes(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::RemoveRecovery))
        .count()
}

fn song(m: &Model) -> Song {
    m.play.song().clone()
}

fn file(m: &Model) -> SongFile {
    m.view().song.file
}

/// The song as saved; "戻さない" keeps the ids given out after it.
fn assert_saved(m: &Model, saved: &Song) {
    let now = song(m).doc;
    assert_eq!(
        meloet_model::Doc {
            next_id: saved.doc.next_id,
            ..now
        },
        saved.doc
    );
}

fn recovery_view(m: &Model) -> Option<RecoveryView> {
    m.view().workspace.recovery
}

/// A button of the song dialog up now.
fn answer(m: &mut Model, answer: SongAnswer) -> Vec<Effect> {
    let dialog = m.view().workspace.song_dialog.expect("a song dialog").id;
    cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog { dialog, answer }),
    )
}

/// Hands the effects on the recovery files in `dir` to the writer thread, as the core
/// thread does, and waits for it.
fn on_disk(dir: &Path, effects: &[Effect]) {
    let writer = recovery::Writer::start(dir.to_path_buf());
    for effect in effects {
        match effect {
            Effect::WriteRecovery {
                song, path, cause, ..
            } => writer.write(
                song.clone(),
                path.clone(),
                cause_file(*cause),
                Vec::new(),
                Vec::new(),
            ),
            Effect::RemoveRecovery => writer.remove(),
            Effect::SetRecoveryAside => writer.set_aside(),
            Effect::SwapRecovery => writer.swap(),
            Effect::RemoveKeptRecovery => writer.remove_kept(),
            _ => {}
        }
    }
}

/// The files in `dir`, sorted.
fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The tempo of the song in the recovery file under `name` in `dir`.
fn tempo_in(dir: &Path, name: &str) -> f64 {
    tempo_if_there(dir, name).expect("the file is there")
}

fn tempo_if_there(dir: &Path, name: &str) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(name)).ok()?).unwrap();
    let song = serde_json::to_vec(&v["song"]).unwrap();
    let song = meloet_songfile::decode(&song).unwrap();
    Some(song.doc.timeline.tempo.bpm())
}

const FILE: &str = recovery::FILE_NAME;
const KEPT: &str = recovery::KEPT_NAME;

/// Saves the way the core thread does, a song never saved in `songs` under its own name;
/// returns the effects that came after.
fn save(m: &mut Model, songs: &Path) -> Vec<Effect> {
    let mut effects = cmd(m, Command::Song(SongCommand::SaveSong));
    let mut after = Vec::new();
    while let Some(i) = effects.iter().position(|e| {
        matches!(
            e,
            Effect::SaveSong { .. } | Effect::PickSaveAs { .. } | Effect::LookAtSavePlace(_)
        )
    }) {
        let answer = match effects.remove(i) {
            Effect::SaveSong { song, to } => {
                let store = crate::audiofiles::AudioStore::new(None);
                save_song(Some(songs), &song, to, &store, &mut |_| {})
            }
            Effect::PickSaveAs { name, .. } => Input::SaveAsPicked(Some(songs.join(name))),
            Effect::LookAtSavePlace(picked) => {
                Input::SavePlaceLooked(look_at_save_place(&picked, m.song_path()))
            }
            _ => unreachable!(),
        };
        let more = m.handle(answer);
        after.extend(more.iter().cloned());
        effects.extend(more);
    }
    after
}

#[test]
fn a_change_is_written_when_the_hands_rest_for_two_seconds() {
    let m = &mut ready();
    assert!(writes(&tick(m, 10_000_000)).is_empty(), "nothing changed");

    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    assert!(m.recovery_waiting());
    assert!(writes(&tick(m, 1_000_000 + QUIET_US - 1)).is_empty());
    // Another change starts the two seconds again.
    at(
        m,
        2_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 110.0 })),
    );
    assert!(writes(&tick(m, 1_000_000 + QUIET_US)).is_empty());
    assert_eq!(
        writes(&tick(m, 2_000_000 + QUIET_US)),
        [(110.0, RecoveryCause::Sudden, false)]
    );
    assert!(!m.recovery_waiting());
    assert!(writes(&tick(m, 9_000_000)).is_empty(), "written once");

    // A change that brings the song back to its file leaves nothing unsaved to write.
    at(
        m,
        10_000_000,
        Input::Command(Command::Song(SongCommand::Undo)),
    );
    at(
        m,
        10_000_001,
        Input::Command(Command::Song(SongCommand::Undo)),
    );
    assert_eq!(file(m), SongFile::NeverSaved);
    assert!(writes(&tick(m, 20_000_000)).is_empty());
}

#[test]
fn nothing_is_written_while_recording_and_the_take_is_written_after() {
    let m = &mut ready();
    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    // The change still waits when the recording starts: it is written at once, so that a
    // start after meloet ended in the middle finds the song the voice was recorded over.
    let record = at(
        m,
        1_500_000,
        Input::Command(Command::Transport(TransportCommand::Record)),
    );
    assert_eq!(writes(&record), [(100.0, RecoveryCause::Sudden, false)]);
    started(m);
    event(m, on(60), 10, 100.0, 0);
    assert!(m.play.busy());
    assert!(writes(&tick(m, 9_000_000)).is_empty(), "recording");
    m.set_now(
        9_100_000,
        Some(Heard {
            tick: 400.0,
            state: meloet_protocol::TransportState::Recording,
            lap: 0,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    let stopped = report(
        m,
        RecordReport::Stopped {
            t_us: 9_100_000,
            tick: 400.0,
            lap: 0,
        },
    );
    assert!(writes(&stopped).is_empty());
    assert_eq!(m.view().song.tracks[0].clips.len(), 1);
    assert!(writes(&tick(m, 9_100_000 + QUIET_US - 1)).is_empty());
    let written = tick(m, 9_100_000 + QUIET_US);
    let Some(Effect::WriteRecovery { song, .. }) = written
        .iter()
        .find(|e| matches!(e, Effect::WriteRecovery { .. }))
    else {
        panic!("the take is written");
    };
    assert_eq!(song.doc.tracks[0].clips.len(), 1);
}

#[test]
fn every_recording_over_a_waiting_change_writes_it_first() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    at(
        m,
        1_000_000,
        Input::Command(Command::Transport(TransportCommand::Record)),
    );
    started(m);
    m.set_now(1_100_000, None);
    cmd(m, Command::Transport(TransportCommand::Record));
    report(
        m,
        RecordReport::Stopped {
            t_us: 1_100_000,
            tick: 400.0,
            lap: 0,
        },
    );
    assert!(!m.play.busy());
    at(
        m,
        2_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    let record = at(
        m,
        2_500_000,
        Input::Command(Command::Transport(TransportCommand::Record)),
    );
    assert_eq!(writes(&record), [(100.0, RecoveryCause::Sudden, false)]);
}

#[test]
fn saving_removes_the_file_and_so_does_closing_without_saving() {
    let songs = temp_dir("recovery-save");
    let m = &mut ready();
    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    assert_eq!(writes(&tick(m, 4_000_000)).len(), 1);
    assert_eq!(removes(&save(m, &songs)), 1);
    assert!(
        writes(&tick(m, 9_000_000)).is_empty(),
        "saved: nothing to write"
    );

    at(
        m,
        10_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 120.0 })),
    );
    let closing = at(m, 10_000_001, Input::CloseRequested);
    assert_eq!(removes(&closing), 0, "the dialog asks first");
    let dialog = m.view().workspace.song_dialog.unwrap().id;
    let effects = cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog,
            answer: SongAnswer::DontSave,
        }),
    );
    assert_eq!(removes(&effects), 1);
    assert!(effects.contains(&Effect::Exit));
    assert!(
        writes(&tick(m, 20_000_000)).is_empty(),
        "nothing more once meloet ends"
    );
    let _ = fs::remove_dir_all(songs);
}

#[test]
fn a_new_song_lets_the_file_go() {
    let m = &mut ready();
    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    cmd(m, Command::Song(SongCommand::NewSong));
    let dialog = m.view().workspace.song_dialog.unwrap().id;
    let effects = cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog,
            answer: SongAnswer::DontSave,
        }),
    );
    assert_eq!(removes(&effects), 1);
    assert!(writes(&tick(m, 9_000_000)).is_empty());
}

#[test]
fn the_pc_ending_writes_at_once_or_says_there_is_nothing() {
    let m = &mut ready();
    assert_eq!(at(m, 1, Input::PcEnding), [Effect::EndingReady]);

    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    let effects = at(m, 1_000_001, Input::PcEnding);
    assert_eq!(writes(&effects), [(100.0, RecoveryCause::PcEnding, true)]);
    assert!(
        writes(&tick(m, 9_000_000)).is_empty(),
        "the change waits no more"
    );
    // Asked again (logind first, then the signal): the file holds it already.
    assert_eq!(at(m, 9_000_001, Input::PcEnding), [Effect::EndingReady]);
}

#[test]
fn the_pc_ending_writes_over_a_file_written_every_now_and_then() {
    let m = &mut ready();
    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    assert_eq!(
        writes(&tick(m, 4_000_000)),
        [(100.0, RecoveryCause::Sudden, false)]
    );
    assert_eq!(
        writes(&at(m, 5_000_000, Input::PcEnding)),
        [(100.0, RecoveryCause::PcEnding, true)]
    );
}

#[test]
fn the_pc_ending_stops_a_recording_and_writes_the_take() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    started(m);
    event(m, on(60), 10, 100.0, 0);
    m.set_now(
        200,
        Some(Heard {
            tick: 400.0,
            state: meloet_protocol::TransportState::Recording,
            lap: 0,
        }),
    );
    let asked = m.handle(Input::PcEnding);
    assert!(writes(&asked).is_empty());
    assert!(!asked.contains(&Effect::EndingReady), "waits for the take");
    let effects = report(
        m,
        RecordReport::Stopped {
            t_us: 200,
            tick: 400.0,
            lap: 0,
        },
    );
    let Some(Effect::WriteRecovery { song, ending, .. }) = effects
        .iter()
        .find(|e| matches!(e, Effect::WriteRecovery { .. }))
    else {
        panic!("written once the take is in: {effects:?}");
    };
    assert!(ending);
    assert_eq!(song.doc.tracks[0].clips.len(), 1);
}

/// A song with a take, saved, then changed (tempo), and the recovery file written as the PC
/// ends. Returns the saved song, the changed song and the song's path.
fn saved_then_changed(dir: &Path, songs: &Path) -> (Song, Song, PathBuf) {
    let m = &mut ready();
    record_once(m, &[(60, 0.0, 100.0)], BAR as f64);
    save(m, songs);
    let saved = song(m);
    at(
        m,
        1_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 140.0 })),
    );
    record_once(m, &[(62, 0.0, 100.0)], BAR as f64);
    let effects = at(m, 2_000_000, Input::PcEnding);
    let Some(Effect::WriteRecovery {
        song, path, cause, ..
    }) = effects
        .into_iter()
        .find(|e| matches!(e, Effect::WriteRecovery { .. }))
    else {
        panic!("written");
    };
    recovery::write(
        dir,
        &recovery::encode(&song, path.as_deref(), cause_file(cause), 1_794_750_060_000),
    )
    .unwrap();
    (saved, *song, path.unwrap())
}

fn start_from(dir: &Path) -> (Model, Vec<Effect>) {
    let mut m = ready();
    let start = recovery_start(dir, meloet_model::Language::Ja).expect("a recovery file");
    let effects = m.handle(Input::RecoveryFound(Box::new(start)));
    (m, effects)
}

#[test]
fn the_start_brings_the_song_back_unsaved_with_the_hint() {
    let (dir, songs) = (temp_dir("recovery-start"), temp_dir("recovery-start-songs"));
    let (_, changed, path) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(song(m), changed);
    assert_eq!(m.song_path(), Some(path.as_path()));
    assert_eq!(file(m), SongFile::Changed);
    assert_eq!(
        recovery_view(m),
        Some(RecoveryView::Recovered {
            vocals: None,
            written_ms: 1_794_750_060_000,
            cause: RecoveryCause::PcEnding,
            song: Some("はじめての曲".into()),
            takes: 2,
        })
    );
    assert_eq!(m.view().workspace.hint, None);
    assert_eq!(status(m), Some(StatusMessage::Recovered));
    // Bringing it back is the first step, over the song as saved (mock F-Recover1: "1 / 1").
    assert_eq!(m.play.steps(), [StepKind::Recovered]);
    assert_eq!((m.view().song.undo_count, m.view().song.redo_count), (1, 0));
    assert!(dir.join(recovery::FILE_NAME).exists(), "kept until saved");

    // Playing and recording leave the hint up.
    record_once(m, &[(64, 0.0, 100.0)], BAR as f64);
    cmd(m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert!(matches!(
        recovery_view(m),
        Some(RecoveryView::Recovered { .. })
    ));

    // Saving puts it away, and the song goes where it came from.
    assert_eq!(removes(&save(m, &songs)), 1);
    assert_eq!(recovery_view(m), None);
    assert_eq!(meloet_songfile::read(&path).unwrap(), song(m));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn dont_restore_is_the_second_step_and_undo_goes_back_through_both() {
    let (dir, songs) = (
        temp_dir("recovery-discard"),
        temp_dir("recovery-discard-songs"),
    );
    let (saved, changed, path) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;

    let effects = cmd(m, Command::Song(SongCommand::DiscardRecovered));
    assert_eq!(removes(&effects), 0, "asked first");
    let effects = answer(m, SongAnswer::Keep);
    assert_eq!(
        removes(&effects),
        0,
        "「残す」: the file stays until the next save"
    );
    assert_saved(m, &saved);
    assert_eq!(file(m), SongFile::Saved);
    assert_eq!(recovery_view(m), None);
    assert_eq!(status(m), Some(StatusMessage::RecoveryDiscarded));
    assert_eq!(
        m.play.steps(),
        [StepKind::Recovered, StepKind::DiscardRecovered],
        "mock F-Recover2: 2 / 2"
    );
    assert_eq!(m.view().song.undo_count, 2);
    // The saved song's ids are below the ones given out in the song brought back.
    assert_eq!(song(m).doc.next_id, changed.doc.next_id);
    assert!(
        writes(&tick(m, 60_000_000)).is_empty(),
        "nothing unsaved to write"
    );

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(song(m), changed);
    assert_eq!(file(m), SongFile::Changed);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_saved(m, &saved);
    assert_eq!(file(m), SongFile::Saved);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(song(m), changed);
    // Once more: the song as saved, before the recovered step, which matches the file.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_saved(m, &saved);
    assert_eq!(file(m), SongFile::Saved);
    assert_eq!(m.view().song.undo_count, 0);
    assert!(
        writes(&tick(m, 120_000_000)).is_empty(),
        "nothing unsaved to write"
    );
    // And forward through both again.
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(song(m), changed);
    assert_eq!(file(m), SongFile::Changed);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_saved(m, &saved);
    assert_eq!(file(m), SongFile::Saved);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(song(m), changed);
    assert_eq!(file(m), SongFile::Changed);

    // Saved again: the file has the song brought back.
    save(m, &songs);
    assert_eq!(meloet_songfile::read(&path).unwrap(), changed);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn dont_restore_asks_whether_the_file_goes_too() {
    let (dir, songs) = (
        temp_dir("recovery-delete"),
        temp_dir("recovery-delete-songs"),
    );
    let (saved, changed, _) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;

    let effects = at(
        m,
        1_000_000,
        Input::Command(Command::Song(SongCommand::DiscardRecovered)),
    );
    assert_eq!(removes(&effects), 0);
    on_disk(&dir, &effects);
    assert_eq!(files_in(&dir), [KEPT], "set aside as it was");
    let d = m.view().workspace.song_dialog.expect("asked");
    assert_eq!(
        (d.kind, d.title.as_str()),
        (SongDialogKind::DeleteRecovery, "はじめての曲")
    );
    assert_eq!(m.view().song.undo_count, 2, "the question is not a step");
    // A button this dialog does not have does nothing.
    answer(m, SongAnswer::Save);
    assert_eq!(m.view().workspace.song_dialog, Some(d.clone()));

    let effects = at(
        m,
        1_000_001,
        Input::Command(Command::Song(SongCommand::AnswerSongDialog {
            dialog: d.id,
            answer: SongAnswer::Delete,
        })),
    );
    assert_eq!(removes(&effects), 0);
    assert!(effects.contains(&Effect::RemoveKeptRecovery));
    on_disk(&dir, &effects);
    assert!(files_in(&dir).is_empty());
    assert_eq!(m.view().workspace.song_dialog, None);
    assert_eq!(status(m), Some(StatusMessage::RecoveryDiscarded));
    assert_eq!(m.view().song.undo_count, 2);
    assert_saved(m, &saved);
    on_disk(&dir, &tick(m, 60_000_000));
    assert!(
        recovery_start(&dir, meloet_model::Language::Ja).is_none(),
        "a start after a crash finds nothing"
    );

    // Undo still brings the changes back, unsaved, and they are written again.
    at(
        m,
        70_000_000,
        Input::Command(Command::Song(SongCommand::Undo)),
    );
    assert_eq!(song(m), changed);
    assert_eq!(file(m), SongFile::Changed);
    assert!(writes(&tick(m, 70_000_000 + QUIET_US - 1)).is_empty());
    let effects = tick(m, 70_000_000 + QUIET_US);
    assert_eq!(writes(&effects), [(140.0, RecoveryCause::Sudden, false)]);
    on_disk(&dir, &effects);
    let (again, _) = start_from(&dir);
    assert_eq!(song(&again), changed);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn esc_on_the_question_keeps_the_file() {
    let (dir, songs) = (temp_dir("recovery-keep"), temp_dir("recovery-keep-songs"));
    saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    on_disk(&dir, &cmd(m, Command::Song(SongCommand::DiscardRecovered)));
    let effects = cmd(m, Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(removes(&effects), 0);
    on_disk(&dir, &effects);
    assert_eq!(m.view().workspace.song_dialog, None);
    assert_eq!(status(m), Some(StatusMessage::RecoveryDiscarded));
    assert_eq!(files_in(&dir), [KEPT]);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn the_serial_goes_up_on_coming_back_on_dont_restore_and_on_undo_over_them() {
    let (dir, songs) = (
        temp_dir("recovery-serial"),
        temp_dir("recovery-serial-songs"),
    );
    saved_then_changed(&dir, &songs);
    let first = ready().view().song.serial;
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    let serial = |m: &Model| m.view().song.serial;
    assert_eq!(serial(m), first + 1);
    cmd(m, Command::Song(SongCommand::DiscardRecovered));
    assert_eq!(serial(m), first + 2);
    // Undo and redo over these two steps go between the recovered and the saved song.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(serial(m), first + 3);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(serial(m), first + 4);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(serial(m), first + 5);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn a_new_song_never_saved_comes_back_and_dont_restore_empties_it() {
    let dir = temp_dir("recovery-new");
    let m = &mut ready();
    record_once(m, &[(60, 0.0, 100.0)], BAR as f64);
    let effects = at(m, 1_000_000, Input::PcEnding);
    let Some(Effect::WriteRecovery {
        song: written,
        path: None,
        ..
    }) = effects
        .into_iter()
        .find(|e| matches!(e, Effect::WriteRecovery { .. }))
    else {
        panic!("written without a path");
    };
    recovery::write(
        &dir,
        &recovery::encode(&written, None, cause_file(RecoveryCause::Sudden), 7),
    )
    .unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(song(m), *written);
    assert_eq!(m.song_path(), None);
    assert_eq!(file(m), SongFile::Changed);
    assert_eq!(
        recovery_view(m),
        Some(RecoveryView::Recovered {
            vocals: None,
            written_ms: 7,
            cause: RecoveryCause::Sudden,
            song: None,
            takes: 1,
        })
    );
    cmd(m, Command::Song(SongCommand::DiscardRecovered));
    assert_eq!(song(m).doc.tracks, new_song_without_pack().doc.tracks);
    assert_eq!(file(m), SongFile::NeverSaved);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(song(m), *written);
    assert_eq!(file(m), SongFile::Changed);
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(song(m).doc.tracks, new_song_without_pack().doc.tracks);
    assert_eq!(file(m), SongFile::NeverSaved);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_unreadable_file_opens_the_song_last_saved_and_is_kept() {
    let (dir, songs) = (
        temp_dir("recovery-unread"),
        temp_dir("recovery-unread-songs"),
    );
    let (saved, _, path) = saved_then_changed(&dir, &songs);
    // A newer meloet's file: the head reads, the song does not.
    let file_path = dir.join(recovery::FILE_NAME);
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&file_path).unwrap()).unwrap();
    v["version"] = 99.into();
    fs::write(&file_path, serde_json::to_vec(&v).unwrap()).unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(song(m), saved);
    assert_eq!(m.song_path(), Some(path.as_path()));
    assert_eq!(file(m), SongFile::Saved);
    assert_eq!(
        recovery_view(m),
        Some(RecoveryView::Unreadable {
            song: Some("はじめての曲".into())
        })
    );
    assert_eq!(
        status(m),
        Some(StatusMessage::RecoveryUnreadable { saved_song: true })
    );
    let kept: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(kept.len(), 1);
    assert!(!file_path.exists());

    assert_eq!(
        cmd(m, Command::Song(SongCommand::ShowRecoveryFile)),
        [Effect::ShowFile(kept[0].clone())]
    );
    assert!(
        recovery_view(m).is_some(),
        "showing the file keeps the hint"
    );
    assert_eq!(
        cmd(m, Command::Song(SongCommand::DiscardRecovered)),
        [],
        "no 戻さない here"
    );
    cmd(m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert_eq!(recovery_view(m), None);
    assert!(kept[0].exists());
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn an_unreadable_file_of_a_song_never_saved_opens_a_new_song() {
    let dir = temp_dir("recovery-unread-new");
    fs::write(dir.join(recovery::FILE_NAME), b"{\"format\":").unwrap();
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(song(m), Song::new_default());
    assert_eq!(file(m), SongFile::NeverSaved);
    assert_eq!(
        recovery_view(m),
        Some(RecoveryView::Unreadable { song: None })
    );
    assert_eq!(
        status(m),
        Some(StatusMessage::RecoveryUnreadable { saved_song: false })
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_hint_about_sound_waits_behind_the_recovery_hint() {
    let dir = temp_dir("recovery-hints");
    fs::write(dir.join(recovery::FILE_NAME), b"x").unwrap();
    let (mut m, _) = start_from(&dir);
    assert_eq!(m.view().workspace.hint, None);
    cmd(&mut m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert_eq!(m.view().workspace.recovery, None);
    assert_eq!(m.view().workspace.hint, Some(Hint::EmptyArrange));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_recovery_hint_waits_behind_the_output_chooser() {
    let dir = temp_dir("recovery-chooser");
    fs::write(dir.join(recovery::FILE_NAME), b"x").unwrap();
    let mut m = Model::new(crate::settings::Settings::default());
    m.handle(Input::KeyboardAdded(meloet_midi::Keyboard {
        id: "kb1".into(),
        name: "Keystation 49".into(),
        port_name: "MIDI 1".into(),
        address: "24:0".into(),
    }));
    m.handle(Input::RecoveryFound(Box::new(
        recovery_start(&dir, meloet_model::Language::Ja).unwrap(),
    )));
    assert!(m.view().workspace.chooser.is_some());
    assert_eq!(m.view().workspace.recovery, None);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_recording_over_a_song_that_is_written_already_writes_nothing_more() {
    let m = &mut ready();
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    // Nothing changed: nothing to write.
    let record = at(
        m,
        1_000_000,
        Input::Command(Command::Transport(TransportCommand::Record)),
    );
    assert!(writes(&record).is_empty());
    started(m);
    m.set_now(1_100_000, None);
    cmd(m, Command::Transport(TransportCommand::Record));
    report(
        m,
        RecordReport::Stopped {
            t_us: 1_100_000,
            tick: 400.0,
            lap: 0,
        },
    );
    // A change that was written when the hands rested.
    at(
        m,
        2_000_000,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm: 100.0 })),
    );
    assert_eq!(writes(&tick(m, 2_000_000 + QUIET_US)).len(), 1);
    let record = at(
        m,
        9_000_000,
        Input::Command(Command::Transport(TransportCommand::Record)),
    );
    assert!(writes(&record).is_empty(), "the file holds the song");
}

/// A recording that was going on when meloet ended: its note and its file in `dir`.
fn left_recording(dir: &Path, frames: usize) {
    use crate::audiofiles::work_audio_dir;
    use crate::vocalrec::{Marks, NoteFile, RecNote, WavFile, write_note};
    use meloet_protocol::RecordFormat;
    let audio = work_audio_dir(dir);
    fs::create_dir_all(&audio).unwrap();
    let mut wav =
        WavFile::create(&audio.join("歌 9.wav"), 48_000, 1, RecordFormat::Bits24).unwrap();
    wav.write(&vec![0.25; frames]).unwrap();
    wav.sync().unwrap();
    // No `finish`: the lengths in the head are the ones of a file still being written.
    drop(wav);
    let note = RecNote::new(
        None,
        48_000,
        RecordFormat::Bits24,
        vec![NoteFile {
            file: "歌 9.wav".into(),
            track: 77,
            track_name: "歌".into(),
            channels: 1,
        }],
        Marks {
            from: 0,
            loop_range: None,
            roll: Some((0.0, 0.0)),
            laps: Vec::new(),
            punch: None,
        },
    );
    write_note(dir, &note).unwrap();
}

#[test]
fn a_kept_recording_is_written_at_once_and_its_note_stays_until_then() {
    let dir = temp_dir("recovery-kept-voice");
    left_recording(&dir, 48_000);
    let note = dir.join(crate::vocalrec::REC_NOTE);
    let (m, effects) = start_from(&dir);
    assert!(matches!(
        recovery_view(&m),
        Some(RecoveryView::Recovered {
            vocals: Some(meloet_protocol::KeptVocals { count: 1, .. }),
            ..
        })
    ));
    // Not two seconds later: until the file holds the clip, only the note knows where it
    // belongs.
    let Some(Effect::WriteRecovery { song, path, .. }) = effects
        .iter()
        .find(|e| matches!(e, Effect::WriteRecovery { .. }))
    else {
        panic!("written at the start: {effects:?}");
    };
    assert_eq!(song.doc.audio.len(), 1);
    assert_eq!(song.doc.audio[0].file, "歌 9.wav");
    assert!(note.exists(), "the note waits for the recovery file");

    // meloet ends again before the note is gone, the recovery file written or not: the
    // voice comes back once, not twice.
    let (again, _) = start_from(&dir);
    assert_eq!(again.play.song().doc.audio.len(), 1);
    recovery::write(
        &dir,
        &recovery::encode(song, path.as_deref(), cause_file(RecoveryCause::Sudden), 1),
    )
    .unwrap();
    assert!(note.exists());
    let (again, effects) = start_from(&dir);
    assert_eq!(again.play.song().doc.audio.len(), 1);
    assert_eq!(again.play.song().doc.tracks.len(), song.doc.tracks.len());
    assert!(matches!(
        recovery_view(&again),
        Some(RecoveryView::Recovered { vocals: None, .. })
    ));
    assert!(writes(&effects).is_empty());
    assert!(!note.exists(), "nothing of it was left to keep");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_file_with_only_its_head_is_not_left_behind() {
    // meloet ended while counting in: the file was made, and nothing was written into it.
    let dir = temp_dir("recovery-head-only");
    left_recording(&dir, 0);
    let file = crate::audiofiles::work_audio_dir(&dir).join("歌 9.wav");
    assert_eq!(fs::metadata(&file).unwrap().len(), 44);
    assert!(
        recovery_start(&dir, meloet_model::Language::Ja).is_some_and(|start| matches!(
            start,
            crate::state::RecoveryStart::Read { vocals: None, .. }
        ))
    );
    assert!(!file.exists());
    assert!(!dir.join(crate::vocalrec::REC_NOTE).exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_file_handed_at_the_start_asks_about_the_song_brought_back_first() {
    let (dir, songs) = (temp_dir("recovery-given"), temp_dir("recovery-given-songs"));
    let (_, changed, path) = saved_then_changed(&dir, &songs);
    let other = songs.join("other.meloet");
    meloet_songfile::save(&other, &Song::new_default()).unwrap();
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    m.handle(Input::OpenGiven(other.clone()));
    assert_eq!(
        m.view().workspace.song_dialog,
        None,
        "not before the screen"
    );
    m.handle(Input::ScreenUp);
    let d = m.view().workspace.song_dialog.expect("asked");
    assert_eq!(
        (d.kind, d.title.as_str()),
        (meloet_protocol::SongDialogKind::Unsaved, "はじめての曲")
    );
    cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: d.id,
            answer: SongAnswer::Cancel,
        }),
    );
    assert_eq!(song(m), changed);
    assert!(recovery_view(m).is_some(), "still brought back");

    // The song brought back is that file's: it stays as it is.
    m.handle(Input::OpenGiven(path));
    assert_eq!(m.view().workspace.song_dialog, None);
    assert_eq!(song(m), changed);

    m.handle(Input::OpenGiven(other.clone()));
    let d = m.view().workspace.song_dialog.expect("asked");
    let effects = cmd(
        m,
        Command::Song(SongCommand::AnswerSongDialog {
            dialog: d.id,
            answer: SongAnswer::DontSave,
        }),
    );
    let read = effects.into_iter().find_map(|e| match e {
        Effect::ReadSong { path, previous } => Some((path, previous)),
        _ => None,
    });
    assert_eq!(read, Some((other.clone(), false)));
    let effects = m.handle(crate::service::read_song(other.clone(), false));
    assert_eq!(removes(&effects), 1, "the song brought back was let go");
    assert_eq!(m.song_path(), Some(other.as_path()));
    assert_eq!(recovery_view(m), None);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

fn set_tempo(m: &mut Model, t_us: u64, bpm: f64) -> Vec<Effect> {
    at(
        m,
        t_us,
        Input::Command(Command::Timeline(TimelineCommand::SetTempo { bpm })),
    )
}

fn tempo(m: &Model) -> f64 {
    song(m).doc.timeline.tempo.bpm()
}

fn discard(m: &mut Model) -> Vec<Effect> {
    cmd(m, Command::Song(SongCommand::DiscardRecovered))
}

fn asked(m: &Model) -> Option<SongDialogKind> {
    m.view().workspace.song_dialog.map(|d| d.kind)
}

/// The hint of the song `saved_then_changed` left: its own date and two takes.
fn kept_hint() -> Option<RecoveryView> {
    Some(RecoveryView::Recovered {
        vocals: None,
        written_ms: 1_794_750_060_000,
        cause: RecoveryCause::PcEnding,
        song: Some("はじめての曲".into()),
        takes: 2,
    })
}

/// A start brings the song of `saved_then_changed` (tempo 140) back; "戻さない", `answer` to
/// the question, then the tempo set to 90 and written two seconds later.
fn kept_then_changed(dir: &Path, answer_with: SongAnswer) -> Model {
    let (mut m, _) = start_from(dir);
    on_disk(dir, &discard(&mut m));
    on_disk(dir, &answer(&mut m, answer_with));
    on_disk(dir, &set_tempo(&mut m, 1_000_000, 90.0));
    on_disk(dir, &tick(&mut m, 1_000_000 + QUIET_US));
    m
}

#[test]
fn a_change_after_keep_leaves_the_dropped_changes_for_the_next_start() {
    let (dir, songs) = (temp_dir("recovery-kept"), temp_dir("recovery-kept-songs"));
    let (saved, changed, _) = saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    assert_eq!(files_in(&dir), [KEPT, FILE]);
    assert_eq!((tempo_in(&dir, FILE), tempo_in(&dir, KEPT)), (90.0, 140.0));

    // The newer one comes back first, with its own hint.
    let (mut again, _) = start_from(&dir);
    let again = &mut again;
    assert_eq!(tempo(again), 90.0);
    let Some(RecoveryView::Recovered {
        written_ms, takes, ..
    }) = recovery_view(again)
    else {
        panic!("the hint of the newer one");
    };
    assert_ne!(written_ms, 1_794_750_060_000);
    assert_eq!(takes, 1);
    assert_eq!(files_in(&dir), [KEPT, FILE], "a start moves nothing");

    // "戻さない" on it brings the kept one back in place of the question, and the two files
    // change places: the one let go of is the kept one now.
    let effects = discard(again);
    assert_eq!(removes(&effects), 0);
    assert!(writes(&effects).is_empty());
    on_disk(&dir, &effects);
    assert_eq!(asked(again), None);
    assert_eq!(song(again), changed);
    assert_eq!(recovery_view(again), kept_hint());
    assert_eq!(status(again), Some(StatusMessage::Recovered));
    assert_eq!(file(again), SongFile::Changed);
    assert_eq!(again.play.steps(), [StepKind::Recovered]);
    assert_eq!((tempo_in(&dir, FILE), tempo_in(&dir, KEPT)), (140.0, 90.0));
    assert!(
        writes(&tick(again, 60_000_000)).is_empty(),
        "the file holds this song already"
    );

    // "戻さない" once more is the one of every day: the question, and the file set aside.
    on_disk(&dir, &discard(again));
    assert_eq!(asked(again), Some(SongDialogKind::DeleteRecovery));
    assert_saved(again, &saved);
    assert_eq!(files_in(&dir), [KEPT]);
    assert_eq!(tempo_in(&dir, KEPT), 140.0);
    on_disk(&dir, &answer(again, SongAnswer::Keep));
    assert_eq!(files_in(&dir), [KEPT]);
    let (third, _) = start_from(&dir);
    assert_eq!(song(&third), changed);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn delete_removes_the_kept_file_and_not_one_written_since() {
    let (dir, songs) = (
        temp_dir("recovery-delete-kept"),
        temp_dir("recovery-delete-kept-songs"),
    );
    saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    on_disk(&dir, &discard(m));
    let dialog = m.view().workspace.song_dialog.expect("asked").id;
    // The song changes while the question is up (a keyboard's fader, the AI link).
    on_disk(&dir, &set_tempo(m, 1_000_000, 90.0));
    on_disk(&dir, &tick(m, 1_000_000 + QUIET_US));
    assert_eq!((tempo_in(&dir, FILE), tempo_in(&dir, KEPT)), (90.0, 140.0));
    on_disk(
        &dir,
        &cmd(
            m,
            Command::Song(SongCommand::AnswerSongDialog {
                dialog,
                answer: SongAnswer::Delete,
            }),
        ),
    );
    assert_eq!(files_in(&dir), [FILE]);
    assert_eq!(tempo_in(&dir, FILE), 90.0);
    assert!(
        writes(&tick(m, 60_000_000)).is_empty(),
        "the file written since is still what the song is"
    );

    let (mut again, _) = start_from(&dir);
    assert_eq!(tempo(&again), 90.0);
    discard(&mut again);
    assert_eq!(asked(&again), Some(SongDialogKind::DeleteRecovery));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn a_save_a_new_song_and_closing_remove_both_files() {
    for how in 0..3 {
        let (dir, songs) = (
            temp_dir("recovery-both-gone"),
            temp_dir("recovery-both-gone-songs"),
        );
        saved_then_changed(&dir, &songs);
        let mut m = kept_then_changed(&dir, SongAnswer::Keep);
        let m = &mut m;
        assert_eq!(files_in(&dir), [KEPT, FILE]);
        let effects = match how {
            0 => save(m, &songs),
            1 => {
                cmd(m, Command::Song(SongCommand::NewSong));
                answer(m, SongAnswer::DontSave)
            }
            _ => {
                m.handle(Input::CloseRequested);
                answer(m, SongAnswer::DontSave)
            }
        };
        assert_eq!(removes(&effects), 1, "{how}");
        on_disk(&dir, &effects);
        assert!(files_in(&dir).is_empty(), "{how}: {:?}", files_in(&dir));
        assert!(recovery_start(&dir, meloet_model::Language::Ja).is_none());
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
    }
}

#[test]
fn a_song_opened_removes_both_files() {
    let (dir, songs) = (
        temp_dir("recovery-both-open"),
        temp_dir("recovery-both-open-songs"),
    );
    saved_then_changed(&dir, &songs);
    let other = songs.join("other.meloet");
    meloet_songfile::save(&other, &Song::new_default()).unwrap();
    let mut m = kept_then_changed(&dir, SongAnswer::Keep);
    let m = &mut m;
    m.handle(Input::ScreenUp);
    m.handle(Input::OpenGiven(other.clone()));
    answer(m, SongAnswer::DontSave);
    let effects = m.handle(crate::service::read_song(other.clone(), false));
    assert_eq!(removes(&effects), 1);
    on_disk(&dir, &effects);
    assert!(files_in(&dir).is_empty());
    // A change of the song opened is the only file from here on.
    on_disk(&dir, &set_tempo(m, 5_000_000, 70.0));
    on_disk(&dir, &tick(m, 5_000_000 + QUIET_US));
    assert_eq!(files_in(&dir), [FILE]);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn dont_restore_and_a_sudden_end_bring_the_dropped_changes_back() {
    let (dir, songs) = (
        temp_dir("recovery-kept-only"),
        temp_dir("recovery-kept-only-songs"),
    );
    let (_, changed, path) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    // meloet ends with the question still up, and nothing changed since.
    on_disk(&dir, &discard(&mut m));
    assert!(writes(&tick(&mut m, 60_000_000)).is_empty());
    assert_eq!(files_in(&dir), [KEPT]);

    // The kept file alone is the recovery file of the next start.
    let (mut again, _) = start_from(&dir);
    let again = &mut again;
    assert_eq!(song(again), changed);
    assert_eq!(again.song_path(), Some(path.as_path()));
    assert_eq!(recovery_view(again), kept_hint());
    assert_eq!(files_in(&dir), [FILE]);
    assert!(writes(&tick(again, 60_000_000)).is_empty());

    // "戻さない" on it asks as ever; "消す" leaves nothing.
    on_disk(&dir, &discard(again));
    assert_eq!(asked(again), Some(SongDialogKind::DeleteRecovery));
    assert_eq!(files_in(&dir), [KEPT]);
    on_disk(&dir, &answer(again, SongAnswer::Delete));
    assert!(files_in(&dir).is_empty());
    assert!(recovery_start(&dir, meloet_model::Language::Ja).is_none());
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn an_unreadable_kept_file_is_put_aside_and_the_newer_one_comes_back() {
    let (dir, songs) = (
        temp_dir("recovery-kept-broken"),
        temp_dir("recovery-kept-broken-songs"),
    );
    saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    fs::write(dir.join(KEPT), b"{\"format\":").unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(tempo(m), 90.0);
    assert!(matches!(
        recovery_view(m),
        Some(RecoveryView::Recovered { .. })
    ));
    let names = files_in(&dir);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0].starts_with("recovery-unreadable-"), "{names:?}");
    assert_eq!(fs::read(dir.join(&names[0])).unwrap(), b"{\"format\":");
    assert_eq!(names[1], FILE);
    // Nothing else waits behind it.
    discard(m);
    assert_eq!(asked(m), Some(SongDialogKind::DeleteRecovery));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn an_unreadable_kept_file_alone_is_told_of_as_a_recovery_file() {
    let (dir, songs) = (
        temp_dir("recovery-kept-alone-broken"),
        temp_dir("recovery-kept-alone-broken-songs"),
    );
    let (saved, _, _) = saved_then_changed(&dir, &songs);
    let mut v: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
    v["version"] = 99.into();
    fs::remove_file(dir.join(FILE)).unwrap();
    fs::write(dir.join(KEPT), serde_json::to_vec(&v).unwrap()).unwrap();

    let (m, _) = start_from(&dir);
    assert_eq!(song(&m), saved);
    assert_eq!(
        recovery_view(&m),
        Some(RecoveryView::Unreadable {
            song: Some("はじめての曲".into())
        })
    );
    let names = files_in(&dir);
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].starts_with("recovery-unreadable-"), "{names:?}");
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn an_unreadable_recovery_file_leaves_the_kept_one_for_the_next_start() {
    let (dir, songs) = (
        temp_dir("recovery-newer-broken"),
        temp_dir("recovery-newer-broken-songs"),
    );
    let (_, changed, _) = saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    fs::write(dir.join(FILE), b"{\"format\":").unwrap();

    let (m, _) = start_from(&dir);
    assert!(matches!(
        recovery_view(&m),
        Some(RecoveryView::Unreadable { .. })
    ));
    assert!(dir.join(KEPT).exists());
    assert_eq!(tempo_in(&dir, KEPT), 140.0);
    let (again, _) = start_from(&dir);
    assert_eq!(song(&again), changed);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

/// The files in `dir` but the one set aside as unreadable, which must be there.
fn files_but_unreadable(dir: &Path) -> Vec<String> {
    let (unread, rest): (Vec<String>, Vec<String>) = files_in(dir)
        .into_iter()
        .partition(|n| n.starts_with("recovery-unreadable-"));
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert_eq!(fs::read(dir.join(&unread[0])).unwrap(), b"{\"format\":");
    rest
}

#[test]
fn closing_the_unreadable_hint_brings_the_kept_one_back() {
    let (dir, songs) = (
        temp_dir("recovery-newer-broken-closed"),
        temp_dir("recovery-newer-broken-closed-songs"),
    );
    let (saved, changed, _) = saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    fs::write(dir.join(FILE), b"{\"format\":").unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert!(matches!(
        recovery_view(m),
        Some(RecoveryView::Unreadable { .. })
    ));
    assert_eq!(files_but_unreadable(&dir), [KEPT]);

    // "閉じる" brings the kept one back, as a start with only the kept file does.
    let effects = cmd(m, Command::Workspace(WorkspaceCommand::DismissHint));
    assert_eq!(removes(&effects), 0);
    on_disk(&dir, &effects);
    assert_eq!(song(m), changed);
    assert_eq!(recovery_view(m), kept_hint());
    assert_eq!(status(m), Some(StatusMessage::Recovered));
    assert_eq!(file(m), SongFile::Changed);
    assert_eq!(m.play.steps(), [StepKind::Recovered]);
    assert_eq!(files_but_unreadable(&dir), [FILE]);
    assert_eq!(tempo_in(&dir, FILE), 140.0);
    assert!(
        writes(&tick(m, 60_000_000)).is_empty(),
        "the file holds this song already"
    );

    // Nothing else waits behind it: "戻さない" asks as ever.
    on_disk(&dir, &discard(m));
    assert_eq!(asked(m), Some(SongDialogKind::DeleteRecovery));
    assert_saved(m, &saved);
    assert_eq!(files_but_unreadable(&dir), [KEPT]);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn changes_made_before_the_unreadable_hint_is_closed_are_kept_beside() {
    let (dir, songs) = (
        temp_dir("recovery-newer-broken-changed"),
        temp_dir("recovery-newer-broken-changed-songs"),
    );
    let (_, changed, _) = saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    fs::write(dir.join(FILE), b"{\"format\":").unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    // Changed less than two seconds before the hint is closed: not written yet.
    on_disk(&dir, &set_tempo(m, 70_000_000, 100.0));
    assert_eq!(files_but_unreadable(&dir), [KEPT]);
    let effects = at(
        m,
        70_500_000,
        Input::Command(Command::Workspace(WorkspaceCommand::DismissHint)),
    );
    on_disk(&dir, &effects);
    assert_eq!(song(m), changed);
    assert_eq!(recovery_view(m), kept_hint());
    assert_eq!(files_but_unreadable(&dir), [KEPT, FILE]);
    assert_eq!((tempo_in(&dir, FILE), tempo_in(&dir, KEPT)), (140.0, 100.0));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn a_start_after_the_two_files_stopped_changing_places_half_way_loses_neither() {
    for stopped_after in 1..=2 {
        let (dir, songs) = (
            temp_dir("recovery-swap-stopped"),
            temp_dir("recovery-swap-stopped-songs"),
        );
        saved_then_changed(&dir, &songs);
        kept_then_changed(&dir, SongAnswer::Keep);
        // The renames of the swap, by hand, up to where meloet ended.
        let between = dir.join(".recovery-kept.json.between");
        fs::rename(dir.join(KEPT), &between).unwrap();
        if stopped_after == 2 {
            fs::rename(dir.join(FILE), dir.join(KEPT)).unwrap();
        }

        let (mut m, _) = start_from(&dir);
        let m = &mut m;
        assert_eq!(files_in(&dir), [KEPT, FILE], "{stopped_after}");
        let (first, second) = if stopped_after == 1 {
            (90.0, 140.0)
        } else {
            (140.0, 90.0)
        };
        assert_eq!(tempo(m), first, "{stopped_after}");
        on_disk(&dir, &discard(m));
        assert_eq!(tempo(m), second, "{stopped_after}");
        assert_eq!(
            (tempo_in(&dir, FILE), tempo_in(&dir, KEPT)),
            (second, first)
        );
        let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
    }
}

#[test]
fn undo_after_dont_restore_is_written_beside_the_kept_file() {
    let (dir, songs) = (
        temp_dir("recovery-kept-undo"),
        temp_dir("recovery-kept-undo-songs"),
    );
    let (_, changed, _) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    on_disk(&dir, &discard(m));
    on_disk(&dir, &answer(m, SongAnswer::Keep));
    at(
        m,
        70_000_000,
        Input::Command(Command::Song(SongCommand::Undo)),
    );
    assert_eq!(song(m), changed);
    let effects = tick(m, 70_000_000 + QUIET_US);
    assert_eq!(writes(&effects), [(140.0, RecoveryCause::Sudden, false)]);
    on_disk(&dir, &effects);
    assert_eq!(files_in(&dir), [KEPT, FILE]);
    let (again, _) = start_from(&dir);
    assert_eq!(song(&again), changed);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn the_pc_ending_writes_beside_the_kept_file_or_leaves_it_alone() {
    let (dir, songs) = (
        temp_dir("recovery-kept-ending"),
        temp_dir("recovery-kept-ending-songs"),
    );
    saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    on_disk(&dir, &discard(m));
    on_disk(&dir, &answer(m, SongAnswer::Keep));
    let effects = at(m, 1_000_000, Input::PcEnding);
    assert!(writes(&effects).is_empty(), "nothing changed since");
    assert!(effects.contains(&Effect::EndingReady));
    on_disk(&dir, &effects);
    assert_eq!(files_in(&dir), [KEPT]);

    set_tempo(m, 2_000_000, 90.0);
    let effects = at(m, 2_000_001, Input::PcEnding);
    assert_eq!(writes(&effects), [(90.0, RecoveryCause::PcEnding, true)]);
    on_disk(&dir, &effects);
    assert_eq!((tempo_in(&dir, FILE), tempo_in(&dir, KEPT)), (90.0, 140.0));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn a_recording_left_with_only_the_kept_file_comes_back_first() {
    let (dir, songs) = (
        temp_dir("recovery-kept-voice-left"),
        temp_dir("recovery-kept-voice-left-songs"),
    );
    let (_, changed, _) = saved_then_changed(&dir, &songs);
    let (mut m, _) = start_from(&dir);
    on_disk(&dir, &discard(&mut m));
    // A recording over the song as saved was going on when meloet ended.
    left_recording(&dir, 48_000);

    let (mut again, effects) = start_from(&dir);
    let again = &mut again;
    assert!(matches!(
        recovery_view(again),
        Some(RecoveryView::Recovered {
            vocals: Some(meloet_protocol::KeptVocals { count: 1, .. }),
            ..
        })
    ));
    assert_eq!(again.play.song().doc.audio.len(), 1);
    assert!(
        dir.join(KEPT).exists(),
        "the kept file is not the newer one"
    );
    on_disk(&dir, &effects);
    assert_eq!(tempo_in(&dir, KEPT), 140.0);
    assert!(dir.join(FILE).exists(), "the voice is written at once");

    // The kept one waits behind it.
    on_disk(&dir, &discard(again));
    assert_eq!(asked(again), None);
    assert_eq!(song(again), changed);
    assert_eq!(recovery_view(again), kept_hint());
    assert_eq!(tempo_in(&dir, FILE), 140.0);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn a_kept_file_of_another_song_comes_back_as_that_song() {
    let (dir, songs) = (
        temp_dir("recovery-kept-other"),
        temp_dir("recovery-kept-other-songs"),
    );
    saved_then_changed(&dir, &songs);
    // No order of events leaves this; a remove that failed could.
    let mut other = new_song_without_pack();
    other.doc.name = "べつの曲".into();
    let bytes = recovery::encode(&other, None, cause_file(RecoveryCause::Sudden), 7);
    fs::write(dir.join(KEPT), bytes).unwrap();

    let (mut m, _) = start_from(&dir);
    let m = &mut m;
    assert_eq!(tempo(m), 140.0);
    on_disk(&dir, &discard(m));
    assert_eq!(song(m).doc.name, "べつの曲");
    assert_eq!(m.song_path(), None);
    assert_eq!(file(m), SongFile::Changed);
    assert!(matches!(
        recovery_view(m),
        Some(RecoveryView::Recovered {
            written_ms: 7,
            song: None,
            ..
        })
    ));
    discard(m);
    assert_eq!(file(m), SongFile::NeverSaved);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

#[test]
fn the_pc_ending_after_dont_save_writes_nothing() {
    let m = &mut ready();
    set_tempo(m, 1_000_000, 100.0);
    at(m, 1_100_000, Input::CloseRequested);
    let effects = answer(m, SongAnswer::DontSave);
    assert!(effects.contains(&Effect::Exit));
    assert_eq!(removes(&effects), 1);
    let effects = at(m, 1_200_000, Input::PcEnding);
    assert_eq!(writes(&effects), []);
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::EndingReady))
            .count(),
        1,
        "the PC is not kept waiting"
    );
}

/// The tempos in the recovery file and in the kept one; `None` for one that is not there.
fn tempos(dir: &Path) -> (Option<f64>, Option<f64>) {
    (tempo_if_there(dir, FILE), tempo_if_there(dir, KEPT))
}

/// The same orders through the core thread and its own writer thread.
#[test]
fn the_core_keeps_the_dropped_changes_beside_what_is_written_after() {
    use crate::service::{Core, CoreOptions};
    use meloet_testkit::wait_until;
    use std::time::Duration;
    let (dir, songs) = (temp_dir("recovery-core"), temp_dir("recovery-core-songs"));
    saved_then_changed(&dir, &songs);
    let start = || {
        Core::start(CoreOptions {
            state_dir: Some(dir.clone()),
            ..CoreOptions::offline()
        })
    };
    let limit = Duration::from_secs(20);
    let dialog = |core: &Core| core.snapshot().state.workspace.song_dialog.map(|d| d.id);
    let hint = |core: &Core| core.snapshot().state.workspace.recovery;

    let core = start();
    wait_until("the song brought back", limit, || {
        hint(&core) == kept_hint()
    });
    core.send(Command::Song(SongCommand::DiscardRecovered));
    wait_until("the file set aside", limit, || files_in(&dir) == [KEPT]);
    wait_until("the question", limit, || dialog(&core).is_some());
    core.send(Command::Song(SongCommand::AnswerSongDialog {
        dialog: dialog(&core).unwrap(),
        answer: SongAnswer::Keep,
    }));
    core.send(Command::Timeline(TimelineCommand::SetTempo { bpm: 90.0 }));
    wait_until("the change written", limit, || {
        files_in(&dir) == [KEPT, FILE]
    });
    assert_eq!(tempos(&dir), (Some(90.0), Some(140.0)));
    core.stop();

    let core = start();
    wait_until("the newer one brought back", limit, || {
        matches!(hint(&core), Some(RecoveryView::Recovered { takes: 1, .. }))
    });
    core.send(Command::Song(SongCommand::DiscardRecovered));
    wait_until("the kept one brought back", limit, || {
        hint(&core) == kept_hint()
    });
    wait_until("the files changed places", limit, || {
        files_in(&dir) == [KEPT, FILE] && tempos(&dir) == (Some(140.0), Some(90.0))
    });
    assert_eq!(dialog(&core), None);
    core.send(Command::Song(SongCommand::DiscardRecovered));
    wait_until("the question", limit, || dialog(&core).is_some());
    wait_until("the file set aside", limit, || files_in(&dir) == [KEPT]);
    assert_eq!(tempos(&dir), (None, Some(140.0)));
    core.send(Command::Song(SongCommand::AnswerSongDialog {
        dialog: dialog(&core).unwrap(),
        answer: SongAnswer::Delete,
    }));
    wait_until("the kept file removed", limit, || files_in(&dir).is_empty());
    core.stop();
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}

/// A recovery file that does not read beside a kept one, through the core thread: closing
/// the hint brings the kept one back.
#[test]
fn the_core_brings_the_kept_one_back_when_the_unreadable_hint_is_closed() {
    use crate::service::{Core, CoreOptions};
    use meloet_testkit::wait_until;
    use std::time::Duration;
    let (dir, songs) = (
        temp_dir("recovery-core-broken"),
        temp_dir("recovery-core-broken-songs"),
    );
    saved_then_changed(&dir, &songs);
    kept_then_changed(&dir, SongAnswer::Keep);
    fs::write(dir.join(FILE), b"{\"format\":").unwrap();
    let limit = Duration::from_secs(20);
    let core = Core::start(CoreOptions {
        state_dir: Some(dir.clone()),
        ..CoreOptions::offline()
    });
    let hint = |core: &Core| core.snapshot().state.workspace.recovery;
    wait_until("the unreadable hint", limit, || {
        matches!(hint(&core), Some(RecoveryView::Unreadable { .. }))
    });
    assert_eq!(files_but_unreadable(&dir), [KEPT]);
    core.send(Command::Workspace(WorkspaceCommand::DismissHint));
    wait_until("the kept one brought back", limit, || {
        hint(&core) == kept_hint()
    });
    wait_until("the kept one is the recovery file", limit, || {
        files_but_unreadable(&dir) == [FILE]
    });
    assert_eq!(tempos(&dir), (Some(140.0), None));
    core.stop();
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(songs));
}
