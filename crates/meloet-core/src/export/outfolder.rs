//! A folder of files written the safe way (round 14 X4; docs/architecture.md 27-35), and the
//! room a disk has for them. What goes in is written into a work folder beside the folder
//! asked for, on the same disk, and synced; only then is it put in place: renamed to the
//! folder's name when nothing (or an empty folder) has that name, else moved file by file over
//! the files of the same names, the other files left as they were. A folder given up on the
//! way (dropped before [`OutFolder::finish`], or an error) leaves nothing where the person
//! looks. The hand-off package writes its folder through this, the pack of X7 too.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// What a write leaves free on its disk, as the copy of an SFZ file leaves (spec 3, X6).
pub(crate) const SPARE_BYTES: u64 = 256 << 20;

/// The beginning of the name of a work folder; the process id and a number follow.
const WORK_PREFIX: &str = ".meloet-";
const WORK_ENDING: &str = ".part";

/// A file of a folder that is not written by whoever writes the folder's big files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderFile {
    /// Made in memory: texts, MIDI files.
    Bytes { path: String, bytes: Vec<u8> },
    /// A copy of a file of the PC.
    Copy { path: String, from: PathBuf },
}

impl FolderFile {
    /// Its place in the folder, the parts split by `/`.
    pub fn path(&self) -> &str {
        match self {
            FolderFile::Bytes { path, .. } | FolderFile::Copy { path, .. } => path,
        }
    }

    /// What it takes on the disk. A copy whose file cannot be read counts 0 here; writing it
    /// fails.
    pub fn bytes(&self) -> u64 {
        match self {
            FolderFile::Bytes { bytes, .. } => bytes.len() as u64,
            FolderFile::Copy { from, .. } => fs::metadata(from).map_or(0, |m| m.len()),
        }
    }
}

/// What has the name of a folder to be written now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum There {
    Nothing,
    /// A folder with nothing in it: it is taken without asking.
    Empty,
    /// A folder with something in it: it is written into only when the person said so.
    Files,
    /// A file, or something else that is no folder: it cannot be written.
    NotAFolder,
}

/// What has the name `target` now. A link to a folder counts as the folder.
pub fn there(target: &Path) -> There {
    match fs::metadata(target) {
        Ok(m) if m.is_dir() => match fs::read_dir(target).map(|mut e| e.next().is_none()) {
            Ok(true) => There::Empty,
            _ => There::Files,
        },
        Ok(_) => There::NotAFolder,
        // A link that leads nowhere is something.
        Err(_) if fs::symlink_metadata(target).is_ok() => There::NotAFolder,
        Err(_) => There::Nothing,
    }
}

/// Why a folder cannot be begun.
#[derive(Debug)]
pub enum FolderProblem {
    /// A file has the name.
    NotAFolder,
    /// A folder with files has the name, and writing into it was not asked for.
    HasFiles,
    Io(io::Error),
}

impl From<io::Error> for FolderProblem {
    fn from(e: io::Error) -> FolderProblem {
        FolderProblem::Io(e)
    }
}

/// A folder being written. Dropped before [`OutFolder::finish`], it takes its work folder
/// away.
#[derive(Debug)]
pub struct OutFolder {
    target: PathBuf,
    work: PathBuf,
    into_files: bool,
    finished: bool,
}

impl OutFolder {
    /// Begins the folder `target`. With `into_files` a folder of that name that has files
    /// is written into; without, it is refused. A link to a folder is followed, so that the
    /// work folder is on the folder's disk. Work folders beside it that a meloet which has
    /// ended left behind are taken away.
    pub fn begin(target: &Path, into_files: bool) -> Result<OutFolder, FolderProblem> {
        match there(target) {
            There::NotAFolder => return Err(FolderProblem::NotAFolder),
            There::Files if !into_files => return Err(FolderProblem::HasFiles),
            _ => {}
        }
        let target = match is_link(target) {
            true => fs::canonicalize(target)?,
            false => target.to_path_buf(),
        };
        let parent = parent_of(&target);
        fs::create_dir_all(parent)?;
        remove_left(parent);
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let work = parent.join(format!(
            "{WORK_PREFIX}{}-{}{WORK_ENDING}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed)
        ));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir(&work)?;
        Ok(OutFolder {
            target,
            work,
            into_files,
            finished: false,
        })
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Where the file `path` of the folder is written now, its folders made. Whoever writes
    /// it there need not sync it: [`OutFolder::finish`] does.
    pub fn path_of(&self, path: &str) -> io::Result<PathBuf> {
        let at = self.work.join(checked(path)?);
        fs::create_dir_all(parent_of(&at))?;
        Ok(at)
    }

    pub fn put(&self, file: &FolderFile) -> io::Result<()> {
        let at = self.path_of(file.path())?;
        match file {
            FolderFile::Bytes { bytes, .. } => {
                let mut out = fs::File::create(&at)?;
                out.write_all(bytes)?;
            }
            FolderFile::Copy { from, .. } => {
                fs::copy(from, &at)?;
            }
        }
        Ok(())
    }

    /// Syncs every file and puts the folder in place. Returns the files as they are now, in
    /// the order of their places in the folder.
    pub fn finish(mut self) -> io::Result<Vec<PathBuf>> {
        let files = files_in(&self.work)?;
        for file in &files {
            fs::File::open(self.work.join(file))?.sync_all()?;
        }
        sync_tree(&self.work);
        match there(&self.target) {
            // An empty folder is replaced at once by the rename.
            There::Nothing | There::Empty if !is_link(&self.target) => {
                fs::rename(&self.work, &self.target)?;
            }
            There::NotAFolder => return Err(io::ErrorKind::NotADirectory.into()),
            There::Files if !self.into_files => return Err(io::ErrorKind::AlreadyExists.into()),
            _ => self.move_each(&files)?,
        }
        self.finished = true;
        sync_dir(parent_of(&self.target));
        Ok(files.iter().map(|f| self.target.join(f)).collect())
    }

    /// Each file of the work folder over the one of its name in the folder. Every place is
    /// looked at first: a folder where a file goes, or a file where a folder goes, stops it
    /// before anything is moved.
    fn move_each(&self, files: &[PathBuf]) -> io::Result<()> {
        for file in files {
            if self.target.join(file).is_dir() {
                return Err(io::ErrorKind::IsADirectory.into());
            }
            let mut dir = file.parent();
            while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
                let at = self.target.join(d);
                if fs::symlink_metadata(&at).is_ok() && !at.is_dir() {
                    return Err(io::ErrorKind::NotADirectory.into());
                }
                dir = d.parent();
            }
        }
        fs::create_dir_all(&self.target)?;
        let mut dirs = vec![self.target.clone()];
        for file in files {
            let to = self.target.join(file);
            let dir = parent_of(&to).to_path_buf();
            fs::create_dir_all(&dir)?;
            fs::rename(self.work.join(file), &to)?;
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        for dir in dirs.iter().rev() {
            sync_dir(dir);
        }
        let _ = fs::remove_dir_all(&self.work);
        Ok(())
    }
}

impl Drop for OutFolder {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_dir_all(&self.work);
        }
    }
}

fn parent_of(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// A place in a folder: plain names split by `/`, never one that leads out of it.
fn checked(path: &str) -> io::Result<PathBuf> {
    let p = Path::new(path);
    let plain = !path.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)));
    match plain {
        true => Ok(p.to_path_buf()),
        false => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{path:?} is no place in a folder"),
        )),
    }
}

/// The files under `dir`, as places in it, in order.
fn files_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(dir.join(&folder))? {
            let entry = entry?;
            let place = folder.join(entry.file_name());
            match entry.file_type()?.is_dir() {
                true => folders.push(place),
                false => found.push(place),
            }
        }
    }
    found.sort();
    Ok(found)
}

fn sync_tree(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            sync_tree(&entry.path());
        }
    }
    sync_dir(dir);
}

fn sync_dir(dir: &Path) {
    if let Ok(dir) = fs::File::open(dir) {
        let _ = dir.sync_all();
    }
}

/// Work folders in `parent` whose meloet is gone.
fn remove_left(parent: &Path) {
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(middle) =
            (name.strip_prefix(WORK_PREFIX)).and_then(|n| n.strip_suffix(WORK_ENDING))
        else {
            continue;
        };
        let Some(pid) = middle.split('-').next().and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        if pid != std::process::id() && !Path::new(&format!("/proc/{pid}")).exists() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The free bytes of the disk `dir` is on, or would be on once made.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    let mut at = Some(dir);
    while let Some(place) = at {
        if let Ok(s) = rustix::fs::statvfs(place) {
            return Some(s.f_bavail.saturating_mul(s.f_frsize));
        }
        at = place.parent();
    }
    None
}

/// Whether `a` and `b` are, or would be, on one disk.
pub fn same_disk(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let disk = |path: &Path| {
        let mut at = Some(path);
        while let Some(place) = at {
            if let Ok(m) = fs::metadata(place) {
                return Some(m.dev());
            }
            at = place.parent();
        }
        None
    };
    matches!((disk(a), disk(b)), (Some(x), Some(y)) if x == y)
}

/// The megabytes (MiB, rounded up) a disk with `free` bytes still needs so that `need` bytes
/// can be written there with [`SPARE_BYTES`] left over. `None`: they fit, or the room is not
/// known.
pub fn short_mb(need: u64, free: Option<u64>) -> Option<u32> {
    let short = need.saturating_add(SPARE_BYTES).checked_sub(free?)?;
    (short > 0).then(|| u32::try_from(short.div_ceil(1 << 20)).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests;
