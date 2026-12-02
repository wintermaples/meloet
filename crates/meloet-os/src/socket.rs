//! The file a local socket is reached by (on Linux, the path of a Unix socket).

use std::io;
use std::path::{Path, PathBuf};

/// The file of a socket this process bound, and how to know it is still that one.
#[derive(Debug)]
pub struct SocketFile {
    path: PathBuf,
    id: crate::imp::socket::FileId,
}

impl SocketFile {
    /// The file at `path` now, a link not followed. Take it right after binding, while no
    /// other socket can have its name.
    pub fn of(path: &Path) -> io::Result<SocketFile> {
        Ok(SocketFile {
            path: path.to_path_buf(),
            id: crate::imp::socket::file_id(path)?,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Takes the socket's file away, unless another socket has its name now.
    pub fn remove(&self) {
        if crate::imp::socket::file_id(&self.path).is_ok_and(|id| id == self.id) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("oscrate-socket-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_the_same_file_is_taken_away() {
        let dir = scratch("same");
        let path = dir.join("a.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let first = SocketFile::of(&path).unwrap();
        assert_eq!(first.path(), path);
        drop(listener);
        // A second name keeps the old file's inode in use, so the new file cannot get it.
        std::fs::hard_link(&path, dir.join("kept")).unwrap();
        std::fs::remove_file(&path).unwrap();
        let _again = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let second = SocketFile::of(&path).unwrap();
        first.remove();
        assert!(path.exists());
        second.remove();
        assert!(!path.exists());
        assert!(SocketFile::of(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
