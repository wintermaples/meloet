//! SFZ files through the whole core: added from the PC's window, copied into
//! meloet's folder with their samples, tried, put on a track, and found again after a start.

mod plughost;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meloet_core::{Core, CoreOptions, ShellRequest};
use meloet_protocol::{
    AppState, Command, ShelfCommand, ShelfMode, SoundRef, SoundView, StatusMessage,
};

use meloet_testkit::temp_dir;
use plughost::wait_for;

const PATIENCE: Duration = Duration::from_secs(60);

type Pick = Arc<Mutex<Option<PathBuf>>>;

fn start(root: &Path) -> (Arc<Core>, Pick) {
    let core = Arc::new(Core::start(CoreOptions {
        config_dir: Some(root.join("config")),
        songs_dir: Some(root.join("songs")),
        sf2_dir: Some(root.join("sf2")),
        ..CoreOptions::offline()
    }));
    let pick = Pick::default();
    let (weak, answer) = (Arc::downgrade(&core), pick.clone());
    core.set_shell(Box::new(move |request| {
        let Some(core) = weak.upgrade() else {
            return;
        };
        if let ShellRequest::PickSfz { .. } = request {
            core.sfz_picked(answer.lock().unwrap().clone());
        }
    }));
    (core, pick)
}

fn state_when(core: &Core, what: &str, done: impl Fn(&AppState) -> bool) -> AppState {
    wait_for(PATIENCE, || Some(core.snapshot().state).filter(|s| done(s))).unwrap_or_else(|| {
        let state = core.snapshot().state;
        panic!("{what}: {:#?} {:#?}", state.status, state.library.sfz)
    })
}

/// A mono 16-bit WAV file of a tone.
fn tone(path: &Path, hz: f32) {
    let frames = 4_800usize;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + frames as u32 * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend(96_000u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((frames as u32 * 2).to_le_bytes());
    for i in 0..frames {
        let x = 0.4 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin();
        bytes.extend(((x * 32767.0) as i16).to_le_bytes());
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn an_sfz_file_is_copied_in_put_on_a_track_and_found_after_a_start() {
    let root = temp_dir("sfz-add");
    tone(&root.join("in/Kit/samples/kick.wav"), 60.0);
    tone(&root.join("in/Kit/samples/snare.wav"), 200.0);
    let source = root.join("in/Kit/Room Kit.sfz");
    std::fs::write(
        &source,
        "<group> pitch_keytrack=0 loop_mode=one_shot\n\
         <region> key=36 sample=samples\\kick.wav\n<region> key=38 sample=samples\\snare.wav\n\
         <effect> type=reverb",
    )
    .unwrap();

    let (core, pick) = start(&root);
    assert!(core.snapshot().state.library.sfz.is_empty());
    *pick.lock().unwrap() = Some(source.clone());
    core.send(Command::Shelf(ShelfCommand::AddSfz));
    let state = state_when(&core, "added", |s| s.library.sfz.len() == 1);
    assert_eq!(
        state.status.message,
        Some(StatusMessage::SfzAdded {
            file: "Room Kit.sfz".into(),
            regions: 2,
            skipped: 1
        })
    );
    let listed = &state.library.sfz[0];
    assert!(listed.kit);
    assert_eq!(listed.skipped, ["<effect>"]);
    // meloet has its own copy: the files the person picked may go.
    assert!(root.join("sf2/sfz/Room Kit.sfz/samples/kick.wav").is_file());
    std::fs::remove_dir_all(root.join("in")).unwrap();

    let sound = SoundRef::Sfz {
        file: "Room Kit.sfz".into(),
    };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(sound.clone()),
    }));
    state_when(&core, "read", |s| {
        s.shelf.selected_sound.as_ref() == Some(&sound) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let state = state_when(&core, "on a track", |s| s.song.tracks.len() == 2);
    let track = &state.song.tracks[1];
    assert_eq!(track.name, "Room Kit");
    assert!(matches!(&track.sound, SoundView::Sfz { kit: true, .. }));
    assert_eq!(track.stand_in, None);
    assert_eq!(track.drum_keys, Some(vec![38, 36]));
    drop(core);

    let (core, _) = start(&root);
    let state = state_when(&core, "listed again", |s| s.library.sfz.len() == 1);
    assert_eq!(state.library.sfz[0].regions, 2);
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_removed_sfz_file_leaves_meloets_folder_but_not_the_pc_and_its_track_stands_in() {
    use meloet_protocol::{AddedFileRef, StandIn};
    let root = temp_dir("sfz-remove");
    tone(&root.join("in/Keys/c4.wav"), 262.0);
    let source = root.join("in/Keys/Upright.sfz");
    std::fs::write(&source, "<region> key=60 sample=c4.wav").unwrap();
    let (core, pick) = start(&root);
    *pick.lock().unwrap() = Some(source.clone());
    core.send(Command::Shelf(ShelfCommand::AddSfz));
    state_when(&core, "added", |s| s.library.sfz.len() == 1);
    let sound = SoundRef::Sfz {
        file: "Upright.sfz".into(),
    };
    core.send(Command::Shelf(ShelfCommand::OpenShelf {
        mode: ShelfMode::NewTrack,
    }));
    core.send(Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(sound.clone()),
    }));
    state_when(&core, "read", |s| {
        s.shelf.selected_sound.as_ref() == Some(&sound) && s.shelf.loading_sound.is_none()
    });
    core.send(Command::Shelf(ShelfCommand::ShelfConfirm));
    let state = state_when(&core, "on a track", |s| s.song.tracks.len() == 2);
    let undo = state.song.undo_count;
    let copy = root.join("sf2/sfz/Upright.sfz");
    assert!(copy.join("c4.wav").is_file());

    let file = AddedFileRef::Sfz {
        file: "Upright.sfz".into(),
    };
    core.send(Command::Shelf(ShelfCommand::RemoveAddedFile {
        file: file.clone(),
    }));
    let state = core.snapshot().state;
    let track = state.song.tracks[1].id;
    assert_eq!(state.shelf.unadd.ask.map(|a| a.tracks), Some(vec![track]));
    core.send(Command::Shelf(ShelfCommand::ConfirmRemoveAddedFile {
        file,
    }));
    let state = state_when(&core, "removed", |s| s.library.sfz.is_empty());
    assert_eq!(state.song.tracks[1].stand_in, Some(StandIn::SfzMissing));
    assert_eq!(state.song.undo_count, undo, "the song did not change");
    assert_eq!(
        state.status.message,
        Some(StatusMessage::AddedFileRemoved {
            name: "Upright.sfz".into(),
            tracks: 1
        })
    );
    // The copy goes off the core thread; the files it was copied from stay.
    wait_for(PATIENCE, || (!copy.exists()).then_some(())).expect("the copy is deleted");
    assert!(source.is_file() && root.join("in/Keys/c4.wav").is_file());
    drop(core);

    let (core, _) = start(&root);
    assert!(core.snapshot().state.library.sfz.is_empty());
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
