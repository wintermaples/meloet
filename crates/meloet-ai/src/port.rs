//! The socket in `$XDG_RUNTIME_DIR/meloet/` (the PC's place for one user's running
//! programs). The folder is 0700 and the socket 0600; who connects is checked again by uid.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use meloet_os::socket::SocketFile;

use crate::os::port::Socket;

pub const DIR: &str = "meloet";
pub const SOCKET: &str = "ai.sock";

#[derive(Debug)]
pub enum OpenError {
    /// No `XDG_RUNTIME_DIR`.
    NoPlace,
    /// Another meloet answers on the socket.
    InUse,
    /// The folder is not ours, or is not a folder.
    NotOurs(PathBuf),
    Io(io::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NoPlace => write!(f, "XDG_RUNTIME_DIR is not set"),
            OpenError::InUse => write!(f, "another meloet has the socket"),
            OpenError::NotOurs(p) => write!(f, "{} is not a folder of this user", p.display()),
            OpenError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<io::Error> for OpenError {
    fn from(e: io::Error) -> OpenError {
        OpenError::Io(e)
    }
}

/// The folder, made 0700 when it is not there, and narrowed to 0700 when it is ours.
fn prepare_dir(dir: &Path, uid: u32) -> Result<(), OpenError> {
    match meloet_os::fs::private_dir(dir, uid)? {
        true => Ok(()),
        false => Err(OpenError::NotOurs(dir.to_path_buf())),
    }
}

/// A socket left by a meloet that ended without taking it away is removed, but only when
/// nobody answers on it.
fn clear_stale(path: &Path) -> Result<(), OpenError> {
    match crate::os::port::connect(path) {
        Ok(()) => Err(OpenError::InUse),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            eprintln!("meloet: removing the AI socket left at {}", path.display());
            fs::remove_file(path)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

/// Binds `<runtime>/meloet/ai.sock`, only for this user and not blocking.
pub fn open(runtime: Option<&Path>, uid: u32) -> Result<(Socket, SocketFile), OpenError> {
    let runtime = runtime.ok_or(OpenError::NoPlace)?;
    let dir = runtime.join(DIR);
    prepare_dir(&dir, uid)?;
    let path = dir.join(SOCKET);
    clear_stale(&path)?;
    let socket = crate::os::port::bind(&path)?;
    let bound = SocketFile::of(&path)?;
    Ok((socket, bound))
}

pub fn my_uid() -> u32 {
    meloet_os::user::id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_place_no_socket() {
        assert!(matches!(open(None, my_uid()), Err(OpenError::NoPlace)));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("k10ai-port-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    #[test]
    fn the_folder_and_the_socket_are_this_users_only() {
        let runtime = scratch("modes");
        let (_listener, bound) = open(Some(&runtime), my_uid()).unwrap();
        assert_eq!(mode(&runtime.join(DIR)), 0o700);
        assert_eq!(mode(bound.path()), 0o600);
        bound.remove();
        assert!(!bound.path().exists());

        // A folder that is there and too open is narrowed.
        fs::set_permissions(runtime.join(DIR), fs::Permissions::from_mode(0o755)).unwrap();
        let (_listener, bound) = open(Some(&runtime), my_uid()).unwrap();
        assert_eq!(mode(&runtime.join(DIR)), 0o700);
        bound.remove();
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_folder_of_someone_else_is_not_used() {
        let runtime = scratch("other");
        assert!(matches!(
            open(Some(&runtime), my_uid() + 1),
            Err(OpenError::NotOurs(_))
        ));
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_link_in_place_of_the_folder_is_not_followed() {
        let runtime = scratch("link");
        let elsewhere = scratch("link-target");
        std::os::unix::fs::symlink(&elsewhere, runtime.join(DIR)).unwrap();
        assert!(matches!(
            open(Some(&runtime), my_uid()),
            Err(OpenError::NotOurs(_))
        ));
        let _ = fs::remove_dir_all(runtime);
        let _ = fs::remove_dir_all(elsewhere);
    }

    #[test]
    fn a_left_socket_goes_and_a_live_one_stays() {
        let runtime = scratch("stale");
        let (listener, first) = open(Some(&runtime), my_uid()).unwrap();
        // A second meloet finds the first one answering.
        assert!(matches!(
            open(Some(&runtime), my_uid()),
            Err(OpenError::InUse)
        ));
        // The first one ends without taking its file away.
        drop(listener);
        assert!(first.path().exists());
        // A second name keeps the old file's inode in use, so the new file cannot get the same one.
        fs::hard_link(first.path(), runtime.join("kept")).unwrap();
        let (_listener, again) = open(Some(&runtime), my_uid()).unwrap();
        assert_eq!(mode(again.path()), 0o600);
        // The first one's `remove` does not take the new file.
        first.remove();
        assert!(again.path().exists());
        again.remove();
        let _ = fs::remove_dir_all(runtime);
    }
}
