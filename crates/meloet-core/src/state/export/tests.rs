use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::{InstrumentRef, Kept, Sf2Ref, SfzRef, Song, edit};
use meloet_protocol::{Command, SongCommand};

use crate::exporting::pack::{SF2_DIR, SFZ_DIR};
use crate::settings::temp_dir;
use crate::state::{Effect, Input};

fn with_sf2(song: &mut Song, file: &str) {
    let kit = Sf2Ref {
        file: file.into(),
        sha256: "".into(),
        bank: 0,
        program: 0,
        name: "Piano".into(),
        kept: Kept::NONE,
    };
    let (e, _) = edit::add_track(
        &song.doc,
        None,
        InstrumentRef::Sf2(Arc::new(kit)),
        meloet_model::Language::Ja,
    )
    .unwrap();
    song.doc = e.doc;
}

fn with_sfz(song: &mut Song, file: &str) {
    let sfz = SfzRef {
        file: file.into(),
        sha256: "".into(),
        name: "Piano".into(),
        kit: false,
        kept: Kept::NONE,
    };
    let (e, _) = edit::add_track(
        &song.doc,
        None,
        InstrumentRef::Sfz(Arc::new(sfz)),
        meloet_model::Language::Ja,
    )
    .unwrap();
    song.doc = e.doc;
}

/// A copy of an SFZ file named `file` in `folder`, with the note that tells it is one.
fn sfz_copy(folder: &std::path::Path, file: &str) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(file), "<region> sample=a.wav\n").unwrap();
    let note = format!("{{\"sfz\":\"{file}\",\"sha256\":\"\",\"bytes\":0}}");
    std::fs::write(folder.join("meloet-sfz.json"), note).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn an_sf2_of_a_box_that_is_a_link_out_of_it_is_not_added() {
    let (folder, outside) = (temp_dir("box-sf2-link"), temp_dir("box-sf2-link-outside"));
    let sf2 = folder.join(SF2_DIR);
    std::fs::create_dir_all(&sf2).unwrap();
    std::fs::write(sf2.join("Inside.sf2"), b"RIFF").unwrap();
    std::fs::write(outside.join("Secret.sf2"), b"RIFF").unwrap();
    std::os::unix::fs::symlink(outside.join("Secret.sf2"), sf2.join("Linked.sf2")).unwrap();
    let mut song = Song::new_default();
    with_sf2(&mut song, "Inside.sf2");
    with_sf2(&mut song, "Linked.sf2");

    let mut m = crate::play::tests::ready();
    let path: PathBuf = folder.join("曲.meloet");
    m.handle(Input::Command(Command::Song(SongCommand::OpenSong)));
    m.handle(Input::SongFilePicked(Some(path.clone())));
    let effects = m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
    let adds: Vec<&Effect> = (effects.iter())
        .filter(|e| matches!(e, Effect::AddSf2(_)))
        .collect();
    assert_eq!(adds, [&Effect::AddSf2(sf2.join("Inside.sf2"))]);
    let _ = (
        std::fs::remove_dir_all(folder),
        std::fs::remove_dir_all(outside),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn an_sfz_of_a_box_whose_folder_is_a_link_out_of_it_is_not_added() {
    let (folder, outside) = (temp_dir("box-sfz-link"), temp_dir("box-sfz-link-outside"));
    let sfz = folder.join(SFZ_DIR);
    sfz_copy(&sfz.join("Inside.sfz"), "Inside.sfz");
    sfz_copy(&outside.join("Linked.sfz"), "Linked.sfz");
    std::os::unix::fs::symlink(outside.join("Linked.sfz"), sfz.join("Linked.sfz")).unwrap();
    let mut song = Song::new_default();
    with_sfz(&mut song, "Inside.sfz");
    with_sfz(&mut song, "Linked.sfz");

    let mut m = crate::play::tests::ready();
    let path: PathBuf = folder.join("曲.meloet");
    m.handle(Input::Command(Command::Song(SongCommand::OpenSong)));
    m.handle(Input::SongFilePicked(Some(path.clone())));
    let effects = m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
    let adds: Vec<&Effect> = (effects.iter())
        .filter(|e| matches!(e, Effect::AddSfz(_)))
        .collect();
    assert_eq!(
        adds,
        [&Effect::AddSfz(sfz.join("Inside.sfz").join("Inside.sfz"))]
    );
    let _ = (
        std::fs::remove_dir_all(folder),
        std::fs::remove_dir_all(outside),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn an_sfz_of_a_box_whose_file_is_a_link_out_of_it_is_not_added() {
    let (folder, outside) = (
        temp_dir("box-sfz-file-link"),
        temp_dir("box-sfz-file-outside"),
    );
    let sfz = folder.join(SFZ_DIR);
    sfz_copy(&sfz.join("Inside.sfz"), "Inside.sfz");
    sfz_copy(&sfz.join("Linked.sfz"), "Linked.sfz");
    std::fs::write(outside.join("Secret.sfz"), "<region> sample=a.wav\n").unwrap();
    let linked = sfz.join("Linked.sfz").join("Linked.sfz");
    std::fs::remove_file(&linked).unwrap();
    std::os::unix::fs::symlink(outside.join("Secret.sfz"), &linked).unwrap();
    let mut song = Song::new_default();
    with_sfz(&mut song, "Inside.sfz");
    with_sfz(&mut song, "Linked.sfz");

    let mut m = crate::play::tests::ready();
    let path: PathBuf = folder.join("曲.meloet");
    m.handle(Input::Command(Command::Song(SongCommand::OpenSong)));
    m.handle(Input::SongFilePicked(Some(path.clone())));
    let effects = m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
    let adds: Vec<&Effect> = (effects.iter())
        .filter(|e| matches!(e, Effect::AddSfz(_)))
        .collect();
    assert_eq!(
        adds,
        [&Effect::AddSfz(sfz.join("Inside.sfz").join("Inside.sfz"))]
    );
    let _ = (
        std::fs::remove_dir_all(folder),
        std::fs::remove_dir_all(outside),
    );
}
