//! 「フリーズ」 (docs/architecture.md 27-11) through the whole core: the export's
//! job renders the track's sound, the thread that reads audio files in takes the file, the
//! song keeps it; a save puts it into the song's folder, the song opens frozen with it, and
//! thawed when the file is gone. No device: nothing sounds here.

mod plughost;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meloet_core::{Core, CoreOptions, ShellRequest};
use meloet_protocol::{
    AppState, ArrangeCommand, Command, FreezeState, SongCommand, SongFile, StatusMessage, StepName,
    TracksCommand,
};

use meloet_testkit::temp_dir;
use plughost::wait_for;

const PATIENCE: Duration = Duration::from_secs(60);
const AUDIO: &str = "音";

type Pick = Arc<Mutex<Option<PathBuf>>>;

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
        match request {
            ShellRequest::PickSongFile { .. } => {
                core.song_file_picked(answer.lock().unwrap().take())
            }
            ShellRequest::PickSaveAs { folder, name } => {
                core.save_as_picked(folder.map(|folder| folder.join(name)))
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

fn freeze_of(state: &AppState) -> FreezeState {
    state.song.tracks[0].freeze.expect("a keys track").state
}

fn open(core: &Core, pick: &Pick, song: &Path) -> AppState {
    *pick.lock().unwrap() = Some(song.to_owned());
    let serial = core.snapshot().state.song.serial;
    core.send(Command::Song(SongCommand::OpenSong));
    state_when(core, "the song is open", |s| s.song.serial != serial)
}

#[test]
fn a_track_is_frozen_saved_opened_frozen_and_thawed_when_its_baked_file_is_gone() {
    let root = temp_dir("freeze-core");
    let work = root.join("state/work").join(AUDIO);
    let (core, pick) = start(&root);
    core.send(Command::Arrange(ArrangeCommand::CreateClip {
        track: 1,
        tick: 0,
    }));
    core.send(Command::Tracks(TracksCommand::SetFrozen {
        track: 1,
        on: true,
    }));
    let state = state_when(&core, "the baked sound took over", |s| {
        freeze_of(s) == FreezeState::Frozen
    });
    // One step, and one file in the work place: 32-bit float, at the engine's rate.
    assert_eq!(state.history.current, 2);
    let baked = names(&work);
    assert_eq!(baked.len(), 1, "{baked:?}");
    assert!(baked[0].contains("（フリーズ）"), "{baked:?}");
    let bytes = std::fs::read(work.join(&baked[0])).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    // Format tag 3: IEEE float.
    assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 3);
    assert_eq!(state.song.tracks.len(), 1, "no track is added");

    // Thawed and frozen again: the same baked sound, nothing is rendered a second time.
    core.send(Command::Song(SongCommand::Undo));
    state_when(&core, "thawed", |s| freeze_of(s) == FreezeState::Off);
    core.send(Command::Song(SongCommand::Redo));
    state_when(&core, "frozen again", |s| {
        freeze_of(s) == FreezeState::Frozen
    });
    assert_eq!(names(&work), baked);

    // A save puts the file into the song's folder; the song opens frozen, with no new file.
    core.send(Command::Song(SongCommand::SaveSong));
    state_when(&core, "saved", |s| s.song.file == SongFile::Saved);
    assert!(names(&work).is_empty(), "moved out of the work place");
    let songs = root.join("songs");
    let folder = songs.join(&names(&songs)[0]);
    let song = (names(&folder).into_iter())
        .find(|n| n.ends_with(".meloet"))
        .map(|n| folder.join(n))
        .expect("the song's file");
    assert_eq!(names(&folder.join(AUDIO)), baked);
    core.send(Command::Song(SongCommand::NewSong));
    state_when(&core, "a new song", |s| s.song.file != SongFile::Saved);
    let state = open(&core, &pick, &song);
    assert_eq!(freeze_of(&state), FreezeState::Frozen);
    std::thread::sleep(Duration::from_millis(300));
    assert!(names(&work).is_empty(), "nothing is baked again");
    assert_eq!(freeze_of(&core.snapshot().state), FreezeState::Frozen);

    // Without its file the track opens thawed, and that is said.
    core.send(Command::Song(SongCommand::NewSong));
    state_when(&core, "a new song", |s| s.song.file != SongFile::Saved);
    std::fs::remove_file(folder.join(AUDIO).join(&baked[0])).unwrap();
    open(&core, &pick, &song);
    let state = state_when(&core, "thawed for the lost file", |s| {
        freeze_of(s) == FreezeState::Off
    });
    assert_eq!(
        state.status.message,
        Some(StatusMessage::FrozenLost { count: 1 })
    );
    // As a step the person sees, and can take back.
    assert_eq!(state.history.current, 1);
    let rows = core.history_rows(1, 1);
    assert_eq!(rows[0].name, StepName::Unfreeze);
    core.stop();
    let _ = std::fs::remove_dir_all(root);
}
