//! Files that are always whole, folders whose changes reach the disk, the free room of a disk,
//! folders only this user may enter, and names cut to fit a file name.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

/// Writes `bytes` as the whole of `path`, through `<name>.tmp` beside it ([`write_whole_via`]).
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no file name"));
    };
    let mut temp = OsString::from(name);
    temp.push(".tmp");
    write_whole_via(path, &path.with_file_name(temp), bytes)
}

/// Writes `bytes` as the whole of `path`: into `temp` (a name in the same folder), synced,
/// renamed over `path`, and the folder synced. Whenever this stops, `path` is the file as it
/// was or the new one whole. On an error `temp` is removed.
pub fn write_whole_via(path: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let written = write_synced(temp, bytes).and_then(|()| std::fs::rename(temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    written?;
    sync_dir(folder_of(path))
}

/// Writes `bytes` into `path` (made, or emptied first) and syncs it. Nothing is renamed.
pub fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// The renames and new names in `dir` reach the disk.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    crate::imp::fs::sync_dir(dir)
}

/// The folder a file is in; `.` for a bare name.
fn folder_of(path: &Path) -> &Path {
    (path.parent())
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The free bytes of the disk `dir` is on, or would be on once made (the nearest folder
/// above it that is there is asked). `None` when no folder of it answers, or the OS cannot
/// say.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    let mut at = Some(dir);
    while let Some(place) = at {
        if let Ok(free) = crate::imp::fs::free_bytes_at(place) {
            return Some(free);
        }
        at = place.parent();
    }
    None
}

/// Makes `dir` a folder only the user `uid` may enter: made when it is not there, narrowed
/// when it is theirs and others may enter it. `Ok(false)`: `dir` is there but is not a folder
/// (a link is not followed) or belongs to another user; it is left as it is.
pub fn private_dir(dir: &Path, uid: u32) -> io::Result<bool> {
    crate::imp::fs::private_dir(dir, uid)
}

/// The bytes of a file name that a name made from a track's name may take: a file name holds
/// 255, and a number, an id and an ending go after it.
pub const NAME_BYTES: usize = 200;

/// `name` cut to at most [`NAME_BYTES`] bytes, between two characters, with no space or dot
/// left at its end.
pub fn cut_name(name: &str) -> &str {
    let mut end = name.len().min(NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].trim_end().trim_end_matches('.')
}

/// `name` (a song's or a track's, perhaps from a file made elsewhere) as one plain part of a
/// file name: `/`, `\`, NUL and control characters taken out, no space at either end, no
/// dot at the start or the end, cut by [`cut_name`]. It can be empty: the caller puts its own
/// name in then.
pub fn clean_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0') && !c.is_control())
        .collect();
    cut_name(kept.trim().trim_matches('.')).to_owned()
}

/// `name` is one part of a path that stays in its folder: not empty, not `.` or `..`, and
/// with no `/`, `\` or NUL.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oscrate-fs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_whole_write_takes_the_place_of_the_file_and_leaves_nothing_beside_it() {
        let dir = temp_dir("whole");
        let path = dir.join("a.json");
        write_whole(&path, b"one").unwrap();
        write_whole(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = (std::fs::read_dir(&dir).unwrap())
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.json"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_write_leaves_the_file_as_it_was_and_no_temporary_file() {
        let dir = temp_dir("failed");
        let path = dir.join("a.json");
        write_whole(&path, b"one").unwrap();
        // A folder in the file's place: the rename fails.
        let blocked = dir.join("b");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("x"), b"x").unwrap();
        let temp = dir.join(".b.new");
        assert!(write_whole_via(&blocked, &temp, b"two").is_err());
        assert!(!temp.exists());
        assert_eq!(std::fs::read(&path).unwrap(), b"one");
        assert!(write_whole(Path::new("/"), b"x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bare_name_syncs_the_current_folder() {
        assert_eq!(folder_of(Path::new("a.json")), Path::new("."));
        assert_eq!(folder_of(Path::new("/x/a.json")), Path::new("/x"));
    }

    #[test]
    fn the_free_room_is_asked_of_the_nearest_folder_there() {
        let dir = temp_dir("room");
        assert!(free_bytes(&dir.join("not/yet")).is_some());
        assert_eq!(free_bytes(Path::new("")), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_private_folder_is_this_users_and_closed() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = temp_dir("private");
        let me = std::fs::metadata(&dir).unwrap().uid();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o777;
        let place = dir.join("p");
        assert!(private_dir(&place, me).unwrap());
        assert_eq!(mode(&place), 0o700);
        std::fs::set_permissions(&place, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_dir(&place, me).unwrap());
        assert_eq!(mode(&place), 0o700);
        assert!(!private_dir(&place, me + 1).unwrap(), "another user's");
        let link = dir.join("link");
        std::os::unix::fs::symlink(&place, &link).unwrap();
        assert!(!private_dir(&link, me).unwrap(), "a link");
        std::fs::write(dir.join("file"), b"").unwrap();
        assert!(!private_dir(&dir.join("file"), me).unwrap(), "a file");
        assert!(private_dir(&dir.join("no/parent"), me).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_clean_name_is_one_plain_part_of_a_path_or_empty() {
        for (name, clean) in [
            ("Piano", "Piano"),
            ("  Lead 2 ", "Lead 2"),
            ("AC/DC", "ACDC"),
            ("a/../b", "a..b"),
            ("/etc/passwd", "etcpasswd"),
            ("C:\\x", "C:x"),
            ("..", ""),
            (".", ""),
            ("....", ""),
            ("", ""),
            (".hidden.", "hidden"),
            ("a\0b\nc\td", "abcd"),
        ] {
            assert_eq!(clean_name(name), clean, "{name:?}");
            let clean = clean_name(name);
            assert!(clean.is_empty() || is_plain_name(&clean), "{name:?}");
        }
        assert_eq!(clean_name(&"あ".repeat(100)), "あ".repeat(66));
    }

    #[test]
    fn a_plain_name_stays_in_its_folder() {
        for name in ["a", "a..b", "...", " x", "曲.wav"] {
            assert!(is_plain_name(name), "{name:?}");
        }
        for name in ["", ".", "..", "a/b", "/x", "a\\b", "a\0b"] {
            assert!(!is_plain_name(name), "{name:?}");
        }
    }
}
