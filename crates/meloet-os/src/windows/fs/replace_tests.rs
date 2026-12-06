//! Putting a file in place on Windows: waiting for another process, what is kept of the old
//! file, long paths.

use super::*;
use crate::fs::{NewFile, WAIT, keep_copy, rename, sync_dir, sync_file, write_whole};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oscrate-wput-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A folder whose files inherit their access list. In a folder that hands nothing down
/// (the temp folder of some PCs), Windows gives each new file entries of its own.
fn handing_down(name: &str) -> PathBuf {
    let dir = temp_dir(name);
    let mine = std::env::var("USERNAME").unwrap();
    run("icacls", &dir, &["/grant", &format!("{mine}:(OI)(CI)(F)")]);
    dir
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn marks(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().file_attributes()
}

fn run(program: &str, path: &Path, args: &[&str]) {
    let out = Command::new(program).arg(path).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// Opened to be read by another "process" that lets no one delete or rename it.
fn hold(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(path)
        .unwrap()
}

/// Whether the access list is protected, and its entries that are the file's own (not
/// inherited), as bytes.
fn own_entries(path: &Path) -> (bool, Vec<Vec<u8>>) {
    let name = verbatim(path).unwrap();
    let (mut dacl, mut descriptor) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: as in `keep_access_list`.
    let read = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    assert_eq!(read, 0);
    let descriptor = Local(descriptor);
    let (mut control, mut revision) = (0u16, 0u32);
    // SAFETY: a live descriptor.
    assert_ne!(
        unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) },
        0
    );
    let mut size = ACL_SIZE_INFORMATION::default();
    // SAFETY: the list is inside the live descriptor.
    unsafe {
        GetAclInformation(
            dacl,
            (&mut size as *mut ACL_SIZE_INFORMATION).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    };
    let mut own = Vec::new();
    for index in 0..size.AceCount {
        let mut ace = std::ptr::null_mut();
        // SAFETY: below the count; the entry is inside the list, `AceSize` bytes long.
        unsafe {
            assert_ne!(GetAce(dacl, index, &mut ace), 0);
            let header = *(ace as *const ACE_HEADER);
            if u32::from(header.AceFlags) & INHERITED_ACE == 0 {
                let bytes = std::slice::from_raw_parts(ace as *const u8, header.AceSize.into());
                own.push(bytes.to_vec());
            }
        }
    }
    (control & SE_DACL_PROTECTED != 0, own)
}

/// The temporary files beside a file being written.
fn temporary(dir: &Path) -> Vec<PathBuf> {
    (names_in(dir).into_iter())
        .filter(|n| n.starts_with(".meloet-") && n.ends_with(".tmp"))
        .map(|n| dir.join(n))
        .collect()
}

#[test]
fn a_replace_waits_for_a_reader_without_delete_sharing_to_let_go() {
    let dir = temp_dir("wait");
    let path = dir.join("曲.meloet");
    std::fs::write(&path, b"old").unwrap();
    let held = hold(&path);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    let started = Instant::now();
    write_whole(&path, b"new").unwrap();
    let waited = started.elapsed();
    release.join().unwrap();
    assert!(waited >= Duration::from_millis(150), "{waited:?}");
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!(names_in(&dir), ["曲.meloet"]);

    // The same for a rename, held on either side.
    let other = dir.join("b.json");
    std::fs::write(&other, b"b").unwrap();
    for side in [&path, &other] {
        let held = hold(side);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        rename(&other, &path).unwrap();
        release.join().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"b");
        std::fs::write(&other, b"b").unwrap();
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_reader_that_never_lets_go_fails_the_replace_within_the_wait_and_leaves_the_old_file() {
    let dir = temp_dir("never");
    let path = dir.join("曲.meloet");
    std::fs::write(&path, b"old").unwrap();
    let held = hold(&path);
    let started = Instant::now();
    let e = write_whole(&path, b"new").unwrap_err();
    let waited = started.elapsed();
    assert_eq!(
        e.raw_os_error(),
        Some(ERROR_SHARING_VIOLATION as i32),
        "{e}"
    );
    assert!(
        waited >= WAIT - Duration::from_millis(150) && waited < WAIT * 3,
        "{waited:?}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert_eq!(names_in(&dir), ["曲.meloet"], "no temporary file left");

    let other = dir.join("b.json");
    std::fs::write(&other, b"b").unwrap();
    let started = Instant::now();
    assert!(rename(&other, &path).is_err());
    assert!(started.elapsed() < WAIT * 3);
    drop(held);
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert_eq!(std::fs::read(&other).unwrap(), b"b");
    // What is not there is said at once.
    let started = Instant::now();
    let e = rename(&dir.join("missing"), &path).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::NotFound);
    assert!(started.elapsed() < Duration::from_millis(100));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_read_only_file_is_replaced_and_stays_read_only() {
    let dir = temp_dir("read-only");
    let path = dir.join("曲.meloet");
    std::fs::write(&path, b"old").unwrap();
    let mut read_only = std::fs::metadata(&path).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&path, read_only).unwrap();
    write_whole(&path, b"new").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    // A copy kept beside it the same way (`.prev`): read-only from the song, over one that
    // is read-only too, and over one that is not.
    let prev = dir.join("曲.meloet.prev");
    for _ in 0..2 {
        let mut copy = NewFile::create(&prev).unwrap();
        copy.keep_mode_of(&path);
        copy.write_all(b"prev").unwrap();
        copy.put().unwrap();
        assert!(std::fs::metadata(&prev).unwrap().permissions().readonly());
        assert_eq!(std::fs::read(&prev).unwrap(), b"prev");
    }
    // A rename over it too.
    let other = dir.join("b.json");
    std::fs::write(&other, b"b").unwrap();
    rename(&other, &path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"b");
    assert_eq!(names_in(&dir), ["曲.meloet", "曲.meloet.prev"]);

    // A new file of a read-only file is read-only while it is written, and still goes when
    // it is given up on, or when the meloet that wrote it has ended.
    run("attrib", &path, &["+r"]);
    let mut new = NewFile::create(&path).unwrap();
    new.write_all(b"never").unwrap();
    let temp = temporary(&dir);
    assert_ne!(marks(&temp[0]) & FILE_ATTRIBUTE_READONLY, 0);
    drop(new);
    assert_eq!(names_in(&dir), ["曲.meloet", "曲.meloet.prev"]);
    let mut ended = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
    ended.wait().unwrap();
    let left = dir.join(format!(".meloet-{}-0.曲.meloet.tmp", ended.id()));
    std::fs::write(&left, b"left").unwrap();
    run("attrib", &left, &["+r", "+h"]);
    write_whole(&path, b"after").unwrap();
    assert_eq!(names_in(&dir), ["曲.meloet", "曲.meloet.prev"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_marks_the_access_list_and_the_time_made_are_kept() {
    let dir = handing_down("kept");
    let path = dir.join("曲.meloet");
    std::fs::write(&path, b"old").unwrap();
    run("attrib", &path, &["+h", "+s"]);
    run("icacls", &path, &["/grant", "*S-1-5-32-545:(R)"]);
    let before = own_entries(&path);
    assert!(!before.0 && before.1.len() == 1, "{before:?}");
    let made = std::fs::metadata(&path).unwrap().created().unwrap();
    std::thread::sleep(Duration::from_millis(20));

    // While it is written: the same list (never open to more people), and hidden.
    let mut new = NewFile::create(&path).unwrap();
    new.write_all(b"new").unwrap();
    let temp = temporary(&dir);
    assert_eq!(temp.len(), 1);
    assert_eq!(own_entries(&temp[0]), before);
    assert_ne!(marks(&temp[0]) & FILE_ATTRIBUTE_HIDDEN, 0);
    new.put().unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!(own_entries(&path), before);
    let kept = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;
    assert_eq!(marks(&path) & (kept | FILE_ATTRIBUTE_READONLY), kept);
    assert_ne!(
        marks(&path) & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_ARCHIVE,
        0,
        "a backup sees it changed"
    );
    assert_eq!(std::fs::metadata(&path).unwrap().created().unwrap(), made);

    // A list of its own only (protected), and one only inherited.
    let mine = std::env::var("USERNAME").unwrap();
    run("attrib", &path, &["-h", "-s"]);
    run(
        "icacls",
        &path,
        &["/inheritance:r", "/grant:r", &format!("{mine}:(F)")],
    );
    let protected = own_entries(&path);
    assert!(protected.0, "{protected:?}");
    write_whole(&path, b"newer").unwrap();
    assert_eq!(own_entries(&path), protected);
    assert_eq!(marks(&path) & kept, 0, "not hidden any more");
    run("icacls", &path, &["/reset"]);
    write_whole(&path, b"newest").unwrap();
    assert_eq!(own_entries(&path), (false, Vec::new()));

    // A new file is plain, and a copy kept takes the marks.
    write_whole(&dir.join("fresh.json"), b"x").unwrap();
    assert_eq!(
        marks(&dir.join("fresh.json")) & (kept | FILE_ATTRIBUTE_READONLY),
        0
    );
    run("attrib", &path, &["+h"]);
    let copy = keep_copy(&path, "20261204-101500").unwrap().unwrap();
    assert_ne!(marks(&copy) & FILE_ATTRIBUTE_HIDDEN, 0);
    run("attrib", &path, &["-h"]);
    run("attrib", &copy, &["-h"]);
    assert!(temporary(&dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// A copy kept beside the song (`.prev`) takes the song's list, not the one of the copy it
/// replaces: entries of the older copy go when the song's list is only inherited again.
#[test]
fn a_copy_kept_beside_takes_the_list_of_the_file_it_is_like() {
    let dir = handing_down("prev-list");
    let path = dir.join("曲.meloet");
    let prev = dir.join("曲.meloet.prev");
    let keep = |bytes: &[u8]| {
        let mut copy = NewFile::create(&prev).unwrap();
        copy.keep_mode_of(&path);
        copy.write_all(bytes).unwrap();
        copy.put().unwrap();
    };
    std::fs::write(&path, b"song").unwrap();
    run("icacls", &path, &["/grant", "*S-1-5-32-545:(R)"]);
    let granted = own_entries(&path);
    assert_eq!(granted.1.len(), 1, "{granted:?}");
    keep(b"one");
    assert_eq!(own_entries(&prev), granted);

    run("icacls", &path, &["/reset"]);
    assert_eq!(own_entries(&path), (false, Vec::new()));
    keep(b"two");
    assert_eq!(std::fs::read(&prev).unwrap(), b"two");
    assert_eq!(own_entries(&prev), (false, Vec::new()));

    // A protected list of the older copy goes too.
    let mine = std::env::var("USERNAME").unwrap();
    run(
        "icacls",
        &prev,
        &["/inheritance:r", "/grant:r", &format!("{mine}:(F)")],
    );
    assert!(own_entries(&prev).0);
    keep(b"three");
    assert_eq!(own_entries(&prev), (false, Vec::new()));
    assert!(temporary(&dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_long_path_and_a_japanese_name_in_a_folder_with_a_space() {
    let base = handing_down("long");
    let mut dir = base.join("曲 の フォルダ");
    while dir.as_os_str().encode_wide().count() < 300 {
        dir.push("とても長い名前のフォルダ 0123456789");
    }
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("曲 の名前.meloet");
    assert!(path.as_os_str().encode_wide().count() > 300);
    write_whole(&path, b"one").unwrap();
    write_whole(&path, b"two").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"two");
    // The wide calls of a replace: the read-only mark, a list of its own.
    let mut read_only = std::fs::metadata(&path).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&path, read_only).unwrap();
    let long = String::from_utf16(&verbatim(&path).unwrap()).unwrap();
    run(
        "icacls",
        Path::new(long.trim_end_matches('\0')),
        &["/grant", "*S-1-5-32-545:(R)"],
    );
    let entries = own_entries(&path);
    assert_eq!(entries.1.len(), 1, "{entries:?}");
    let mut new = NewFile::create(&path).unwrap();
    new.write_all(b"three").unwrap();
    new.put_synced().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"three");
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    assert_eq!(own_entries(&path), entries);
    let moved = dir.join("曲 の名前 2.meloet");
    rename(&path, &moved).unwrap();
    rename(&moved, &path).unwrap();
    sync_file(&path).unwrap();
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    sync_dir(&dir).unwrap();
    assert_eq!(names_in(&dir), ["曲 の名前.meloet"]);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn a_folder_and_a_file_are_synced_and_a_folder_takes_the_place_of_an_empty_one() {
    let dir = temp_dir("sync");
    let file = dir.join("a.wav");
    std::fs::write(&file, b"RIFF").unwrap();
    sync_file(&file).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"RIFF");
    // A read-only file, as a copy of a file from a CD is: synced, and read-only after.
    let mut read_only = std::fs::metadata(&file).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&file, read_only).unwrap();
    sync_file(&file).unwrap();
    assert!(std::fs::metadata(&file).unwrap().permissions().readonly());
    assert!(sync_file(&dir.join("missing")).is_err());
    sync_dir(&dir).unwrap();
    assert!(sync_dir(&dir.join("missing")).is_err());

    let (work, target) = (dir.join("work"), dir.join("out"));
    std::fs::create_dir_all(work.join("音")).unwrap();
    std::fs::write(work.join("音/b.txt"), b"b").unwrap();
    std::fs::create_dir(&target).unwrap();
    rename(&work, &target).unwrap();
    assert_eq!(std::fs::read(target.join("音/b.txt")).unwrap(), b"b");
    assert_eq!(names_in(&dir), ["a.wav", "out"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// The rename FAT and older systems have: any handle open on the file it replaces stops it,
/// with access denied, which is why that error is waited out too.
#[test]
fn the_old_rename_is_stopped_by_any_reader_of_the_file_it_replaces() {
    let dir = temp_dir("old-rename");
    let path = dir.join("a.json");
    std::fs::write(&path, b"old").unwrap();
    let to = verbatim(&path).unwrap();
    let old_rename = &RENAMES[2..];
    let mut new = create_new(&dir.join(".meloet-1-1.a.json.tmp")).unwrap();
    new.write_all(b"new").unwrap();
    let reader = std::fs::File::open(&path).unwrap();
    let e = rename_handle(&new, &to, old_rename).unwrap_err();
    assert_eq!(e.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32), "{e}");
    assert!(is_passing(&e));
    // A POSIX rename takes the place of a file read with delete sharing.
    rename_handle(&new, &to, RENAMES).unwrap();
    drop(reader);
    drop(new);
    assert_eq!(std::fs::read(&path).unwrap(), b"new");

    let mut new = create_new(&dir.join(".meloet-1-2.a.json.tmp")).unwrap();
    new.write_all(b"newer").unwrap();
    rename_handle(&new, &to, old_rename).unwrap();
    drop(new);
    assert_eq!(std::fs::read(&path).unwrap(), b"newer");
    assert_eq!(names_in(&dir), ["a.json"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_path_for_the_wide_calls_is_whole_and_verbatim() {
    let text = |p: &str| String::from_utf16(&verbatim(Path::new(p)).unwrap()).unwrap();
    assert_eq!(text(r"C:\x\a.json"), "\\\\?\\C:\\x\\a.json\0");
    assert_eq!(text("C:/x/./y/../a.json"), "\\\\?\\C:\\x\\a.json\0");
    assert_eq!(text(r"\\?\C:\x"), "\\\\?\\C:\\x\0");
    assert_eq!(
        text(r"\\server\share\a.json"),
        "\\\\?\\UNC\\server\\share\\a.json\0"
    );
    let here = String::from_utf16(&verbatim(Path::new("a.json")).unwrap()).unwrap();
    assert!(
        here.starts_with(r"\\?\") && here.ends_with("\\a.json\0"),
        "{here}"
    );
    assert!(verbatim(Path::new("a\0b")).is_err());
}
