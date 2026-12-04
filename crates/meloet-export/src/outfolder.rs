//! A folder of files written the safe way (docs/architecture.md 27-35), and the
//! room a disk has for them. What goes in is written into a work folder beside the folder
//! asked for, on the same disk, and synced; only then is it put in place: renamed to the
//! folder's name when nothing (or an empty folder) has that name, else moved file by file over
//! the files of the same names, the other files left as they were. A folder given up on the
//! way (dropped before [`OutFolder::finish`], or an error) leaves nothing where the person
//! looks. The hand-off package writes its folder through this, the pack too.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

use crate::folder::{FolderFile, There, there};

/// What a write leaves free on its disk, as the copy of an SFZ file leaves (spec 3, X6).
pub const SPARE_BYTES: u64 = 256 << 20;

/// How long a rename into place waits, at most, while another process reads the fresh files
/// (on Windows a virus scanner may read a whole folder first; [`meloet_os::fs::rename_waiting`]).
const WAIT: Duration = Duration::from_secs(2);

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    meloet_os::fs::rename_waiting(from, to, WAIT)
}

/// The beginning of the name of a work folder; the process id and a number follow.
const WORK_PREFIX: &str = ".meloet-";
const WORK_ENDING: &str = ".part";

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
            meloet_os::fs::sync_file(&self.work.join(file))?;
        }
        sync_tree(&self.work);
        match there(&self.target) {
            // An empty folder is replaced at once by the rename.
            There::Nothing | There::Empty if !is_link(&self.target) => {
                rename(&self.work, &self.target)?;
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
    /// before anything is moved. A file of the name is put aside beside it until every file
    /// is in place; when one cannot be moved, the files moved go, the ones put aside come
    /// back and the folders made for them go.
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
        let (mut made, mut aside, mut moved) = (Vec::new(), Vec::new(), Vec::new());
        let mut dirs = vec![self.target.clone()];
        let all = (|| {
            make_dirs(&self.target, &mut made)?;
            for file in files {
                let to = self.target.join(file);
                let dir = parent_of(&to).to_path_buf();
                make_dirs(&dir, &mut made)?;
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
                if fs::symlink_metadata(&to).is_ok() {
                    let mut at = to.as_os_str().to_owned();
                    at.push(format!(".old-{}", std::process::id()));
                    let at = PathBuf::from(at);
                    rename(&to, &at)?;
                    aside.push((to.clone(), at));
                }
                rename(&self.work.join(file), &to)?;
                moved.push(to);
            }
            io::Result::Ok(())
        })();
        if all.is_ok() {
            for (_, at) in &aside {
                let _ = fs::remove_file(at);
            }
        } else {
            for to in moved.iter().rev() {
                let _ = fs::remove_file(to);
            }
            for (to, at) in aside.iter().rev() {
                let _ = rename(at, to);
            }
            for dir in made.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
        }
        for dir in dirs.iter().rev() {
            sync_dir(dir);
        }
        all?;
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

/// Makes `dir` with the folders above it that are missing, and adds those to `made`, the
/// highest first.
fn make_dirs(dir: &Path, made: &mut Vec<PathBuf>) -> io::Result<()> {
    let missing: Vec<PathBuf> = (dir.ancestors())
        .take_while(|d| !d.as_os_str().is_empty() && fs::symlink_metadata(d).is_err())
        .map(Path::to_path_buf)
        .collect();
    made.extend(missing.into_iter().rev());
    fs::create_dir_all(dir)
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
    let _ = meloet_os::fs::sync_dir(dir);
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
        if pid != std::process::id() && meloet_os::process::is_gone(pid) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether `a` and `b` are, or would be, on one disk.
pub fn same_disk(a: &Path, b: &Path) -> bool {
    let disk = |path: &Path| {
        let mut at = Some(path);
        while let Some(place) = at {
            if let Ok(m) = fs::metadata(place) {
                return super::os::disk(&m);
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
