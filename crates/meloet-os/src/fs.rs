//! Files that are always whole, folders whose changes reach the disk, the free room of a disk,
//! folders only this user may enter, names cut to fit a file name, and copies of files that
//! did not read.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How long a rename into place waits, at most, while another process has the file (or the
/// file it replaces) open for a moment: a virus scanner, the search indexer, a cloud folder's
/// sync. Only Windows waits (docs/architecture.md 14); the error it last gave comes back then.
pub const WAIT: Duration = Duration::from_millis(500);

/// Writes `bytes` as the whole of `path` (docs/architecture.md 14): into a [`NewFile`] beside
/// it, which then takes its place. A link at `path` stays a link: the file it points at is the
/// one replaced ([`real_path`]).
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut new = NewFile::create(&real_path(path)?)?;
    new.write_all(bytes)?;
    new.put()
}

/// Links followed in a row, at most (as many as Linux follows).
const MAX_LINKS: usize = 40;

/// `path`, or, when it is a symbolic link, the file it points at (through links in a row; that
/// file need not be there yet). Replacing this file keeps the link.
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..=MAX_LINKS {
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => {
                at = folder_of(&at).join(std::fs::read_link(&at)?);
            }
            _ => return Ok(at),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "too many links",
    ))
}

/// A new file's name while it is written: `.meloet-<process id>-<number>.<name>.tmp`. A name of
/// this shape is meloet's, so what a meloet that has ended left can be taken away.
const TEMP_PREFIX: &str = ".meloet-";
const TEMP_ENDING: &str = ".tmp";

/// A file written beside `path` under a name of its own, that takes the place of `path` whole
/// with [`NewFile::put`]. Dropped before that, it is removed and `path` is as it was.
pub struct NewFile {
    // Closed before the temporary file is removed: the fields drop in this order.
    file: File,
    temp: Temp,
    path: PathBuf,
    /// The file whose permissions the new file takes: the one it replaces, or the one of
    /// [`NewFile::keep_mode_of`].
    like: PathBuf,
}

/// Removes the file when dropped, unless it was put in place.
struct Temp {
    path: PathBuf,
    put: bool,
}

impl Drop for Temp {
    fn drop(&mut self) {
        if !self.put {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl NewFile {
    /// Begins the new file of `path` in its folder (a link at `path` is not followed; see
    /// [`real_path`]), with the permissions of the file there (a new one has what any new file
    /// has). What is at `path` must be a plain file, or nothing. What a meloet that has ended
    /// left there for this name is taken away first.
    pub fn create(path: &Path) -> io::Result<NewFile> {
        let Some(name) = path.file_name() else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no file name"));
        };
        let old = std::fs::metadata(path).ok();
        if old.as_ref().is_some_and(|m| !m.is_file()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a plain file",
            ));
        }
        let name = cut_name(&name.to_string_lossy()).to_owned();
        let dir = folder_of(path);
        remove_left(dir, &name);
        static NEXT: AtomicU32 = AtomicU32::new(0);
        for _ in 0..100 {
            let number = NEXT.fetch_add(1, Relaxed);
            let temp = dir.join(format!(
                "{TEMP_PREFIX}{}-{number}.{name}{TEMP_ENDING}",
                std::process::id()
            ));
            match crate::imp::fs::create_new(&temp) {
                Ok(file) => {
                    let temp = Temp {
                        path: temp,
                        put: false,
                    };
                    if let Some(old) = &old {
                        crate::imp::fs::keep_mode(&file, path, old);
                    }
                    return Ok(NewFile {
                        file,
                        temp,
                        path: path.to_path_buf(),
                        like: path.to_path_buf(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Gives the new file the permissions (and group) of the file at `like`, when it is there,
    /// in place of those of the file it replaces.
    pub fn keep_mode_of(&mut self, like: &Path) {
        if let Ok(meta) = std::fs::metadata(like) {
            crate::imp::fs::keep_mode(&self.file, like, &meta);
            self.like = like.to_path_buf();
        }
    }

    /// What is written so far reaches the disk.
    pub fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all()
    }

    /// Syncs the new file, renames it over `path` and syncs the folder (on Windows the file
    /// once more as well, after the rename). When only that last sync fails, the file is in
    /// place: that is said on stderr, not returned. On Windows a file someone else has open for
    /// a moment is waited for, up to [`WAIT`].
    pub fn put(self) -> io::Result<()> {
        let path = self.path.clone();
        if let Err(e) = self.place()? {
            eprintln!(
                "meloet: {} is written; its folder was not synced: {e}",
                path.display()
            );
        }
        Ok(())
    }

    /// As [`NewFile::put`], but a sync after the rename that fails is an error too: the file is
    /// in place then, and a power cut may still take the rename back.
    pub fn put_synced(self) -> io::Result<()> {
        self.place()?
    }

    /// Puts the file in place; the inner result is the syncs after the rename.
    fn place(self) -> io::Result<io::Result<()>> {
        let NewFile {
            file,
            mut temp,
            path,
            like,
        } = self;
        file.sync_all()?;
        let synced = crate::imp::fs::put_in_place(file, &temp.path, &path, &like)?;
        temp.put = true;
        Ok(synced.and_then(|()| sync_dir(folder_of(&path))))
    }
}

impl Write for NewFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Takes away the new files of `name` in `dir` whose meloet has ended.
fn remove_left(dir: &Path, name: &str) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = entry.file_name();
        if let Some((pid, of)) = new_file_parts(&file.to_string_lossy())
            && of == name
            && is_left_by(pid)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether `file`, the name of a [`NewFile`], was left by a meloet that has ended (so it may be
/// taken away). `None` when `file` is not such a name.
pub fn is_left_new_file(file: &str) -> Option<bool> {
    new_file_parts(file).map(|(pid, _)| is_left_by(pid))
}

fn is_left_by(pid: u32) -> bool {
    pid != std::process::id() && crate::process::is_gone(pid)
}

/// The process id in a [`NewFile`]'s name, and the name of the file it is for.
fn new_file_parts(file: &str) -> Option<(u32, &str)> {
    let middle = file.strip_prefix(TEMP_PREFIX)?.strip_suffix(TEMP_ENDING)?;
    let (pid, rest) = middle.split_once('-')?;
    let (number, name) = rest.split_once('.')?;
    let numbered = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    numbered.then_some((pid.parse().ok()?, name))
}

/// The renames and new names in `dir` reach the disk. On Windows the folder is flushed, which
/// Windows does not document for a folder; a file system that cannot flush one counts as done.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    crate::imp::fs::sync_dir(dir)
}

/// What is written in the file at `path` reaches the disk. On Windows the file is opened to be
/// written to (to append, so nothing in it changes); a read-only file loses its read-only mark
/// for the moment of the flush.
pub fn sync_file(path: &Path) -> io::Result<()> {
    crate::imp::fs::sync_file(path)
}

/// Renames `from` to `to`, over a file there, as `std::fs::rename` does; a link at `from` is
/// renamed itself. On Windows a read-only file at `to` is replaced too, and a name someone else
/// has open for a moment is waited for, up to [`WAIT`].
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    rename_waiting(from, to, WAIT)
}

/// [`rename`], waiting up to `wait` in place of [`WAIT`] (a folder of fresh files may be read
/// whole by a virus scanner first).
pub fn rename_waiting(from: &Path, to: &Path, wait: Duration) -> io::Result<()> {
    crate::imp::fs::rename(from, to, wait)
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
/// (a link is not followed) or belongs to another user; it is left as it is. On Windows a
/// folder of the Administrators group that lets no one else in is this user's too.
pub fn private_dir(dir: &Path, uid: u32) -> io::Result<bool> {
    crate::imp::fs::private_dir(dir, uid)
}

/// The number of the user who owns what is at `path` (a link itself, not followed), as
/// [`crate::user::id`] numbers users.
pub fn owner(path: &Path) -> io::Result<u32> {
    crate::imp::fs::owner(path)
}

/// Whether what is at `path` (a link itself, not followed) is the user `uid`'s though its owner
/// is not: on Windows, `uid` is this user and the owner is the Administrators group, which owns
/// what this user's processes make while they run elevated. Only for what is inside a folder
/// [`private_dir`] took for this user: no one but an administrator or the system can have put
/// anything of the group's there, and either may take it away anyway. `false` when the owner
/// cannot be read; always `false` on Linux.
pub fn owned_elevated(path: &Path, uid: u32) -> bool {
    crate::imp::fs::owned_elevated(path, uid)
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
    name[..end].trim_end_matches(space_or_dot)
}

fn space_or_dot(c: char) -> bool {
    c == '.' || c.is_whitespace()
}

/// `name` (a song's or a track's, perhaps from a file made elsewhere) as one plain part of a
/// file name, the one rule for every file or folder named after a name: a character a file
/// name cannot hold made `_` (`/`, `\` and control characters, NUL among them; on Windows also
/// `<>:"|?*`), no space or dot at either end, cut by [`cut_name`]; on
/// Windows a device name (`CON`, `nul.x`) gets `_` after it. It can be empty: the caller puts
/// its own name in then.
pub fn clean_name(name: &str) -> String {
    let marked: String = name
        .trim()
        .chars()
        .map(|c| if may_hold(c) { c } else { '_' })
        .collect();
    not_a_device(cut_name(marked.trim_start_matches(space_or_dot)))
}

/// Whether one part of a file name may hold `c`: not `/`, `\` or a control character; on
/// Windows also none of `<>:"|?*`.
pub fn may_hold(c: char) -> bool {
    !matches!(c, '/' | '\\') && !c.is_control() && crate::imp::fs::may_hold(c)
}

/// Whether one part of a path may end with `c` and keep its name: on Windows not a space or a
/// dot, which Windows takes off.
pub fn may_end_with(c: char) -> bool {
    crate::imp::fs::may_end_with(c)
}

/// `name`, with `_` after it where Windows would take it for a device (`CON`, `nul.txt`:
/// `CON_`, `nul_.txt`); as it is on Linux.
pub fn not_a_device(name: &str) -> String {
    let mut name = name.to_owned();
    if let Some(end) = crate::imp::fs::device_name(&name) {
        name.insert(end, '_');
    }
    name
}

/// `name` is one part of a path that stays in its folder and names what it says: not empty,
/// not `.` or `..`, and with no `/`, `\` or NUL; on Windows also none of `<>:"|?*` (`C:x`
/// would leave the folder), no space or dot at its end, and no device name.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
        && crate::imp::fs::is_plain_here(name)
}

/// Whether the file `meta` is of (from `std::fs::metadata` or a folder's entry) has its bytes
/// elsewhere until it is read: a OneDrive file that is "online only" on Windows. Reading it
/// waits while Windows fetches it, or fails without a network. Always `false` on Linux.
pub fn online_only(meta: &std::fs::Metadata) -> bool {
    crate::imp::fs::online_only(meta)
}

/// The file at `path` as `read` takes its text. A file that is there but does not read (not
/// UTF-8, or `read` gives `None`: broken, of another version) is copied beside it first
/// ([`keep_copy`], stamped with the time now), since the next save writes over it; that is said
/// on stderr. A missing or empty file gives `None` and no copy. A file that is there but cannot
/// be read (no permission …) gives `None` too, and [`write_back`] leaves it as it is while this
/// meloet runs (said on stderr once).
pub fn read_or_keep<T>(path: &Path, read: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            let mut not_read = NOT_READ.lock().unwrap_or_else(PoisonError::into_inner);
            if !not_read.iter().any(|p| p == path) {
                not_read.push(path.to_path_buf());
                eprintln!(
                    "meloet: {} cannot be read ({e}); it is not written while meloet runs",
                    path.display()
                );
            }
            return None;
        }
    };
    let value = std::str::from_utf8(&bytes).ok().and_then(read);
    if value.is_none() && !bytes.is_empty() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        match keep_copy(path, &utc_stamp(now.map_or(0, |d| d.as_secs()))) {
            Ok(Some(copy)) => eprintln!(
                "meloet: {} does not read; a copy is kept as {}",
                path.display(),
                copy.display()
            ),
            Ok(None) => {}
            Err(e) => eprintln!("meloet: {} does not read; no copy: {e}", path.display()),
        }
    }
    value
}

/// The files [`read_or_keep`] found but could not read.
static NOT_READ: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// [`write_whole`], for a file [`read_or_keep`] reads: one that was there but could not be read
/// is not written while this meloet runs (what is in it is not known), and that is no error.
pub fn write_back(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let not_read = NOT_READ.lock().unwrap_or_else(PoisonError::into_inner);
    if not_read.iter().any(|p| p == path) {
        return Ok(());
    }
    drop(not_read);
    write_whole(path, bytes)
}

/// Keeps a copy of the file at `path` beside it, synced, with its permissions:
/// `<stem>.unread-<stamp>.<ending>` (`settings.unread-20261204-101500.json`; " 2", " 3", … when
/// the name is taken). `Ok(None)`, and no copy, when a copy kept so already holds the same bytes.
pub fn keep_copy(path: &Path, stamp: &str) -> io::Result<Option<PathBuf>> {
    let bytes = std::fs::read(path)?;
    let dir = folder_of(path);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = (path.extension()).map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let head = format!("{stem}.unread-");
    let kept_already = (std::fs::read_dir(dir).into_iter().flatten().flatten()).any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        name.starts_with(&head)
            && name.ends_with(&ending)
            && (entry.metadata()).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
            && std::fs::read(entry.path()).is_ok_and(|kept| kept == bytes)
    });
    if kept_already {
        return Ok(None);
    }
    for n in 1u32.. {
        let copy = dir.join(match n {
            1 => format!("{head}{stamp}{ending}"),
            _ => format!("{head}{stamp} {n}{ending}"),
        });
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Ok(old) = std::fs::metadata(path) {
            crate::imp::fs::keep_mode(&file, path, &old);
        }
        if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(&copy);
            return Err(e);
        }
        let _ = sync_dir(dir);
        return Ok(Some(copy));
    }
    unreachable!("u32 names run out")
}

/// `YYYYMMDD-HHMMSS` in UTC, of `secs` since 1970.
pub fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Howard Hinnant's days-from-civil, backwards.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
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
    fn what_this_user_makes_is_owned_by_this_user() {
        let dir = temp_dir("owner");
        let file = dir.join("a");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(owner(&file).unwrap(), crate::user::id());
        assert_eq!(owner(&dir).unwrap(), crate::user::id());
        assert!(owner(&dir.join("missing")).is_err());
        for path in [&file, &dir, &dir.join("missing")] {
            assert!(!owned_elevated(path, crate::user::id()), "{path:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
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
        assert!(write_whole(&blocked, b"two").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"one");
        assert_eq!(names_in(&dir), ["a.json", "b"]);
        assert!(write_whole(Path::new("/"), b"x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn two_writers_at_once_never_mix_their_bytes_and_leave_no_temporary_file() {
        let dir = temp_dir("two-writers");
        let path = dir.join("settings.json");
        let one = "1".repeat(3000).into_bytes();
        let two = "2".repeat(2000).into_bytes();
        write_whole(&path, &one).unwrap();
        let writer = |bytes: Vec<u8>| {
            let path = path.clone();
            std::thread::spawn(move || {
                for _ in 0..200 {
                    write_whole(&path, &bytes).unwrap();
                }
            })
        };
        let writers = [writer(one.clone()), writer(two.clone())];
        while !writers.iter().all(|w| w.is_finished()) {
            let read = std::fs::read(&path).unwrap();
            assert!(read == one || read == two, "{} bytes, mixed", read.len());
        }
        for w in writers {
            w.join().unwrap();
        }
        let read = std::fs::read(&path).unwrap();
        assert!(read == one || read == two);
        assert_eq!(names_in(&dir), ["settings.json"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_of_the_person_named_like_a_temporary_file_is_left_alone() {
        let dir = temp_dir("persons-tmp");
        let path = dir.join("meloet.json");
        std::fs::write(dir.join("meloet.json.tmp"), b"mine").unwrap();
        write_whole(&path, b"settings").unwrap();
        assert_eq!(std::fs::read(dir.join("meloet.json.tmp")).unwrap(), b"mine");
        assert_eq!(std::fs::read(&path).unwrap(), b"settings");
        assert_eq!(names_in(&dir), ["meloet.json", "meloet.json.tmp"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_stays_a_link_and_the_file_it_points_at_takes_the_bytes() {
        use std::os::unix::fs::symlink;
        let dir = temp_dir("link");
        let (conf, real) = (dir.join("conf"), dir.join("dotfiles"));
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("settings.json"), b"old").unwrap();
        let is_link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
        let path = conf.join("settings.json");
        symlink("../dotfiles/settings.json", &path).unwrap();
        write_whole(&path, b"new").unwrap();
        assert!(is_link(&path));
        assert_eq!(std::fs::read(real.join("settings.json")).unwrap(), b"new");
        assert_eq!(names_in(&conf), ["settings.json"]);
        assert_eq!(names_in(&real), ["settings.json"]);

        // A link to a link: the last file takes the bytes, both links stay.
        let first = conf.join("first.json");
        symlink(&path, &first).unwrap();
        write_whole(&first, b"newer").unwrap();
        assert!(is_link(&first) && is_link(&path));
        assert_eq!(std::fs::read(real.join("settings.json")).unwrap(), b"newer");

        // A link to a file not there yet: the file is made where the link points.
        let dangling = conf.join("macros.json");
        symlink(real.join("macros.json"), &dangling).unwrap();
        write_whole(&dangling, b"made").unwrap();
        assert!(is_link(&dangling));
        assert_eq!(std::fs::read(real.join("macros.json")).unwrap(), b"made");

        // A link to what is not a plain file is refused: nothing is put in its place.
        for (name, to) in [("null.json", Path::new("/dev/null")), ("dir.json", &real)] {
            symlink(to, conf.join(name)).unwrap();
            assert!(write_whole(&conf.join(name), b"x").is_err(), "{name}");
            assert!(is_link(&conf.join(name)));
        }
        assert!(!std::fs::metadata("/dev/null").unwrap().is_file());

        // Links in a row are followed as far as Linux follows them; a loop is refused.
        let chain = dir.join("chain");
        std::fs::create_dir(&chain).unwrap();
        std::fs::write(chain.join("0"), b"").unwrap();
        for n in 1..=MAX_LINKS + 1 {
            symlink((n - 1).to_string(), chain.join(n.to_string())).unwrap();
        }
        write_whole(&chain.join(MAX_LINKS.to_string()), b"far").unwrap();
        assert_eq!(std::fs::read(chain.join("0")).unwrap(), b"far");
        assert!(write_whole(&chain.join((MAX_LINKS + 1).to_string()), b"x").is_err());
        let (a, b) = (conf.join("a.json"), conf.join("b.json"));
        symlink(&b, &a).unwrap();
        symlink(&a, &b).unwrap();
        assert!(write_whole(&a, b"x").is_err());
        let names = names_in(&conf);
        assert_eq!(
            names.len(),
            7,
            "nothing but the links and the file: {names:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_permissions_of_the_file_it_replaces_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("mode");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let path = dir.join("private.json");
        std::fs::write(&path, b"old").unwrap();
        for kept in [0o600, 0o640, 0o444] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(kept)).unwrap();
            write_whole(&path, b"new").unwrap();
            assert_eq!(mode(&path), kept, "{kept:o}");
            assert_eq!(std::fs::read(&path).unwrap(), b"new");
        }
        // While it is written, too: what is in it is never open to more people.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut new = NewFile::create(&path).unwrap();
        new.write_all(b"secret").unwrap();
        assert_eq!(mode(&new.temp.path), 0o600);
        new.put().unwrap();
        // And a copy kept of it.
        let copy = keep_copy(&path, "20261204-101500").unwrap().unwrap();
        assert_eq!(mode(&copy), 0o600);
        // A new file has what any new file of this user has.
        std::fs::write(dir.join("plain"), b"").unwrap();
        write_whole(&dir.join("fresh.json"), b"x").unwrap();
        assert_eq!(mode(&dir.join("fresh.json")), mode(&dir.join("plain")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_write_that_stops_halfway_leaves_the_old_bytes_and_no_temporary_file() {
        let dir = temp_dir("halfway");
        let path = dir.join("a.json");
        write_whole(&path, b"old").unwrap();
        // As a full disk stops `write_all`: the new file is dropped before it is put.
        let mut new = NewFile::create(&path).unwrap();
        new.write_all(b"ha").unwrap();
        assert_eq!(
            names_in(&dir).len(),
            2,
            "the new file is beside the old one"
        );
        drop(new);
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(names_in(&dir), ["a.json"]);

        // The rename fails: a folder with a file in it has the name.
        let blocked = dir.join("b");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("x"), b"x").unwrap();
        assert!(write_whole(&blocked, b"two").is_err());
        assert_eq!(names_in(&dir), ["a.json", "b"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_meloet_that_ended_left_beside_the_file_is_taken_away_at_the_next_write() {
        let dir = temp_dir("left");
        let gone = {
            let mut child = std::process::Command::new("true").spawn().unwrap();
            let pid = child.id();
            child.wait().unwrap();
            pid
        };
        let me = std::process::id();
        let left = format!(".meloet-{gone}-7.a.json.tmp");
        let running = format!(".meloet-{me}-999999.a.json.tmp");
        let other_file = format!(".meloet-{gone}-7.b.json.tmp");
        for name in [&left, &running, &other_file] {
            std::fs::write(dir.join(name), b"half").unwrap();
        }
        write_whole(&dir.join("a.json"), b"x").unwrap();
        let names = names_in(&dir);
        assert!(!names.contains(&left), "{names:?}");
        assert!(
            names.contains(&running) && names.contains(&other_file),
            "{names:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_cannot_be_synced_does_not_fail_a_write_that_is_in_place() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("no-sync");
        let closed = dir.join("closed");
        std::fs::create_dir(&closed).unwrap();
        let path = closed.join("a.json");
        std::fs::write(&path, b"old").unwrap();
        // Names can be made and renamed in it, but it cannot be opened to be synced.
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o300)).unwrap();
        let written = write_whole(&path, b"new");
        // Unless it is asked for: the file is in place all the same.
        let synced = NewFile::create(&path).and_then(|mut new| {
            new.write_all(b"newer")?;
            new.put_synced()
        });
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
        written.unwrap();
        assert!(synced.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"newer");
        assert_eq!(names_in(&closed), ["a.json"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_that_cannot_be_read_is_not_written_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("not-read");
        let (path, other) = (dir.join("a.json"), dir.join("b.json"));
        std::fs::write(&path, b"7").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_ok() {
            // Running as root: permissions do not stop anything.
            return;
        }
        let number = |text: &str| text.trim().parse::<u32>().ok();
        assert_eq!(read_or_keep(&path, number), None);
        write_back(&path, b"0").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"7");
        // Not even once it reads again: this meloet holds what it had when it started.
        assert_eq!(read_or_keep(&path, number), Some(7));
        write_back(&path, b"0").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"7");
        // Another file is written back as ever.
        assert_eq!(read_or_keep(&other, number), None);
        write_back(&other, b"1").unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"1");
        assert_eq!(names_in(&dir), ["a.json", "b.json"]);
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
            ("AC/DC", "AC_DC"),
            ("a/../b", "a_.._b"),
            ("/etc/passwd", "_etc_passwd"),
            ("a\\b", "a_b"),
            ("/", "_"),
            ("..", ""),
            (".", ""),
            ("....", ""),
            ("", ""),
            (".hidden.", "hidden"),
            ("a\0b\nc\td", "a_b_c_d"),
            ("\tPad\n", "Pad"),
            ("曲？", "曲？"),
            ("CONSOLE", "CONSOLE"),
            ("COM10", "COM10"),
            ("Waiting . . .", "Waiting"),
            ("デモ . .", "デモ"),
            (". デモ", "デモ"),
            (" . a. . ", "a"),
            ("a. . b", "a. . b"),
            (". . .", ""),
        ] {
            assert_eq!(clean_name(name), clean, "{name:?}");
        }
        for (name, cut) in [("a . .", "a"), ("a. . ", "a"), (". a", ". a"), ("a", "a")] {
            assert_eq!(cut_name(name), cut, "{name:?}");
        }
        let long = format!("{} . x", "a".repeat(NAME_BYTES - 3));
        assert_eq!(cut_name(&long), "a".repeat(NAME_BYTES - 3));
        #[cfg(target_os = "linux")]
        let here = [
            ("C:\\x", "C:_x"),
            ("a?b <c>", "a?b <c>"),
            ("CON", "CON"),
            ("nul.mix", "nul.mix"),
        ];
        #[cfg(windows)]
        let here = [
            ("C:\\x", "C__x"),
            ("a?b <c>", "a_b _c_"),
            ("  \"Lead\": 2|3*  ", "_Lead__ 2_3_"),
            ("?", "_"),
            ("CON", "CON_"),
            ("con .", "con_"),
            ("nul.mix", "nul_.mix"),
            ("Aux.tar.gz", "Aux_.tar.gz"),
            ("COM1", "COM1_"),
            ("lpt²", "lpt²_"),
            ("prn ", "prn_"),
            ("CON 2", "CON 2"),
        ];
        for (name, clean) in here {
            assert_eq!(clean_name(name), clean, "{name:?}");
        }
        for name in [
            "Piano",
            "AC/DC",
            "a/../b",
            "C:\\x",
            ".hidden.",
            "a?b <c>",
            "CON",
            "nul.mix",
            "COM1 ",
            "con .",
            "曲？",
            "",
            "Waiting . . .",
            ". デモ",
        ] {
            let clean = clean_name(name);
            assert!(clean.is_empty() || is_plain_name(&clean), "{name:?}");
        }
        assert_eq!(clean_name(&"あ".repeat(100)), "あ".repeat(66));
    }

    #[test]
    fn an_unread_file_is_kept_once_for_the_same_bytes() {
        let dir = temp_dir("keep");
        let path = dir.join("settings.json");
        std::fs::write(&path, b"{\"version\": 99}").unwrap();
        let stamp = "20261204-101500";
        let first = keep_copy(&path, stamp).unwrap().unwrap();
        assert_eq!(first, dir.join("settings.unread-20261204-101500.json"));
        assert_eq!(std::fs::read(&first).unwrap(), b"{\"version\": 99}");
        assert_eq!(
            keep_copy(&path, stamp).unwrap(),
            None,
            "the same bytes again"
        );
        assert_eq!(keep_copy(&path, "20261205-000000").unwrap(), None);

        std::fs::write(&path, b"{").unwrap();
        let second = keep_copy(&path, stamp).unwrap().unwrap();
        assert_eq!(second, dir.join("settings.unread-20261204-101500 2.json"));
        assert_eq!(std::fs::read(&second).unwrap(), b"{");
        assert_eq!(keep_copy(&path, stamp).unwrap(), None);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{",
            "the file itself is left"
        );

        // Another file's copies are not this one's.
        let other = dir.join("macros.json");
        std::fs::write(&other, b"{").unwrap();
        let kept = keep_copy(&other, stamp).unwrap().unwrap();
        assert_eq!(kept, dir.join("macros.unread-20261204-101500.json"));
        assert!(keep_copy(&dir.join("missing.json"), stamp).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_does_not_read_is_kept_and_one_that_reads_is_not() {
        let dir = temp_dir("read-or-keep");
        let path = dir.join("a.json");
        let number = |text: &str| text.trim().parse::<u32>().ok();
        assert_eq!(read_or_keep(&path, number), None, "no file");
        for (bytes, read) in [(&b""[..], None), (b"7\n", Some(7))] {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(read_or_keep(&path, number), read);
        }
        assert_eq!(names_in(&dir), ["a.json"], "nothing to keep");
        for bytes in [&b"seven"[..], b"\xff7"] {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(read_or_keep(&path, number), None);
            assert_eq!(read_or_keep(&path, number), None);
        }
        let kept: Vec<_> = (names_in(&dir).into_iter())
            .filter(|n| n.starts_with("a.unread-") && n.ends_with(".json"))
            .collect();
        assert_eq!(kept.len(), 2, "one copy of each: {kept:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_stamp_is_the_utc_date_and_time() {
        assert_eq!(utc_stamp(0), "19700101-000000");
        assert_eq!(utc_stamp(1_794_750_060), "20261115-134100");
        assert_eq!(utc_stamp(951_782_400), "20000229-000000");
    }

    #[test]
    fn a_plain_name_stays_in_its_folder() {
        for name in ["a", "a..b", " x", "曲.wav", "CONSOLE.wav", "COM0"] {
            assert!(is_plain_name(name), "{name:?}");
        }
        for name in ["", ".", "..", "a/b", "/x", "a\\b", "a\0b"] {
            assert!(!is_plain_name(name), "{name:?}");
        }
        // What Windows reads as another name, a drive, a stream or a device.
        let elsewhere = [
            "...",
            ".. ",
            "a.",
            "a ",
            "C:x.wav",
            "a.wav:s",
            "a?",
            "a*",
            "<a>",
            "a|b",
            "\"a\"",
            "CON",
            "nul.wav",
            "Com3.tar.gz",
            "LPT¹",
            "aux .wav",
        ];
        for name in elsewhere {
            assert_eq!(is_plain_name(name), cfg!(target_os = "linux"), "{name:?}");
        }
    }

    #[test]
    fn a_file_here_is_not_online_only() {
        let dir = temp_dir("online");
        let path = dir.join("a.wav");
        std::fs::write(&path, b"x").unwrap();
        assert!(!online_only(&std::fs::metadata(&path).unwrap()));
        let entry = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap();
        assert!(!online_only(&entry.metadata().unwrap()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
