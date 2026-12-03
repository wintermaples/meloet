use super::*;
use crate::test_help::temp_dir;

fn bytes(path: &str, text: &str) -> FolderFile {
    FolderFile::Bytes {
        path: path.to_owned(),
        bytes: text.as_bytes().to_vec(),
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// What is in `dir`, by name, the work folders too.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = (fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_new_folder_is_put_in_place_whole() {
    let root = temp_dir("folder-new");
    let target = root.join("songs").join("曲（渡す用）");
    let out = OutFolder::begin(&target, false).unwrap();
    out.put(&bytes("a.txt", "a")).unwrap();
    out.put(&bytes("音/b.txt", "b")).unwrap();
    let big = out.path_of("音/c.wav").unwrap();
    fs::write(&big, "c").unwrap();
    let source = root.join("source.bin");
    fs::write(&source, "d").unwrap();
    out.put(&FolderFile::Copy {
        path: "d.bin".into(),
        from: source,
    })
    .unwrap();
    // Nothing shows under the name until it is finished.
    assert_eq!(there(&target), There::Nothing);
    let files = out.finish().unwrap();
    assert_eq!(
        files,
        ["a.txt", "d.bin", "音/b.txt", "音/c.wav"].map(|f| target.join(f))
    );
    assert_eq!(read(&target.join("音/b.txt")), "b");
    assert_eq!(read(&target.join("d.bin")), "d");
    assert_eq!(names(&root.join("songs")), ["曲（渡す用）"]);
}

#[test]
fn an_empty_folder_is_taken_and_one_with_files_only_when_asked() {
    let root = temp_dir("folder-there");
    let target = root.join("out");
    fs::create_dir(&target).unwrap();
    assert_eq!(there(&target), There::Empty);
    let out = OutFolder::begin(&target, false).unwrap();
    out.put(&bytes("a.txt", "new a")).unwrap();
    out.finish().unwrap();
    assert_eq!(read(&target.join("a.txt")), "new a");

    // Now it has files: not without asking.
    fs::write(target.join("mine.txt"), "mine").unwrap();
    assert_eq!(there(&target), There::Files);
    assert!(matches!(
        OutFolder::begin(&target, false),
        Err(FolderProblem::HasFiles)
    ));
    // Asked: the files of the same names are written over, the others stay.
    let out = OutFolder::begin(&target, true).unwrap();
    out.put(&bytes("a.txt", "newer a")).unwrap();
    out.put(&bytes("音/b.txt", "b")).unwrap();
    let files = out.finish().unwrap();
    assert_eq!(files, [target.join("a.txt"), target.join("音/b.txt")]);
    assert_eq!(read(&target.join("a.txt")), "newer a");
    assert_eq!(read(&target.join("mine.txt")), "mine");
    assert_eq!(names(&root), ["out"]);
    assert_eq!(names(&target), ["a.txt", "mine.txt", "音"]);
}

#[test]
fn a_file_of_the_name_is_never_written_over() {
    let root = temp_dir("folder-file");
    let target = root.join("out");
    fs::write(&target, "a file").unwrap();
    assert_eq!(there(&target), There::NotAFolder);
    assert!(matches!(
        OutFolder::begin(&target, true),
        Err(FolderProblem::NotAFolder)
    ));
    // One that comes while the folder is written stops it at the end.
    let other = root.join("other");
    let out = OutFolder::begin(&other, false).unwrap();
    out.put(&bytes("a.txt", "a")).unwrap();
    fs::write(&other, "came meanwhile").unwrap();
    assert!(out.finish().is_err());
    assert_eq!(read(&other), "came meanwhile");
    assert_eq!(names(&root), ["other", "out"]);
}

#[test]
fn a_folder_given_up_leaves_nothing() {
    let root = temp_dir("folder-dropped");
    let target = root.join("out");
    let out = OutFolder::begin(&target, false).unwrap();
    out.put(&bytes("a.txt", "a")).unwrap();
    assert_eq!(names(&root).len(), 1, "the work folder");
    drop(out);
    assert!(names(&root).is_empty());
}

#[test]
fn work_folders_of_a_meloet_that_ended_are_taken_away() {
    let root = temp_dir("folder-left");
    let left = root.join(format!("{WORK_PREFIX}{}-3{WORK_ENDING}", u32::MAX));
    fs::create_dir(&left).unwrap();
    fs::write(left.join("half.wav"), "half").unwrap();
    let mine = root.join(format!(
        "{WORK_PREFIX}{}-99{WORK_ENDING}",
        std::process::id()
    ));
    fs::create_dir(&mine).unwrap();
    let out = OutFolder::begin(&root.join("out"), false).unwrap();
    assert!(!left.exists());
    assert!(mine.exists());
    drop(out);
}

#[test]
fn places_stay_inside_the_folder() {
    let root = temp_dir("folder-places");
    let out = OutFolder::begin(&root.join("out"), false).unwrap();
    for bad in ["", "../a.txt", "/etc/a.txt", "a/../../b.txt", "./a.txt"] {
        assert!(out.put(&bytes(bad, "x")).is_err(), "{bad:?}");
    }
    assert!(!root.join("a.txt").exists());
}

#[test]
fn the_room_short_keeps_the_spare() {
    let mib = 1u64 << 20;
    assert_eq!(short_mb(10 * mib, None), None);
    assert_eq!(short_mb(10 * mib, Some(SPARE_BYTES + 10 * mib)), None);
    assert_eq!(
        short_mb(10 * mib, Some(SPARE_BYTES + 10 * mib - 1)),
        Some(1)
    );
    assert_eq!(short_mb(10 * mib, Some(0)), Some(256 + 10));
}

#[cfg(target_os = "linux")]
#[test]
fn the_room_and_the_disk_of_a_place_not_made_yet_are_known() {
    assert!(meloet_os::fs::free_bytes(&temp_dir("folder-room").join("not/yet")).is_some());
    let root = temp_dir("folder-disk");
    assert!(same_disk(&root, &root.join("not/yet")));
}

#[test]
fn a_place_that_cannot_be_taken_stops_it_before_anything_is_moved() {
    let root = temp_dir("folder-places-first");
    let target = root.join("out");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("a.txt"), "mine").unwrap();
    // A file where the new folder 「音」 would go.
    fs::write(target.join("音"), "mine too").unwrap();
    let out = OutFolder::begin(&target, true).unwrap();
    out.put(&bytes("a.txt", "new")).unwrap();
    out.put(&bytes("音/b.txt", "b")).unwrap();
    assert!(out.finish().is_err());
    assert_eq!(read(&target.join("a.txt")), "mine");
    assert_eq!(read(&target.join("音")), "mine too");
    assert_eq!(names(&root), ["out"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_move_that_fails_part_way_leaves_every_name_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp_dir("folder-part-way");
    let target = root.join("out");
    fs::create_dir_all(target.join("z")).unwrap();
    fs::write(target.join("a.txt"), "mine").unwrap();
    fs::write(target.join("z/c.txt"), "mine too").unwrap();
    let out = OutFolder::begin(&target, true).unwrap();
    out.put(&bytes("a.txt", "new a")).unwrap();
    out.put(&bytes("b.txt", "new b")).unwrap();
    out.put(&bytes("new/d.txt", "new d")).unwrap();
    out.put(&bytes("z/c.txt", "new c")).unwrap();
    // The files go in the order of their places; the last one's folder takes nothing.
    fs::set_permissions(target.join("z"), fs::Permissions::from_mode(0o555)).unwrap();
    let finished = out.finish();
    fs::set_permissions(target.join("z"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(finished.is_err());
    assert_eq!(names(&target), ["a.txt", "z"]);
    assert_eq!(read(&target.join("a.txt")), "mine");
    assert_eq!(names(&target.join("z")), ["c.txt"]);
    assert_eq!(read(&target.join("z/c.txt")), "mine too");
    assert_eq!(names(&root), ["out"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_link_to_a_folder_is_written_where_it_leads() {
    let root = temp_dir("folder-link");
    let real = root.join("real");
    fs::create_dir(&real).unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let out = OutFolder::begin(&link, false).unwrap();
    assert_eq!(out.target(), fs::canonicalize(&real).unwrap());
    out.put(&bytes("a.txt", "a")).unwrap();
    out.finish().unwrap();
    assert_eq!(read(&real.join("a.txt")), "a");
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}
