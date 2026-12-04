//! The socket in `$XDG_RUNTIME_DIR/meloet/` (the PC's place for one user's running
//! programs). The folder is 0700 and the socket 0600; who connects is checked again by uid.
//! The socket is Linux's; on Windows the port is a named pipe (`windows/port.rs`).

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
            OpenError::NoPlace => write!(f, "{}", crate::os::port::NO_PLACE),
            OpenError::InUse => write!(f, "{}", crate::os::port::IN_USE),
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

/// The name a meloet binds its socket at first, before it has the name others look for.
fn name_on_the_way(pid: u32) -> String {
    format!("{SOCKET}.{pid}")
}

/// Takes away the names [`name_on_the_way`] of meloets that ended between the two steps.
fn clear_left_on_the_way(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = (name.to_str())
            .and_then(|n| n.strip_prefix(SOCKET)?.strip_prefix('.'))
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = pid
            && name.to_str() == Some(name_on_the_way(pid).as_str())
            && meloet_os::process::is_gone(pid)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Gives the socket bound at `on_the_way` the name `path`, unless something has that name
/// already: a meloet that started at the same time keeps its socket.
fn take_name(on_the_way: &Path, path: &Path) -> Result<(), OpenError> {
    match fs::hard_link(on_the_way, path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(OpenError::InUse),
        Err(e) => Err(e.into()),
    }
}

/// Binds `<runtime>/meloet/ai.sock`, only for this user and not blocking. The socket is
/// bound, listening and 0600 under a name of its own first, and takes the name others
/// connect to only then: whoever finds `ai.sock` finds a socket that answers.
#[cfg_attr(windows, allow(dead_code))]
pub fn open(runtime: Option<&Path>, uid: u32) -> Result<(Socket, SocketFile), OpenError> {
    let runtime = runtime.ok_or(OpenError::NoPlace)?;
    let dir = runtime.join(DIR);
    prepare_dir(&dir, uid)?;
    clear_left_on_the_way(&dir);
    let path = dir.join(SOCKET);
    clear_stale(&path)?;
    let on_the_way = dir.join(name_on_the_way(std::process::id()));
    // Only this process binds that name, and it takes the name away after each try.
    let _ = fs::remove_file(&on_the_way);
    let made = (crate::os::port::bind(&on_the_way).map_err(OpenError::from))
        .and_then(|socket| take_name(&on_the_way, &path).map(|()| socket));
    let _ = fs::remove_file(&on_the_way);
    let socket = made?;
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

    use meloet_testkit::temp_dir as scratch;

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

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = (fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_folder_holds_only_the_socket_and_it_answers_at_once() {
        let runtime = scratch("only");
        let (_listener, bound) = open(Some(&runtime), my_uid()).unwrap();
        assert_eq!(names_in(&runtime.join(DIR)), [SOCKET]);
        assert_eq!(mode(bound.path()), 0o600);
        crate::os::port::connect(bound.path()).unwrap();
        bound.remove();
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_name_a_gone_meloet_bound_on_the_way_is_taken_away() {
        let runtime = scratch("on-the-way");
        let dir = runtime.join(DIR);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        // No process has an id this large (Linux's largest is 4194304). A child that ended
        // would do as well, but its fork would hold the other tests' sockets open a moment.
        let gone = u32::MAX;
        assert!(meloet_os::process::is_gone(gone));
        let left = format!("{SOCKET}.{gone}");
        drop(std::os::unix::net::UnixListener::bind(dir.join(&left)).unwrap());
        // A process that runs (the first one), and a name of no process: they stay.
        for name in [format!("{SOCKET}.1"), format!("{SOCKET}.x")] {
            fs::write(dir.join(name), b"").unwrap();
        }
        let (_listener, bound) = open(Some(&runtime), my_uid()).unwrap();
        let socket_1 = format!("{SOCKET}.1");
        let socket_x = format!("{SOCKET}.x");
        assert_eq!(
            names_in(&dir),
            [SOCKET, socket_1.as_str(), socket_x.as_str()]
        );
        bound.remove();
        let _ = fs::remove_dir_all(runtime);
    }

    /// Two meloets that both found no socket: the one that gives its socket the name second
    /// leaves the first one's in place.
    #[test]
    fn a_name_taken_in_the_meantime_stays_with_its_socket() {
        let runtime = scratch("meantime");
        let (_first, bound) = open(Some(&runtime), my_uid()).unwrap();
        let on_the_way = runtime.join(DIR).join(name_on_the_way(1));
        let _second = crate::os::port::bind(&on_the_way).unwrap();
        assert!(matches!(
            take_name(&on_the_way, bound.path()),
            Err(OpenError::InUse)
        ));
        let first_id = fs::symlink_metadata(bound.path()).unwrap().ino();
        let second_id = fs::symlink_metadata(&on_the_way).unwrap().ino();
        assert_ne!(first_id, second_id);
        bound.remove();
        assert!(
            !bound.path().exists(),
            "the first one's file was still its own"
        );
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
        // A child another test forks holds the first socket open until it runs its program.
        let mut opened = None;
        meloet_testkit::wait_until(
            "the left socket to stop answering",
            std::time::Duration::from_secs(5),
            || match open(Some(&runtime), my_uid()) {
                Err(OpenError::InUse) => false,
                made => {
                    opened = Some(made.unwrap());
                    true
                }
            },
        );
        let (_listener, again) = opened.unwrap();
        assert_eq!(mode(again.path()), 0o600);
        // The first one's `remove` does not take the new file.
        first.remove();
        assert!(again.path().exists());
        again.remove();
        let _ = fs::remove_dir_all(runtime);
    }
}
