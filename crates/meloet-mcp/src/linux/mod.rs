//! meloet's socket is a Unix socket in the user's runtime folder.
//!
//! An AI app may start the bridge with only a few variables (Claude Desktop passes on HOME,
//! PATH and the like, not `XDG_RUNTIME_DIR`), or with `XDG_RUNTIME_DIR` moved into a folder
//! of its own under the user's. So the user's folder `/run/user/<uid>` is tried as well.

use std::fs::FileType;
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use crate::place::{Place, var};

pub type Stream = UnixStream;

pub fn connect(path: &Path) -> io::Result<Stream> {
    UnixStream::connect(path)
}

pub fn uid() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

fn is_socket(kind: &FileType) -> bool {
    kind.is_socket()
}

/// Who this bridge runs as, for the report.
pub fn who() -> String {
    let uid = uid().map_or_else(|| "(unknown)".into(), |uid| uid.to_string());
    format!("uid={uid}")
}

/// What is at a path that could not be connected to.
pub fn seen(path: &Path) -> String {
    let what = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(m) if is_socket(&m.file_type()) => "a socket".to_owned(),
        Ok(m) if m.is_dir() => "a folder".to_owned(),
        Ok(_) => "there, but not a socket".to_owned(),
        Err(e) => format!("not seen ({:?}: {e})", e.kind()),
    };
    let folder = path.parent().map(what).unwrap_or_default();
    format!("the path is {}; its folder is {folder}", what(path))
}

/// meloet's `<runtime>/meloet/ai.sock`.
fn socket_in(runtime: &Path) -> PathBuf {
    runtime.join("meloet").join("ai.sock")
}

/// Why [`places`] has none.
pub const NO_PLACE: &str = "XDG_RUNTIME_DIR is not set and the user id could not be read";

pub fn places() -> Vec<Place> {
    places_from(var("XDG_RUNTIME_DIR").map(PathBuf::from), uid())
}

/// A runtime folder that is not an absolute path is passed over, as meloet passes it over.
fn places_from(named: Option<PathBuf>, uid: Option<u32>) -> Vec<Place> {
    let named = named.filter(|n| n.is_absolute());
    let users = uid.map(|uid| PathBuf::from(format!("/run/user/{uid}")));
    let mut places = Vec::new();
    if let Some(named) = &named {
        places.push(Place {
            path: socket_in(named),
            from: "XDG_RUNTIME_DIR",
        });
    }
    if let Some(users) = users
        && named
            .as_ref()
            .is_none_or(|n| n != &users && n.starts_with(&users))
    {
        places.push(Place {
            path: socket_in(&users),
            from: "/run/user/<uid>",
        });
    }
    places
}

/// The variables the report names: those always shown, and those shown only when set (how
/// the bridge was packaged).
pub fn report_vars() -> (&'static [&'static str], &'static [&'static str]) {
    (
        &["XDG_RUNTIME_DIR", "HOME", "USER", "PATH"],
        &["SNAP", "FLATPAK_ID", "container", "APPIMAGE"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(named: Option<&str>) -> Vec<(PathBuf, &'static str)> {
        places_from(named.map(PathBuf::from), Some(1000))
            .into_iter()
            .map(|p| (p.path, p.from))
            .collect()
    }

    #[test]
    fn the_runtime_folder_is_named_or_the_users_own() {
        let named = |dir: &str| (Path::new(dir).join("meloet/ai.sock"), "XDG_RUNTIME_DIR");
        let users = || {
            (
                PathBuf::from("/run/user/1000/meloet/ai.sock"),
                "/run/user/<uid>",
            )
        };
        assert_eq!(tried(Some("/run/user/1000")), [named("/run/user/1000")]);
        assert_eq!(
            tried(Some("/run/user/1000/app")),
            [named("/run/user/1000/app"), users()],
            "a folder of its own under the user's"
        );
        assert_eq!(tried(Some("/tmp/x")), [named("/tmp/x")]);
        assert_eq!(tried(None), [users()], "unset");
        assert_eq!(tried(Some("")), [users()], "empty");
        assert_eq!(tried(Some("run")), [users()], "relative");
        assert!(places_from(None, None).is_empty());
    }
}
