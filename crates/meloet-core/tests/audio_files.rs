//! Audio files through the whole core (docs/architecture.md 22-4, 22-18 A2): brought in
//! from the PC's window, kept in the work place, moved into the song's folder by a save,
//! copied by a save under another name, found again when the song is opened, missing when
//! the file is gone, looked for, and taken out. No device: nothing sounds here.
//!
//! The mp3, ogg and flac files are in `tests/fixtures` (`make.sh` there says how they were
//! made); the wav is written here.

mod plughost;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meloet_core::{Core, CoreOptions, ShellRequest};
use meloet_protocol::{
    AppState, ArrangeCommand, AudioClipState, AudioCommand, ClipView, Command, MissingRef, Peaks,
    SelectMode, SelectedParams, SongAnswer, SongCommand, SongFile, StatusMessage, TracksCommand,
};

use meloet_testkit::temp_dir;
use plughost::wait_for;

const PATIENCE: Duration = Duration::from_secs(60);
const AUDIO: &str = "音";

/// What the PC's windows answer next.
#[derive(Default)]
struct Windows {
    audio: Vec<PathBuf>,
    song: Option<PathBuf>,
    save_as: Option<PathBuf>,
}

type Pick = Arc<Mutex<Windows>>;

fn start(root: &Path) -> (Arc<Core>, Pick) {
    let core = Arc::new(Core::start(CoreOptions {
        config_dir: Some(root.join("config")),
        songs_dir: Some(root.join("songs")),
        state_dir: Some(root.join("state")),
        cache_dir: Some(root.join("cache")),
        ..CoreOptions::offline()
    }));
    let pick = Pick::default();
    let (weak, answer) = (Arc::downgrade(&core), pick.clone());
    core.set_shell(Box::new(move |request| {
        let Some(core) = weak.upgrade() else {
            return;
        };
        let mut windows = answer.lock().unwrap();
        match request {
            ShellRequest::PickAudio { .. } => core.audio_picked(std::mem::take(&mut windows.audio)),
            ShellRequest::PickSongFile { .. } => core.song_file_picked(windows.song.take()),
            // Save pressed with what the window filled in, unless a place is given.
            ShellRequest::PickSaveAs { folder, name } => {
                let pressed = folder.map(|folder| folder.join(name));
                core.save_as_picked(windows.save_as.take().or(pressed))
            }
            _ => {}
        }
    }));
    (core, pick)
}

fn state_when(core: &Core, what: &str, done: impl Fn(&AppState) -> bool) -> AppState {
    wait_for(PATIENCE, || Some(core.snapshot().state).filter(|s| done(s))).unwrap_or_else(|| {
        let state = core.snapshot().state;
        panic!("{what}: {:#?} {:#?}", state.status, state.song.tracks)
    })
}

fn clips(state: &AppState) -> Vec<ClipView> {
    (state.song.tracks.iter())
        .flat_map(|t| t.clips.iter().cloned())
        .collect()
}

fn states(state: &AppState) -> Vec<(String, AudioClipState)> {
    (clips(state).iter())
        .filter_map(|c| c.audio.as_ref().map(|a| (a.file.clone(), a.state)))
        .collect()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// One second at 44100 Hz, 16 bits, mono: a 441 Hz sine.
fn write_wav(path: &Path) {
    meloet_testkit::write_wav(path, 44_100, 1, 16, 44_100, |i, _| {
        (std::f32::consts::TAU * 441.0 * i as f32 / 44_100.0).sin() * 0.5
    });
}

/// 「音のファイルを入れる…」 with these files chosen; waits for their clips.
fn import(core: &Core, pick: &Pick, files: Vec<PathBuf>, count: usize) -> AppState {
    let before = clips(&core.snapshot().state).len();

    pick.lock().unwrap().audio = files;
    core.send(Command::Audio(AudioCommand::ImportAudio { track: None }));
    state_when(core, "the files are in the song", |s| {
        clips(s).len() == before + count
    })
}

fn save(core: &Core) -> AppState {
    core.send(Command::Song(SongCommand::SaveSong));
    state_when(core, "the song is saved", |s| {
        s.song.file == SongFile::Saved
    })
}

fn open(core: &Core, pick: &Pick, song: &Path) -> AppState {
    pick.lock().unwrap().song = Some(song.to_owned());
    let serial = core.snapshot().state.song.serial;
    core.send(Command::Song(SongCommand::OpenSong));
    state_when(core, "the song is open", |s| s.song.serial != serial)
}

#[test]
fn audio_goes_from_the_work_place_into_the_song_folder_and_comes_back() {
    let root = temp_dir("audio-files");
    let work = root.join("state/work").join(AUDIO);
    let from = root.join("from");
    std::fs::create_dir_all(&from).unwrap();
    let wav = from.join("ドラム.wav");
    write_wav(&wav);
    // A file nothing names, left in the work place by a run before: gone at the start.
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("古い.wav"), b"old").unwrap();

    let (core, pick) = start(&root);
    wait_for(PATIENCE, || names(&work).is_empty().then_some(()))
        .expect("the work place is emptied");

    // Brought in: copied into the work place as they are, one step, in a row on a new
    // vocal track from the play line.
    let state = import(
        &core,
        &pick,
        vec![wav.clone(), fixture("click.mp3"), from.join("ない.wav")],
        2,
    );
    assert_eq!(names(&work), ["click.mp3", "ドラム.wav"]);
    assert_eq!(
        std::fs::read(work.join("ドラム.wav")).unwrap(),
        std::fs::read(&wav).unwrap()
    );
    assert!(matches!(
        &state.status.message,
        Some(StatusMessage::AudioImported { file, count: 2, skipped: 1, tick: 0, .. }) if file == "click.mp3"
    ));
    assert_eq!(state.history.current, 1);
    let all = clips(&state);
    assert_eq!(
        (all[0].name.as_str(), all[1].name.as_str()),
        ("click", "ドラム")
    );
    assert_eq!(all[1].start, all[0].end);
    let (mp3, drum) = (all[0].audio.clone().unwrap(), all[1].audio.clone().unwrap());
    assert_eq!(
        (mp3.frames, mp3.sample_rate, mp3.bits, mp3.channels),
        (44_100, 44_100, None, 2)
    );
    assert_eq!(
        (drum.frames, drum.sample_rate, drum.bits, drum.channels),
        (44_100, 44_100, Some(16), 1)
    );
    // Their peaks are made: 173 of the finest level for a second at 44.1 kHz.
    for audio in [mp3.audio, drum.audio] {
        let peaks = wait_for(PATIENCE, || {
            let bytes = core.peaks(audio, 0, 0, 1_000)?;
            Some(Peaks::decode(&bytes).unwrap()).filter(|p| !p.growing)
        })
        .expect("the peaks are made");
        assert_eq!((peaks.total, peaks.count()), (173, 173));
    }
    assert_eq!(names(&root.join("cache/peaks")).len(), 2);

    // One more file, and its step undone: only the history names it from now on.
    import(&core, &pick, vec![fixture("click.flac")], 1);
    assert_eq!(names(&work), ["click.flac", "click.mp3", "ドラム.wav"]);
    core.send(Command::Song(SongCommand::Undo));
    state_when(&core, "the import is undone", |s| clips(s).len() == 2);

    // The first save: what the song names moves into the song's folder, the rest stays.
    let state = save(&core);
    let song_dir = root.join("songs/はじめての曲");
    assert_eq!(names(&song_dir), ["はじめての曲.meloet", AUDIO]);
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "ドラム.wav"]);
    assert_eq!(names(&work), ["click.flac"]);
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );
    // Done again after the save: the clip is back and its file is still found.
    core.send(Command::Song(SongCommand::Redo));
    let state = state_when(&core, "the clip is back", |s| clips(s).len() == 3);
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );

    // A save under another name: what the folder has is copied, what is new is moved; the
    // folder before is as it was.
    pick.lock().unwrap().save_as = Some(root.join("elsewhere/別の曲"));
    core.send(Command::Song(SongCommand::SaveSongAs));
    let state = state_when(&core, "the song is saved under another name", |s| {
        s.song.name == "別の曲" && s.song.file == SongFile::Saved
    });
    let copy_dir = root.join("elsewhere/別の曲");
    assert_eq!(names(&copy_dir), ["別の曲.meloet", AUDIO]);
    assert_eq!(
        names(&copy_dir.join(AUDIO)),
        ["click.flac", "click.mp3", "ドラム.wav"]
    );
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "ドラム.wav"]);
    assert!(names(&work).is_empty());
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );

    // A new song without saving: what was brought in for the old one is nobody's.
    import(&core, &pick, vec![fixture("click.ogg")], 1);
    assert_eq!(names(&work), ["click.ogg"]);
    core.send(Command::Song(SongCommand::NewSong));
    let asked = state_when(&core, "the song asks before it goes", |s| {
        s.workspace.song_dialog.is_some()
    });
    core.send(Command::Song(SongCommand::AnswerSongDialog {
        dialog: asked.workspace.song_dialog.unwrap().id,
        answer: SongAnswer::DontSave,
    }));
    state_when(&core, "the new song is there", |s| s.song.tracks.len() == 1);
    wait_for(PATIENCE, || names(&work).is_empty().then_some(()))
        .expect("the work place is emptied");
    assert_eq!(names(&copy_dir.join(AUDIO)).len(), 3);
    core.stop();
    drop(core);

    // Another run: the song is opened from its folder, and every file is found there.
    let (core, pick) = start(&root);
    let song = song_dir.join("はじめての曲.meloet");
    let state = open(&core, &pick, &song);
    assert_eq!(
        states(&state),
        [
            ("click.mp3".to_owned(), AudioClipState::Ready),
            ("ドラム.wav".to_owned(), AudioClipState::Ready)
        ]
    );
    assert!(!matches!(
        state.status.message,
        Some(StatusMessage::AudioMissing { .. })
    ));

    // A file is gone from the folder: said when the song is opened, and its clip is silent.
    std::fs::remove_file(song_dir.join(AUDIO).join("click.mp3")).unwrap();
    open(&core, &pick, &copy_dir.join("別の曲.meloet"));
    open(&core, &pick, &song);
    let state = state_when(&core, "the missing file is said", |s| {
        s.status.message == Some(StatusMessage::AudioMissing { count: 1 })
    });
    assert_eq!(
        states(&state),
        [
            ("click.mp3".to_owned(), AudioClipState::Missing),
            ("ドラム.wav".to_owned(), AudioClipState::Ready)
        ]
    );
    let missing = clips(&state)[0].clone();
    let audio = missing.audio.as_ref().unwrap().audio;
    core.send(Command::Arrange(ArrangeCommand::SelectClips {
        clips: vec![missing.id],
        mode: SelectMode::Replace,
    }));
    let state = state_when(&core, "the panel shows the clip", |s| {
        s.params.selected.is_some()
    });
    let Some(SelectedParams::Clip(selected)) = state.params.selected else {
        panic!("not the clip");
    };
    let notice = selected.missing.expect("the notice of the missing file");
    assert_eq!(
        (notice.audio, notice.file.as_str(), notice.was_at.as_deref()),
        (audio, "click.mp3", Some("はじめての曲/音/click.mp3"))
    );

    // 「さがす…」 with a file that is not that audio, then with the one that is.
    pick.lock().unwrap().audio = vec![wav.clone()];
    core.send(Command::Audio(AudioCommand::FindAudio { audio }));
    state_when(&core, "the wrong file is said", |s| {
        matches!(&s.status.message, Some(StatusMessage::AudioFoundMismatch))
    });
    pick.lock().unwrap().audio = vec![copy_dir.join(AUDIO).join("click.mp3")];
    core.send(Command::Audio(AudioCommand::FindAudio { audio }));
    let state = state_when(&core, "the file is found", |s| {
        states(s)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    });
    assert_eq!(
        state.status.message,
        Some(StatusMessage::AudioFound {
            file: "click.mp3".into(),
            clips: 1
        })
    );
    // Not a step, and the song is as its file has it; the file waits in the work place
    // for the next save.
    assert_eq!((state.history.total, state.song.file), (0, SongFile::Saved));
    assert_eq!(names(&work), ["click.mp3"]);
    assert_eq!(names(&song_dir.join(AUDIO)), ["ドラム.wav"]);

    // 「曲から外す」 for the other file once it is gone: its clip goes, as one step.
    std::fs::remove_file(song_dir.join(AUDIO).join("ドラム.wav")).unwrap();
    open(&core, &pick, &copy_dir.join("別の曲.meloet"));
    // (Opening another song emptied the work place: the found file was never saved.)
    open(&core, &pick, &song);
    let state = state_when(&core, "both are missing", |s| {
        s.status.message == Some(StatusMessage::AudioMissing { count: 2 })
    });
    let drum = clips(&state)[1].audio.as_ref().unwrap().audio;
    core.send(Command::Tracks(TracksCommand::RemoveMissing {
        missing: MissingRef::Audio { audio: drum },
    }));
    let state = state_when(&core, "the clip is taken out", |s| clips(s).len() == 1);
    assert_eq!(
        (state.history.total, state.song.file),
        (1, SongFile::Changed)
    );
    core.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn audio_in_the_work_place_is_there_again_after_meloet_ended_without_a_word() {
    let root = temp_dir("audio-recover");
    let work = root.join("state/work").join(AUDIO);
    let (core, pick) = start(&root);
    import(&core, &pick, vec![fixture("click.ogg")], 1);
    // The recovery file is written 2 seconds after the change.
    wait_for(PATIENCE, || {
        root.join("state/recovery.json").is_file().then_some(())
    })
    .expect("the recovery file is written");
    // Ended without closing: neither the recovery file nor the work place is emptied.
    core.stop();
    drop(core);
    assert_eq!(names(&work), ["click.ogg"]);

    let (core, _pick) = start(&root);
    let state = state_when(&core, "the song is brought back", |s| !clips(s).is_empty());
    assert_eq!(names(&work), ["click.ogg"]);
    assert_eq!(
        states(&state),
        [("click.ogg".to_owned(), AudioClipState::Ready)]
    );
    core.stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// Selects the clip that plays `file` and deletes it.
fn delete_clip_of(core: &Core, file: &str) -> AppState {
    let state = core.snapshot().state;
    let before = clips(&state).len();
    let clip = (clips(&state).into_iter())
        .find(|c| c.audio.as_ref().is_some_and(|a| a.file == file))
        .expect("a clip plays the file");
    core.send(Command::Arrange(ArrangeCommand::SelectClips {
        clips: vec![clip.id],
        mode: SelectMode::Replace,
    }));
    core.send(Command::Arrange(ArrangeCommand::DeleteSelected));
    state_when(core, "the clip is deleted", |s| {
        clips(s).len() == before - 1
    })
}

/// The names of the audio table the song's file has.
fn table_of(song: &Path) -> Vec<String> {
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(song).unwrap()).unwrap();
    (file["song"]["audio"].as_array().unwrap().iter())
        .map(|a| a["file"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_audio_of_a_deleted_clip_stays_out_of_the_song_folder() {
    let root = temp_dir("audio-unused");
    let work = root.join("state/work").join(AUDIO);
    let (core, pick) = start(&root);
    import(
        &core,
        &pick,
        vec![fixture("click.mp3"), fixture("click.ogg")],
        2,
    );
    delete_clip_of(&core, "click.ogg");

    // Saved: only what a clip plays is named by the song's file and moved into its folder.
    save(&core);
    let song_dir = root.join("songs/はじめての曲");
    let song = song_dir.join("はじめての曲.meloet");
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3"]);
    assert_eq!(names(&work), ["click.ogg"]);
    assert_eq!(table_of(&song), ["click.mp3"]);

    // Undone after the save: the clip is back, and its file is found in the work place.
    core.send(Command::Song(SongCommand::Undo));
    let state = state_when(&core, "the clip is back", |s| clips(s).len() == 2);
    assert_eq!(
        states(&state),
        [
            ("click.mp3".to_owned(), AudioClipState::Ready),
            ("click.ogg".to_owned(), AudioClipState::Ready)
        ]
    );
    // The next save moves it.
    save(&core);
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "click.ogg"]);
    assert!(names(&work).is_empty());
    assert_eq!(table_of(&song), ["click.mp3", "click.ogg"]);

    // Deleted again and saved: the file's table lets go of it; the folder keeps the file.
    delete_clip_of(&core, "click.ogg");
    save(&core);
    assert_eq!(table_of(&song), ["click.mp3"]);
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "click.ogg"]);
    // And an undo still finds it there.
    core.send(Command::Song(SongCommand::Undo));
    let state = state_when(&core, "the clip is back again", |s| clips(s).len() == 2);
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );
    core.send(Command::Song(SongCommand::Redo));
    state_when(&core, "the clip is deleted again", |s| clips(s).len() == 1);

    // A file that was never in the folder, its clip deleted, the song saved and let go of:
    // the work place is emptied, and the folder is as it was.
    import(&core, &pick, vec![fixture("click.flac")], 1);
    delete_clip_of(&core, "click.flac");
    save(&core);
    assert_eq!(names(&work), ["click.flac"]);
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "click.ogg"]);
    core.send(Command::Song(SongCommand::NewSong));
    state_when(&core, "the new song is there", |s| s.song.tracks.len() == 1);
    wait_for(PATIENCE, || names(&work).is_empty().then_some(()))
        .expect("the work place is emptied");
    assert_eq!(names(&song_dir.join(AUDIO)), ["click.mp3", "click.ogg"]);

    // Opened again: one clip, nothing missing.
    let state = open(&core, &pick, &song);
    assert_eq!(
        states(&state),
        [("click.mp3".to_owned(), AudioClipState::Ready)]
    );
    core.stop();
    let _ = std::fs::remove_dir_all(&root);
}

/// A mono wav of 4800 frames at 48 kHz with a `WAVE_FORMAT_EXTENSIBLE` head: `valid` bits
/// of sound at the top of `container`-bit samples.
fn write_extensible_wav(path: &Path, valid: u16, container: u16) {
    let block = container / 8;
    let mut fmt = Vec::new();
    fmt.extend(0xFFFEu16.to_le_bytes());
    fmt.extend(1u16.to_le_bytes());
    fmt.extend(48_000u32.to_le_bytes());
    fmt.extend((48_000 * u32::from(block)).to_le_bytes());
    fmt.extend(block.to_le_bytes());
    fmt.extend(container.to_le_bytes());
    fmt.extend(22u16.to_le_bytes());
    fmt.extend(valid.to_le_bytes());
    fmt.extend(4u32.to_le_bytes());
    // The sub-format: plain integers.
    fmt.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]);
    let mut data: Vec<u8> = Vec::new();
    for i in 0..4_800u32 {
        let s = (std::f64::consts::TAU * 441.0 * f64::from(i) / 48_000.0).sin() * 0.5;
        let n = (s * f64::from(1u32 << (valid - 1))) as i64;
        data.extend(&(n << (container - valid)).to_le_bytes()[..usize::from(block)]);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((4 + 8 + fmt.len() as u32 + 8 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend((fmt.len() as u32).to_le_bytes());
    out.extend(fmt);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    std::fs::write(path, out).unwrap();
}

/// The file names of the song's audio clips, with their bits.
fn bits_of(state: &AppState) -> Vec<(String, Option<u8>)> {
    (clips(state).iter())
        .filter_map(|c| c.audio.as_ref().map(|a| (a.file.clone(), a.bits)))
        .collect()
}

/// A wav whose extensible head says fewer bits than the song file has a word for (20 in 24,
/// 12 in 16) is kept with its container's bits, and the song opens again. A song file that
/// holds such a number already opens too, and is saved with the container's bits.
#[test]
fn a_wav_of_20_bits_in_24_or_12_in_16_leaves_a_song_that_opens_again() {
    let root = temp_dir("audio-odd-bits");
    let from = root.join("from");
    std::fs::create_dir_all(&from).unwrap();
    let (twenty, twelve) = (from.join("20.wav"), from.join("12.wav"));
    write_extensible_wav(&twenty, 20, 24);
    write_extensible_wav(&twelve, 12, 16);
    let (core, pick) = start(&root);
    let state = import(&core, &pick, vec![twenty, twelve], 2);
    let kept = vec![
        ("12.wav".to_owned(), Some(16)),
        ("20.wav".to_owned(), Some(24)),
    ];
    let sorted = |mut all: Vec<(String, Option<u8>)>| {
        all.sort();
        all
    };
    assert_eq!(sorted(bits_of(&state)), kept);
    save(&core);
    core.stop();
    drop(core);

    let song = root.join("songs/はじめての曲/はじめての曲.meloet");
    let file_bits = |song: &Path| {
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(song).unwrap()).unwrap();
        let mut all: Vec<(String, u64)> = (file["song"]["audio"].as_array().unwrap().iter())
            .map(|a| {
                (
                    a["file"].as_str().unwrap().to_owned(),
                    a["bits"].as_u64().unwrap(),
                )
            })
            .collect();
        all.sort();
        all
    };
    let in_file = vec![("12.wav".to_owned(), 16), ("20.wav".to_owned(), 24)];
    assert_eq!(file_bits(&song), in_file);
    let (core, pick) = start(&root);
    let state = open(&core, &pick, &song);
    assert_eq!(sorted(bits_of(&state)), kept);
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );

    // The numbers the extensible heads said, as a song file may hold them.
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&song).unwrap()).unwrap();
    for audio in file["song"]["audio"].as_array_mut().unwrap() {
        let valid = if audio["file"] == "20.wav" { 20 } else { 12 };
        audio["bits"] = serde_json::json!(valid);
    }
    std::fs::write(&song, serde_json::to_vec(&file).unwrap()).unwrap();
    let state = open(&core, &pick, &song);
    assert_eq!(sorted(bits_of(&state)), kept);
    assert!(
        states(&state)
            .iter()
            .all(|(_, state)| *state == AudioClipState::Ready)
    );
    // Saved again, with the container's bits, which every meloet reads.
    let track = state.song.tracks[0].id;
    let name = "ギター".to_owned();
    core.send(Command::Tracks(TracksCommand::RenameTrack { track, name }));
    state_when(&core, "the song has changed", |s| {
        s.song.file != SongFile::Saved
    });
    save(&core);
    assert_eq!(file_bits(&song), in_file);
    core.stop();
    let _ = std::fs::remove_dir_all(&root);
}
