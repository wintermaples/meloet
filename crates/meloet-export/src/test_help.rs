//! What the tests of this crate and of the crates using it build on. Tests only.

#[cfg(test)]
use std::path::PathBuf;

use crate::info::{ExportPicture, PictureKind};

/// The head of a picture of 16 × 16 of `kind`, as much as the tags need of it, and
/// `rest` bytes after it.
pub(crate) fn picture_bytes(kind: PictureKind, rest: usize) -> Vec<u8> {
    let mut bytes = match kind {
        PictureKind::Png => {
            let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            b.extend([0, 0, 0, 13]);
            b.extend(b"IHDR");
            b.extend(16u32.to_be_bytes());
            b.extend(16u32.to_be_bytes());
            b.extend([8, 2, 0, 0, 0]);
            b.extend([0x90, 0x91, 0x68, 0x36]);
            b
        }
        PictureKind::Jpeg => {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
            b.extend(b"JFIF\0");
            b.extend([1, 1, 0, 0, 1, 0, 1, 0, 0]);
            b.extend([0xFF, 0xC0, 0x00, 0x11, 8, 0, 16, 0, 16, 3]);
            b.extend([1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
            b.extend([0xFF, 0xDA, 0x00, 0x0C]);
            b
        }
    };
    bytes.resize(bytes.len() + rest, 0);
    bytes
}

/// A picture as [`crate::tags::read_picture`] gives it, for the tests of the export.
pub fn picture(kind: PictureKind) -> ExportPicture {
    ExportPicture {
        name: match kind {
            PictureKind::Png => "表紙.png".into(),
            PictureKind::Jpeg => "表紙.jpg".into(),
        },
        kind,
        data: picture_bytes(kind, 64).into(),
    }
}

#[cfg(test)]
const TEMP_PREFIX: &str = "meloet-export-test-";

/// An empty folder under the system's temporary folder. It is removed when the test's thread
/// ends (each test has a thread of its own), passed or failed.
#[cfg(test)]
pub(crate) fn temp_dir(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(sweep_temp_dirs);
    let dir = std::env::temp_dir().join(format!(
        "{TEMP_PREFIX}{}-{label}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create a temporary directory");
    TEMP_DIRS.with(|made| made.0.borrow_mut().push(dir.clone()));
    dir
}

#[cfg(test)]
struct TempDirs(std::cell::RefCell<Vec<PathBuf>>);

#[cfg(test)]
impl Drop for TempDirs {
    fn drop(&mut self) {
        for dir in self.0.get_mut().drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
thread_local! {
    static TEMP_DIRS: TempDirs = const { TempDirs(std::cell::RefCell::new(Vec::new())) };
}

/// What a test process that was killed left: the folders of processes that are gone.
#[cfg(test)]
fn sweep_temp_dirs() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = (name.to_str())
            .and_then(|name| name.strip_prefix(TEMP_PREFIX))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = pid
            && meloet_os::process::is_gone(pid)
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}
