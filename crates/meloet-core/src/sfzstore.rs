//! The SFZ files the person added (round 14, X6; docs/architecture.md 27-25): each is copied
//! with the files it includes and the sample files it names into a folder of its own, so a
//! song keeps sounding when the originals move. The thread of [`crate::sf2store`] does the
//! copying and the reading.
//!
//! A file is known by its name ("Upright.sfz"), as an SF2 file is; that is also what a song
//! names it by, and the name of its folder in `<SF2 folder>/sfz/`. Its files keep their places
//! under the deepest folder that holds them all, so `..\Samples\` still finds them. A file
//! added under a name that is there already takes that one's place.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use meloet_protocol::SfzProblem;
use meloet_sound::sampler::SampleBank;
use meloet_sound::sfz::{MAX_SAMPLE_BYTES, SfzError, SfzFile};
use sha2::{Digest, Sha256};

use crate::sf2store::Sf2Key;

/// The folder the SFZ files are copied into, inside the SF2 folder.
pub fn dir(sf2_dir: &Path) -> PathBuf {
    sf2_dir.join("sfz")
}

/// The most a copy takes on the disk. Samples are kept at 16 bits in memory, and
/// `MAX_SAMPLE_BYTES` there is reached before this by files of 24 bits or compressed.
pub const MAX_COPY_BYTES: u64 = 4 << 30;
/// Room left on the disk after a copy.
const DISK_MARGIN: u64 = 256 << 20;
/// Beside the copied files: where the SFZ file is among them, the hash of its text and the
/// bytes of the copy.
const NOTE: &str = "meloet-sfz.json";

/// An added SFZ file, as the shelf, the tracks and the status line need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfzInfo {
    pub file: String,
    /// Of the SFZ file's text, in lower-case hex; empty when not known.
    pub sha256: String,
    pub name: String,
    pub kit: bool,
    /// The keys a note starts a region on, lowest first.
    pub keys: Vec<u8>,
    pub regions: u32,
    /// Regions left out, and regions whose sample file was not found.
    pub left_out: u32,
    pub skipped: Vec<(String, u32)>,
    pub bytes: u64,
}

impl Sf2Key {
    /// The key an SFZ file's samples are read and kept by: its file name, bank and program 0
    /// (an SF2 file's name never ends in ".sfz").
    pub fn sfz(file: &str) -> Sf2Key {
        Sf2Key {
            file: file.into(),
            bank: 0,
            program: 0,
        }
    }

    pub fn is_sfz(&self) -> bool {
        is_sfz_name(&self.file)
    }
}

pub(crate) fn is_sfz_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether a file held over the window or chosen is an SFZ file, going by its name alone.
pub fn looks_like_sfz(path: &Path) -> bool {
    is_sfz_name(&file_name(path))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Note {
    /// The SFZ file's place in the folder, with `/`.
    sfz: String,
    sha256: String,
    bytes: u64,
}

fn read_note(folder: &Path) -> Option<Note> {
    let text = std::fs::read_to_string(folder.join(NOTE)).ok()?;
    let note: Note = serde_json::from_str(&text).ok()?;
    let inside = Path::new(&note.sfz)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    inside.then_some(note)
}

/// The SFZ file of the copy in `folder`, by the note beside it (round 14 X7: a pack holds
/// such copies).
pub(crate) fn sfz_of_copy(folder: &Path) -> Option<PathBuf> {
    let note = read_note(folder)?;
    let path = folder.join(&note.sfz);
    path.is_file().then_some(path)
}

/// What the copy in `folder` holds; `None` when it is not a copy that reads.
fn describe(folder: &Path) -> Option<SfzInfo> {
    let note = read_note(folder)?;
    let sfz = SfzFile::open(&folder.join(&note.sfz)).ok()?;
    Some(info_of(file_name(folder), &sfz, note.sha256, note.bytes))
}

fn info_of(file: String, sfz: &SfzFile, sha256: String, bytes: u64) -> SfzInfo {
    SfzInfo {
        file,
        sha256,
        name: sfz.name(),
        kit: sfz.kit(),
        keys: sfz.keys(),
        regions: sfz.regions() as u32,
        left_out: sfz.left_out() + sfz.missing().len() as u32,
        skipped: sfz.skipped().to_vec(),
        bytes,
    }
}

/// Every SFZ file in `dir` that reads, in the order of their names. A copy left half-way by
/// a stop is cleared, and one put aside for a new copy that did not come is put back.
pub fn list(dir: &Path) -> Vec<SfzInfo> {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    for path in &entries {
        let name = file_name(path);
        if let Some(kept) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".old")) {
            let target = dir.join(kept);
            if target.exists() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::rename(path, target);
            }
        } else if name.starts_with('.') && name.ends_with(".tmp") {
            let _ = std::fs::remove_dir_all(path);
        }
    }
    let mut files: Vec<SfzInfo> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && is_sfz_name(&file_name(p)))
        .filter_map(|p| {
            let info = describe(&p);
            if info.is_none() {
                eprintln!("meloet: {} does not read", p.display());
            }
            info
        })
        .collect();
    files.sort_by(|a, b| a.file.cmp(&b.file));
    files
}

fn problem_of(e: &SfzError) -> SfzProblem {
    match e {
        SfzError::Io(_) | SfzError::NotSfz(_) => SfzProblem::NotSfz,
        SfzError::NoSound => SfzProblem::NoSamples,
        SfzError::TooBig => SfzProblem::TooBig {
            max_mb: (MAX_SAMPLE_BYTES >> 20) as u32,
        },
    }
}

/// The free bytes of the disk `dir` is on (or would be on).
fn free_bytes(dir: &Path) -> Option<u64> {
    let mut at = Some(dir);
    while let Some(place) = at {
        if let Ok(s) = rustix::fs::statvfs(place) {
            return Some(s.f_bavail.saturating_mul(s.f_frsize));
        }
        at = place.parent();
    }
    None
}

/// Copies the SFZ file at `source`, what it includes and its sample files into `dir`, and
/// tells what it holds. The text is read first: a file with no region whose sample is there
/// is not copied. Whenever this stops, `dir` holds the copy of that name as it was before, or
/// the new one whole: the new one is made beside it and put in its place.
pub fn add(dir: &Path, source: &Path) -> Result<SfzInfo, SfzProblem> {
    add_with(dir, source, free_bytes(dir))
}

fn add_with(dir: &Path, source: &Path, free: Option<u64>) -> Result<SfzInfo, SfzProblem> {
    let file = file_name(source);
    let sfz = SfzFile::open(source).map_err(|e| problem_of(&e))?;
    if sfz.regions() == 0 {
        return Err(SfzProblem::NoSamples);
    }
    let root = sfz.root();
    let files = sfz.files();
    let mut bytes = 0u64;
    for f in &files {
        bytes += std::fs::metadata(f).map_err(|_| SfzProblem::NotSfz)?.len();
    }
    if bytes > MAX_COPY_BYTES {
        return Err(SfzProblem::TooBig {
            max_mb: (MAX_SAMPLE_BYTES >> 20) as u32,
        });
    }
    if let Some(free) = free
        && free < bytes + DISK_MARGIN
    {
        return Err(SfzProblem::DiskFull {
            needed_bytes: bytes + DISK_MARGIN - free,
        });
    }
    let not_copied = |e: std::io::Error| {
        eprintln!("meloet: {} was not copied: {e}", source.display());
        SfzProblem::NotSfz
    };
    std::fs::create_dir_all(dir).map_err(not_copied)?;
    let target = dir.join(&file);
    let temporary = dir.join(format!(".{file}.tmp"));
    let aside = dir.join(format!(".{file}.old"));
    let _ = std::fs::remove_dir_all(&temporary);
    let source_abs = std::path::absolute(source).map_err(not_copied)?;
    let copied = (|| {
        let mut sha256 = String::new();
        for from in &files {
            let Ok(inside) = from.strip_prefix(&root) else {
                continue;
            };
            let to = temporary.join(inside);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let hash = copy(from, &to)?;
            if *from == source_abs {
                sha256 = hash;
            }
        }
        let sfz_place = source_abs.strip_prefix(&root).unwrap_or(Path::new(&file));
        let note = Note {
            sfz: sfz_place.to_string_lossy().replace('\\', "/"),
            sha256,
            bytes,
        };
        let text = serde_json::to_string(&note).map_err(std::io::Error::other)?;
        std::fs::write(temporary.join(NOTE), text)?;
        let _ = std::fs::remove_dir_all(&aside);
        if target.exists() {
            std::fs::rename(&target, &aside)?;
        }
        std::fs::rename(&temporary, &target)?;
        let _ = std::fs::remove_dir_all(&aside);
        #[cfg(unix)]
        std::fs::File::open(dir)?.sync_all()?;
        Ok(())
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&temporary);
        return Err(not_copied(e));
    }
    describe(&target).ok_or(SfzProblem::NotSfz)
}

/// Copies one file, synced; the hash of what was copied.
fn copy(from: &Path, to: &Path) -> std::io::Result<String> {
    let mut reader = std::fs::File::open(from)?;
    let mut writer = std::fs::File::create(to)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hash.update(&buffer[..n]);
        writer.write_all(&buffer[..n])?;
    }
    writer.sync_all()?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Deletes meloet's copy of the SFZ file `file` in `dir` (its folder, and one put aside for a
/// new copy). A name that is not a plain name of an SFZ file deletes nothing; the file it was
/// copied from is never touched.
pub fn remove(dir: &Path, file: &str) -> std::io::Result<()> {
    let plain = Path::new(file).file_name().is_some_and(|n| n == file);
    if !plain || !is_sfz_name(file) || file.starts_with('.') {
        return Err(std::io::Error::other("not a copy of the folder"));
    }
    let _ = std::fs::remove_dir_all(dir.join(format!(".{file}.old")));
    match std::fs::remove_dir_all(dir.join(file)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Reads the samples of the added SFZ file `file`. Off the core thread.
pub fn load(dir: &Path, file: &str, threads: usize) -> Result<SampleBank, SfzProblem> {
    let folder = dir.join(file);
    let note = read_note(&folder).ok_or(SfzProblem::NotSfz)?;
    let sfz = SfzFile::open(&folder.join(&note.sfz)).map_err(|e| problem_of(&e))?;
    sfz.load(threads).map_err(|e| problem_of(&e))
}

#[cfg(test)]
mod tests;
