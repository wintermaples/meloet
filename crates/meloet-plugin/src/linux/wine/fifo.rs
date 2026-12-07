//! The FIFOs meloet and a host process under Wine wake each other through
//! (`super::wake`), in a folder of their own that only this user enters:
//! `$XDG_RUNTIME_DIR/meloet/wine-<tag>/`, or `<temp>/meloet-wine-<uid>/wine-<tag>/` where
//! the PC has no folder for running programs.
//!
//! ```text
//! bell          rung by meloet for the host's audio threads
//! done-<slot>   one for each slot: rung by the host for the engine thread at that slot
//! ```
//!
//! meloet holds every FIFO open for reading and writing, so an open by the host never waits
//! for the other end and no end ever sees the other one gone. The folder is only how the host
//! finds them: once it opened them the folder is removed, and the FIFOs live on as long as
//! their descriptors.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

/// What a folder's name begins with, before the id of the meloet that made it.
const PREFIX: &str = "wine-meloet-plughost-";

pub(crate) struct FifoSet {
    /// The folder, while it is there. Never asked for on an audio thread.
    dir: Mutex<Option<PathBuf>>,
    pub(crate) bell: OwnedFd,
    pub(crate) done: Box<[OwnedFd]>,
}

impl FifoSet {
    /// A new folder with `bell` and `done-0` to `done-<slots - 1>`, all open.
    pub(crate) fn make(slots: u32) -> io::Result<FifoSet> {
        FifoSet::make_in(&root()?, slots)
    }

    fn make_in(root: &Path, slots: u32) -> io::Result<FifoSet> {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        // No two alike in this process, and with its id none like another process's that
        // runs now; the clock tells it from one of a process that had the id before.
        let dir = root.join(format!(
            "{PREFIX}{:x}-{:x}-{:x}",
            std::process::id(),
            SERIAL.fetch_add(1, Relaxed),
            meloet_os::clock::monotonic_ns()
        ));
        // Fails when the folder is there already: it is somebody else's.
        DirBuilder::new().mode(0o700).create(&dir)?;
        let opened = (|| {
            Ok(FifoSet {
                dir: Mutex::new(None),
                bell: fifo(&dir.join("bell"))?,
                done: (0..slots)
                    .map(|slot| fifo(&dir.join(format!("done-{slot}"))))
                    .collect::<io::Result<_>>()?,
            })
        })();
        match opened {
            Ok(set) => {
                *set.dir.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir);
                Ok(set)
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    /// The folder, until [`FifoSet::forget`].
    pub(crate) fn dir(&self) -> Option<PathBuf> {
        self.dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Removes the folder. What is open stays open.
    pub(crate) fn forget(&self) {
        let dir = self
            .dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(dir) = dir {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

impl Drop for FifoSet {
    fn drop(&mut self) {
        self.forget();
    }
}

/// Makes a FIFO only this user opens, and opens it. Reading and writing: the open does not
/// wait for another end. Non-blocking: neither a write into a full FIFO nor a read of an
/// empty one keeps an audio thread.
fn fifo(path: &Path) -> io::Result<OwnedFd> {
    let name = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    // SAFETY: a valid C string; the result is checked.
    if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    Ok(file.into())
}

/// The folder the folders go in, made when it is not there.
fn root() -> io::Result<PathBuf> {
    let uid = meloet_os::user::id();
    let root = match meloet_os::dirs::runtime_dir() {
        Some(runtime) => runtime.join("meloet"),
        None => temp_root(uid),
    };
    if !meloet_os::fs::private_dir(&root, uid)? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a folder of this user", root.display()),
        ));
    }
    Ok(root)
}

fn temp_root(uid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("meloet-wine-{uid}"))
}

/// Removes what host processes under Wine of a meloet that is no longer running left behind.
pub fn sweep_stale() -> io::Result<()> {
    let uid = meloet_os::user::id();
    let roots = [
        meloet_os::dirs::runtime_dir().map(|runtime| runtime.join("meloet")),
        Some(temp_root(uid)),
    ];
    let mut result = Ok(());
    for root in roots.into_iter().flatten() {
        // Only in a folder that is this user's: nobody else can have put anything there.
        let ours = fs::symlink_metadata(&root).is_ok_and(|meta| meta.is_dir())
            && meloet_os::fs::owner(&root).is_ok_and(|owner| owner == uid);
        if ours {
            result = result.and(sweep(&root));
        }
    }
    result
}

/// Removes the folders in `root` whose maker is gone. The first error, after trying all.
fn sweep(root: &Path) -> io::Result<()> {
    let mut result = Ok(());
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let gone = entry
            .file_name()
            .to_str()
            .and_then(maker)
            .is_some_and(meloet_os::process::is_gone);
        if gone && entry.file_type()?.is_dir() {
            result = result.and(fs::remove_dir_all(entry.path()));
        }
    }
    result
}

/// The process id in the name of a folder made here.
fn maker(name: &str) -> Option<u32> {
    let mut parts = name.strip_prefix(PREFIX)?.split('-');
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    // The serial and the clock follow, and nothing more.
    (parts.count() == 2).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o7777
    }

    #[test]
    fn the_folder_is_private_and_holds_a_bell_and_a_fifo_for_each_slot() {
        let root = meloet_testkit::temp_dir("wine-fifo-made");
        let set = FifoSet::make_in(&root, 3).unwrap();
        let dir = set.dir().unwrap();
        assert_eq!(dir.parent(), Some(root.as_path()));
        assert_eq!(
            maker(dir.file_name().unwrap().to_str().unwrap()),
            Some(std::process::id())
        );
        assert_eq!(mode(&dir), 0o700);
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["bell", "done-0", "done-1", "done-2"]);
        for name in names {
            let path = dir.join(name);
            assert!(fs::symlink_metadata(&path).unwrap().file_type().is_fifo());
            assert_eq!(mode(&path), 0o600);
        }
        assert_eq!(set.done.len(), 3);
        // Another of the same process is another folder.
        let other = FifoSet::make_in(&root, 1).unwrap();
        assert_ne!(other.dir(), Some(dir));
    }

    #[test]
    fn forgetting_and_dropping_remove_the_folder_and_keep_what_is_open() {
        let root = meloet_testkit::temp_dir("wine-fifo-gone");
        let set = FifoSet::make_in(&root, 2).unwrap();
        let dir = set.dir().unwrap();
        set.forget();
        assert!(!dir.exists());
        assert_eq!(set.dir(), None);
        set.forget();
        // The FIFO is still one: what is written is read.
        let mut bell = fs::File::from(set.bell.try_clone().unwrap());
        io::Write::write_all(&mut bell, &[7]).unwrap();
        let mut byte = [0];
        io::Read::read_exact(&mut bell, &mut byte).unwrap();
        assert_eq!(byte, [7]);

        let set = FifoSet::make_in(&root, 2).unwrap();
        let dir = set.dir().unwrap();
        assert!(dir.join("done-1").exists());
        drop(set);
        assert!(!dir.exists());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn a_sweep_removes_only_the_folders_of_a_meloet_that_is_gone() {
        let root = meloet_testkit::temp_dir("wine-fifo-sweep");
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        let gone_pid = ended.id();
        ended.wait().unwrap();

        let gone = root.join(format!("{PREFIX}{gone_pid:x}-0-1f"));
        fs::create_dir(&gone).unwrap();
        drop(fifo(&gone.join("bell")).unwrap());
        drop(fifo(&gone.join("done-0")).unwrap());
        let live = FifoSet::make_in(&root, 1).unwrap();
        let not_ours = [
            root.join("wine-other"),
            root.join(format!("{PREFIX}{gone_pid:x}")),
            root.join(format!("{PREFIX}{gone_pid:x}-0-1-2")),
            root.join(format!("{PREFIX}zz-0-1")),
        ];
        for dir in &not_ours {
            fs::create_dir(dir).unwrap();
        }
        // A file with the name of a folder made here is not one.
        let file = root.join(format!("{PREFIX}{gone_pid:x}-1-1f"));
        fs::write(&file, b"").unwrap();

        sweep(&root).unwrap();
        assert!(!gone.exists());
        assert!(live.dir().unwrap().join("bell").exists());
        assert!(not_ours.iter().all(|dir| dir.exists()));
        assert!(file.exists());
        // Nothing left to remove is no error, and neither is the real place.
        sweep(&root).unwrap();
        sweep_stale().unwrap();
        assert!(live.dir().unwrap().join("done-0").exists());
    }

    #[test]
    fn the_real_place_is_a_private_folder_of_this_user() {
        let set = FifoSet::make(1).unwrap();
        let dir = set.dir().unwrap();
        let root = dir.parent().unwrap();
        assert_eq!(mode(root), 0o700);
        assert_eq!(meloet_os::fs::owner(root).unwrap(), meloet_os::user::id());
        assert_eq!(mode(&dir), 0o700);
        sweep_stale().unwrap();
        assert!(dir.join("bell").exists());
    }
}
