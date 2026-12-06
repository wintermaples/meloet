use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::Duration;

pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

pub(crate) fn sync_file(path: &Path) -> io::Result<()> {
    fs::File::open(path)?.sync_all()
}

pub(crate) fn create_new(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// A rename is never held up by another process here: nothing to wait for.
pub(crate) fn rename(from: &Path, to: &Path, _: Duration) -> io::Result<()> {
    fs::rename(from, to)
}

/// Renames the new file over `path`; the inner result is always `Ok` (the folder's sync
/// follows in the shared part).
pub(crate) fn put_in_place(
    file: fs::File,
    temp: &Path,
    path: &Path,
    _like: &Path,
) -> io::Result<io::Result<()>> {
    drop(file);
    fs::rename(temp, path)?;
    Ok(Ok(()))
}

/// Gives `file` the permissions of `old`, and its group when this user may give it (the owner
/// stays this user). A file system that keeps no permissions (FAT, exFAT) is left as it is.
pub(crate) fn keep_mode(file: &fs::File, _: &Path, old: &fs::Metadata) {
    let Ok(new) = file.metadata() else {
        return;
    };
    if new.gid() != old.gid() {
        let _ = std::os::unix::fs::fchown(file, None, Some(old.gid()));
    }
    let mode = old.mode() & 0o777;
    if new.mode() & 0o777 != mode {
        let _ = file.set_permissions(fs::Permissions::from_mode(mode));
    }
}

pub(crate) fn free_bytes_at(place: &Path) -> io::Result<u64> {
    let s = rustix::fs::statvfs(place)?;
    Ok(s.f_bavail.saturating_mul(s.f_frsize))
}

/// A Linux file name holds any character but `/` and NUL.
pub(crate) fn may_hold(_: char) -> bool {
    true
}

pub(crate) fn may_end_with(_: char) -> bool {
    true
}

/// No name stands for a device here.
pub(crate) fn device_name(_: &str) -> Option<usize> {
    None
}

pub(crate) fn is_plain_here(_: &str) -> bool {
    true
}

/// Files here keep no mark of being elsewhere.
pub(crate) fn online_only(_: &fs::Metadata) -> bool {
    false
}

pub(crate) fn owner(path: &Path) -> io::Result<u32> {
    Ok(fs::symlink_metadata(path)?.uid())
}

/// An owner here is always a user, never a group that stands for one.
pub(crate) fn owned_elevated(_: &Path, _: u32) -> bool {
    false
}

pub(crate) fn private_dir(dir: &Path, uid: u32) -> io::Result<bool> {
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != uid {
        return Ok(false);
    }
    if meta.mode() & 0o777 != 0o700 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(true)
}
