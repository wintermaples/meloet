//! The folder the tools that render write their audio into, for the AI app to read
//! (`render_audio`, `render_note`, `get_clip_audio`): `<temp>/meloet-ai-<uid>`, only for this
//! user. What is in it goes when the switch is turned off, when meloet ends, and after an
//! hour.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use crate::os::files::{local_time, owner};

/// Files older than this are taken away.
pub const KEEP: Duration = Duration::from_secs(60 * 60);

#[derive(Debug)]
pub struct Scratch {
    /// The folder the temp folder of the PC is (`std::env::temp_dir()`; tests give another).
    temp: PathBuf,
    uid: u32,
    made: AtomicU32,
}

impl Scratch {
    pub fn new(temp: PathBuf, uid: u32) -> Scratch {
        Scratch {
            temp,
            uid,
            made: AtomicU32::new(0),
        }
    }

    fn path(&self) -> PathBuf {
        self.temp.join(format!("meloet-ai-{}", self.uid))
    }

    /// The folder, made when it is not there. One that is there must be a folder of this
    /// user, not a symlink; it is narrowed to 0700.
    pub fn dir(&self) -> io::Result<PathBuf> {
        let dir = self.path();
        if !meloet_os::fs::private_dir(&dir, self.uid)? {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a folder of this user", dir.display()),
            ));
        }
        Ok(dir)
    }

    /// A name in the folder that is not taken: the time, what it is, and `ending` (without a
    /// dot; empty for a folder).
    pub fn name(&self, dir: &Path, what: &str, ending: &str) -> PathBuf {
        let n = self.made.fetch_add(1, Ordering::Relaxed);
        let what: String = (what.chars())
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => c,
                _ => '-',
            })
            .take(64)
            .collect();
        let stem = format!("{}-{what}-{n}", local_time());
        match ending {
            "" => dir.join(stem),
            ending => dir.join(format!("{stem}.{ending}")),
        }
    }

    /// Takes away what is older than `older` (everything with zero), from the folder when it is
    /// there and [`Scratch::dir`] would take it (on Windows a folder of the Administrators group
    /// may be this user's too). Only what is this user's, in the folder itself: what they own,
    /// and on Windows what the Administrators group owns (made by a meloet of theirs that ran
    /// elevated); a folder of `render_audio` goes as a whole.
    pub fn clean(&self, older: Duration) {
        let dir = self.path();
        if fs::symlink_metadata(&dir).is_err()
            || !matches!(meloet_os::fs::private_dir(&dir, self.uid), Ok(true))
        {
            return;
        }
        let now = SystemTime::now();
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let age = (meta.modified().ok())
                .and_then(|m| now.duration_since(m).ok())
                .unwrap_or(Duration::MAX);
            let path = entry.path();
            let ours = owner(&path, &meta) == Some(self.uid)
                || meloet_os::fs::owned_elevated(&path, self.uid);
            if !ours || (age < older && !older.is_zero()) {
                continue;
            }
            let _ = match meta.file_type().is_dir() {
                true => fs::remove_dir_all(&path),
                false => fs::remove_file(&path),
            };
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("k10ai2-scratch-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn uid() -> u32 {
        meloet_os::user::id()
    }

    #[test]
    fn the_folder_is_ours_and_closed() {
        let t = temp("ours");
        let s = Scratch::new(t.clone(), uid());
        let dir = s.dir().unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        s.dir().unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        let a = s.name(&dir, "note C4/../x", "wav");
        let b = s.name(&dir, "note C4/../x", "wav");
        assert_ne!(a, b);
        assert_eq!(a.parent(), Some(dir.as_path()));
        assert!(!a.to_string_lossy().contains("/../"), "{a:?}");
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn a_symlink_or_a_file_is_not_used() {
        let t = temp("link");
        let elsewhere = t.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, t.join(format!("meloet-ai-{}", uid()))).unwrap();
        assert!(Scratch::new(t.clone(), uid()).dir().is_err());
        let f = temp("file");
        fs::write(f.join(format!("meloet-ai-{}", uid())), b"x").unwrap();
        assert!(Scratch::new(f.clone(), uid()).dir().is_err());
        let _ = fs::remove_dir_all(t);
        let _ = fs::remove_dir_all(f);
    }

    #[test]
    fn cleaning_takes_what_is_old() {
        let t = temp("clean");
        let s = Scratch::new(t.clone(), uid());
        s.clean(Duration::ZERO);
        assert!(!s.path().exists(), "cleaning made the folder");
        let dir = s.dir().unwrap();
        let file = s.name(&dir, "a", "wav");
        fs::write(&file, b"x").unwrap();
        let folder = s.name(&dir, "b", "");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("1.wav"), b"x").unwrap();
        s.clean(KEEP);
        assert!(file.exists() && folder.exists());
        s.clean(Duration::ZERO);
        assert!(!file.exists() && !folder.exists());
        assert!(dir.exists());
        let _ = fs::remove_dir_all(t);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use crate::os::files::{create_private, create_private_dir};

    fn uid() -> u32 {
        meloet_os::user::id()
    }

    #[test]
    fn the_folder_and_what_is_made_in_it_are_this_users() {
        let t = meloet_testkit::temp_dir("scratch-ours");
        let s = Scratch::new(t.clone(), uid());
        let dir = s.dir().unwrap();
        assert_eq!(meloet_os::fs::owner(&dir).unwrap(), uid());
        assert_eq!(s.dir().unwrap(), dir);
        let a = s.name(&dir, r"note C4\..\x", "wav");
        let b = s.name(&dir, r"note C4\..\x", "wav");
        assert_ne!(a, b);
        assert_eq!(a.parent(), Some(dir.as_path()));
        let name = a.file_name().unwrap().to_str().unwrap();
        let digits = |r: std::ops::Range<usize>| name[r].bytes().all(|b| b.is_ascii_digit());
        assert!(
            digits(0..8) && &name[8..9] == "-" && digits(9..15),
            "{name}"
        );
        drop(create_private(&a).unwrap());
        assert!(create_private(&a).is_err());
        let meta = fs::metadata(&a).unwrap();
        assert_eq!(owner(&a, &meta), Some(uid()));
        let folder = s.name(&dir, "b", "");
        create_private_dir(&folder).unwrap();
        assert!(create_private_dir(&folder).is_err());
        assert_eq!(meloet_os::fs::owner(&folder).unwrap(), uid());
    }

    #[test]
    fn a_file_in_place_of_the_folder_is_not_used() {
        let t = meloet_testkit::temp_dir("scratch-file");
        fs::write(t.join(format!("meloet-ai-{}", uid())), b"x").unwrap();
        assert!(Scratch::new(t, uid()).dir().is_err());
    }

    #[test]
    fn cleaning_takes_what_is_old() {
        let t = meloet_testkit::temp_dir("scratch-clean");
        let s = Scratch::new(t, uid());
        s.clean(Duration::ZERO);
        assert!(!s.path().exists(), "cleaning made the folder");
        let dir = s.dir().unwrap();
        let file = s.name(&dir, "a", "wav");
        drop(create_private(&file).unwrap());
        let folder = s.name(&dir, "b", "");
        create_private_dir(&folder).unwrap();
        fs::write(folder.join("1.wav"), b"x").unwrap();
        s.clean(KEEP);
        assert!(file.exists() && folder.exists());
        s.clean(Duration::ZERO);
        assert!(!file.exists() && !folder.exists());
        assert!(dir.exists());
    }

    /// What a junction in the folder, or in a folder in it, points at stays.
    #[test]
    fn cleaning_does_not_go_through_a_junction() {
        let t = meloet_testkit::temp_dir("scratch-junction");
        let s = Scratch::new(t.clone(), uid());
        let dir = s.dir().unwrap();
        let outside = t.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("1.wav"), b"x").unwrap();
        let folder = s.name(&dir, "b", "");
        create_private_dir(&folder).unwrap();
        for link in [s.name(&dir, "link", ""), folder.join("link")] {
            let out = (std::process::Command::new("cmd"))
                .args(["/c", "mklink", "/J"])
                .arg(&link)
                .arg(&outside)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        s.clean(Duration::ZERO);
        assert!(!folder.exists());
        assert!(outside.join("1.wav").exists());
    }
}
