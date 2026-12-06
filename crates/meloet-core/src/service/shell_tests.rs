//! The shell's side of the core: where the PC's windows start, and the shell's own listening,
//! which is not the screen's greeting.

use std::sync::mpsc::channel;
use std::time::Duration;

use meloet_protocol::{ExportCommand, SongAnswer, SongDialogKind};

use super::*;
use meloet_protocol::SongCommand;

#[cfg(target_os = "linux")]
#[test]
fn the_shells_own_listening_is_not_the_screens_greeting() {
    use super::plug_tests::{options, state_when};
    use meloet_model::Song;

    let root = meloet_testkit::temp_dir("shell-listen");
    let given = root.join("曲.meloet");
    let mut song = Song::new_default();
    song.doc.name = "曲".into();
    meloet_songfile::save(&given, &song).unwrap();
    let mut waiting = options(&root);
    if let Some(plugins) = waiting.plugins.as_mut() {
        plugins.wait_for_screen = true;
    }
    let core = Core::start(waiting);
    core.open_given(given);
    core.listen(Box::new(|_| true));
    std::thread::sleep(Duration::from_millis(500));
    let held = core.peek(|w| w.plugins.as_ref().unwrap().held.as_ref().map(Vec::len));
    assert_eq!(held, Some(1), "the scan waits for the page");
    assert_ne!(
        core.snapshot().state.song.name,
        "曲",
        "so does the song handed over"
    );

    core.subscribe(Box::new(|_| true), Box::new(|_| true));
    state_when(&core, "the song handed over", |s| s.song.name == "曲");
    state_when(&core, "the scan after the screen", |s| {
        s.library.plugins.len() == 2
    });
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_pcs_windows_start_among_the_song_folders_or_in_the_songs_folder() {
    let songs = crate::settings::temp_dir("shell-windows");
    let core = Core::start(CoreOptions {
        songs_dir: Some(songs.clone()),
        ..CoreOptions::offline()
    });
    let (shell, asked) = channel();
    core.set_shell(Box::new(move |request| {
        let _ = shell.send(request);
    }));
    let started_in = || match asked.recv_timeout(Duration::from_secs(5)) {
        Ok(
            ShellRequest::PickSongFile { folder }
            | ShellRequest::PickFolder { folder }
            | ShellRequest::PickSaveAs { folder, .. },
        ) => folder,
        other => panic!("{other:?}"),
    };
    // A song never saved: 「保存する」 asks for its place first.
    core.send(Command::Song(SongCommand::SaveSong));
    let name = core.snapshot().state.song.name;
    assert_eq!(started_in(), Some(songs.clone()));
    core.save_as_picked(Some(songs.join(&name)));
    let song_folder = songs.join(&name);
    let file = song_folder.join(format!("{name}.meloet"));
    meloet_testkit::wait_until("the first save", Duration::from_secs(5), || file.is_file());

    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(
        started_in(),
        Some(songs.clone()),
        "beside the song's folder"
    );
    core.save_as_picked(None);
    core.send(Command::Song(SongCommand::OpenSong));
    assert_eq!(started_in(), Some(song_folder.clone()));
    core.song_file_picked(None);

    std::fs::write(songs.join("ほかの曲"), "").unwrap();
    std::fs::remove_dir_all(&song_folder).unwrap();
    core.send(Command::Song(SongCommand::OpenSong));
    assert_eq!(
        started_in(),
        Some(songs.clone()),
        "the song's folder is gone"
    );
    core.song_file_picked(None);
    std::fs::remove_file(songs.join("ほかの曲")).unwrap();
    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(started_in(), Some(songs.clone()));
    core.save_as_picked(None);
    core.send(Command::Song(SongCommand::SaveSong));
    let dialog = core.snapshot().state.workspace.song_dialog.unwrap();
    assert_eq!(dialog.kind, SongDialogKind::CannotSave);
    core.send(Command::Song(SongCommand::AnswerSongDialog {
        dialog: dialog.id,
        answer: SongAnswer::ChooseLocation,
    }));
    assert_eq!(started_in(), Some(songs.clone()));
    core.folder_picked(None);
    core.stop();
}

/// 「名前をつけて保存」 fills in the name the song gets where the window starts, so that the
/// PC's window finds no folder of that name to go into: one press saves.
#[test]
fn save_as_fills_in_the_name_the_song_will_get_there() {
    let songs = crate::settings::temp_dir("shell-save-as-name");
    let core = Core::start(CoreOptions {
        songs_dir: Some(songs.clone()),
        ..CoreOptions::offline()
    });
    let (shell, asked) = channel();
    core.set_shell(Box::new(move |request| {
        let _ = shell.send(request);
    }));
    let offered = || match asked.recv_timeout(Duration::from_secs(5)) {
        Ok(ShellRequest::PickSaveAs { folder, name }) => (folder, name),
        other => panic!("{other:?}"),
    };
    let name = core.snapshot().state.song.name;
    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(
        offered(),
        (Some(songs.clone()), name.clone()),
        "never saved"
    );
    core.save_as_picked(None);
    // 「保存する」 of a song never saved: the same window, the same name.
    core.send(Command::Song(SongCommand::SaveSong));
    assert_eq!(offered(), (Some(songs.clone()), name.clone()));
    core.save_as_picked(Some(songs.join(format!("{name}.meloet"))));
    let file = songs.join(&name).join(format!("{name}.meloet"));
    meloet_testkit::wait_until("the first save", Duration::from_secs(5), || file.is_file());

    core.send(Command::Song(SongCommand::SaveSongAs));
    let second = format!("{name} 2");
    assert_eq!(offered(), (Some(songs.clone()), second.clone()));
    // Saved as filled in, as the window answers after one press.
    core.save_as_picked(Some(songs.join(format!("{second}.meloet"))));
    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(core.snapshot().state.song.name, second);
    assert!(
        songs
            .join(&second)
            .join(format!("{second}.meloet"))
            .is_file()
    );
    // A name that ends in a number counts it up, as a save numbers a name already used.
    let third = format!("{name} 3");
    assert_eq!(offered(), (Some(songs.clone()), third.clone()));
    core.save_as_picked(Some(songs.join(format!("{third}.meloet"))));
    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(core.snapshot().state.song.name, third);
    assert!(songs.join(&third).join(format!("{third}.meloet")).is_file());
    assert_eq!(offered(), (Some(songs.clone()), format!("{name} 4")));
    core.save_as_picked(None);
    core.stop();

    assert_eq!(save_as_name(None, "曲".into()), "曲");
    let _ = std::fs::remove_dir_all(songs);
}

/// A song named as the folder the window starts in (the songs folder 「meloet」, or a name that
/// cleans to nothing and so to 「meloet」) is not offered that name: Save pressed at once would
/// read as the window gone into that folder, and the song would go beside the songs folder.
#[test]
fn the_name_filled_in_is_never_the_folder_the_window_starts_in() {
    let music = crate::settings::temp_dir("shell-save-as-own");
    let songs = music.join("meloet");
    std::fs::create_dir_all(&songs).unwrap();
    for song in ["meloet", "...", " . "] {
        assert_eq!(
            save_as_name(Some(&songs), song.into()),
            "meloet 2",
            "{song:?}"
        );
    }
    assert_eq!(save_as_name(Some(&songs), "Piano".into()), "Piano");
    #[cfg(windows)]
    assert_eq!(save_as_name(Some(&songs), "Meloet".into()), "Meloet 2");
    #[cfg(target_os = "linux")]
    assert_eq!(save_as_name(Some(&songs), "Meloet".into()), "Meloet");
    // Save pressed as filled in: a new song folder inside the songs folder.
    let picked = songs.join("meloet 2.meloet");
    assert_eq!(
        look_at_save_place(&picked, None),
        Some(SavePlace::New {
            folder: songs.clone(),
            name: "meloet 2".into()
        })
    );
    std::fs::create_dir(songs.join("meloet 2")).unwrap();
    assert_eq!(save_as_name(Some(&songs), "meloet".into()), "meloet 3");
    let _ = std::fs::remove_dir_all(music);
}

/// With no shell the windows count as put away, but the first 「保存する」 still saves: as one
/// press of Save in its window would.
#[test]
fn with_no_shell_the_first_save_goes_where_its_window_would_start() {
    let songs = crate::settings::temp_dir("shell-none");
    let core = Core::start(CoreOptions {
        songs_dir: Some(songs.clone()),
        ..CoreOptions::offline()
    });
    let tempo = meloet_protocol::TimelineCommand::SetTempo { bpm: 100.0 };
    core.send(Command::Timeline(tempo));
    core.send(Command::Song(SongCommand::SaveSongAs));
    assert_eq!(std::fs::read_dir(&songs).unwrap().count(), 0);
    core.send(Command::Song(SongCommand::SaveSong));
    let state = core.snapshot().state;
    let name = state.song.name;
    assert!(songs.join(&name).join(format!("{name}.meloet")).is_file());
    assert_eq!(state.song.file, meloet_protocol::SongFile::Saved);
    core.stop();
    let _ = std::fs::remove_dir_all(songs);
}

/// An export's save window starts in the song's folder; for a song never saved, in the songs
/// folder, made for the window when it is not there yet.
#[test]
fn an_export_of_a_song_never_saved_starts_in_the_songs_folder() {
    let music = crate::settings::temp_dir("shell-export-place");
    let songs = music.join("meloet");
    let core = Core::start(CoreOptions {
        songs_dir: Some(songs.clone()),
        ..CoreOptions::offline()
    });
    let (shell, asked) = channel();
    core.set_shell(Box::new(move |request| {
        let _ = shell.send(request);
    }));
    let name = core.snapshot().state.song.name;
    core.send(Command::Export(ExportCommand::OpenExport));
    core.send(Command::Export(ExportCommand::ChooseExportPlace));
    match asked.recv_timeout(Duration::from_secs(5)) {
        Ok(ShellRequest::PickExportPlace {
            folder, name: file, ..
        }) => {
            assert_eq!(folder, Some(songs.clone()));
            assert_eq!(file, format!("{name}.wav"));
        }
        other => panic!("{other:?}"),
    }
    assert!(songs.is_dir(), "made for the window");
    core.export_place_picked(None);
    core.send(Command::Export(ExportCommand::CloseExport));
    core.stop();

    let song = music.join("曲");
    std::fs::create_dir(&song).unwrap();
    assert_eq!(export_place(Some(&song), Some(&songs)), Some(song.clone()));
    assert_eq!(
        export_place(Some(&songs), Some(&songs)),
        Some(songs.clone())
    );
    let gone = music.join("ない");
    assert_eq!(
        export_place(Some(&gone), Some(&songs)),
        None,
        "the window's own"
    );
    assert!(!gone.exists());
    assert_eq!(export_place(None, Some(&songs)), None);
    // No songs folder can be made (a file has its name): the folder it would be in.
    std::fs::remove_dir(&songs).unwrap();
    std::fs::write(&songs, "").unwrap();
    assert_eq!(
        export_place(Some(&songs), Some(&songs)),
        Some(music.clone())
    );
    let _ = std::fs::remove_dir_all(music);
}

/// The songs folder (`<music>/meloet`) is made by what saves into it; songs saved before it
/// was (in the music folder itself) are where the open window starts while it is empty.
#[test]
fn the_songs_folder_is_made_for_a_save_and_an_empty_one_does_not_hide_the_music_folder() {
    let music = crate::settings::temp_dir("shell-places");
    let songs = music.join("meloet");
    let old = music.join("前の曲");
    std::fs::create_dir(&old).unwrap();

    assert_eq!(open_place(None, Some(&songs)), Some(music.clone()));
    assert!(!songs.exists(), "opening makes nothing");
    assert_eq!(save_place(None, Some(&songs)), Some(songs.clone()));
    assert!(songs.is_dir(), "made for the save window");
    assert_eq!(
        open_place(None, Some(&songs)),
        Some(music.clone()),
        "still empty"
    );
    std::fs::create_dir(songs.join("曲")).unwrap();
    assert_eq!(open_place(None, Some(&songs)), Some(songs.clone()));

    // The song's own place comes first, while it is there.
    assert_eq!(open_place(Some(&old), Some(&songs)), Some(old.clone()));
    assert_eq!(save_place(Some(&music), Some(&songs)), Some(music.clone()));
    let gone = music.join("ない");
    assert_eq!(open_place(Some(&gone), Some(&songs)), Some(songs.clone()));
    assert_eq!(save_place(Some(&gone), Some(&songs)), Some(songs.clone()));

    // No songs folder can be made (a file has its name): the folder it would be in.
    let blocked = music.join("ふさがり");
    std::fs::write(&blocked, "").unwrap();
    let under = blocked.join("meloet");
    assert_eq!(save_place(None, Some(&under)), None);
    std::fs::remove_file(&blocked).unwrap();
    std::fs::create_dir(&blocked).unwrap();
    std::fs::write(blocked.join("meloet"), "").unwrap();
    assert_eq!(save_place(None, Some(&under)), Some(blocked.clone()));
    assert_eq!(save_place(None, None), None);
    assert_eq!(open_place(None, None), None);
    let _ = std::fs::remove_dir_all(music);
}
