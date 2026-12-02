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

pub fn is_socket(kind: &FileType) -> bool {
    kind.is_socket()
}

/// meloet's `<runtime>/meloet/ai.sock`.
fn socket_in(runtime: &Path) -> PathBuf {
    runtime.join("meloet").join("ai.sock")
}

pub fn places() -> Vec<Place> {
    let named = var("XDG_RUNTIME_DIR").map(PathBuf::from);
    let users = uid().map(|uid| PathBuf::from(format!("/run/user/{uid}")));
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
