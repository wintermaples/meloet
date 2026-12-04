//! The SF2 files the person added: the folder they are copied into, what each holds, and the
//! thread that copies them and reads their presets (docs/architecture.md 20-7).
//!
//! A file is known by its name ("FluidR3_GM.sf2"); that is also what a song names it by. A
//! file added under a name that is there already takes that one's place.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use meloet_model::{GmFamily, SF2_DRUM_BANK, Sf2Ref, SfzRef};
use meloet_protocol::SfzProblem;
use meloet_sound::sampler::SampleBank;
use meloet_sound::sf2::{Sf2Error, Sf2File};
use sha2::{Digest, Sha256};

use crate::Samples;
use crate::sfzstore::{self, SfzInfo};

/// `$MELOET_SF2_DIR` (for tests), else `sf2` in meloet's data folder.
pub fn dir() -> Option<PathBuf> {
    #[cfg(feature = "dev-hooks")]
    if let Some(dir) = std::env::var_os("MELOET_SF2_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    Some(meloet_os::dirs::data_dir()?.join("sf2"))
}

/// One preset of a file, as the shelf and the tracks need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sf2Preset {
    pub bank: u16,
    pub program: u8,
    pub name: String,
    /// A drum kit: the keys it has a sound on, lowest first. Empty for the others.
    pub keys: Vec<u8>,
}

impl Sf2Preset {
    pub fn family(&self) -> GmFamily {
        GmFamily::of(self.bank, self.program)
    }
}

/// An added file and its presets, in the order of the shelf: by family, inside a family by
/// program, then by bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sf2Info {
    pub file: String,
    /// Of the file as it was copied in, in lower-case hex; empty when not known (a file put
    /// into the folder by hand). A record only: a song is tied to a file by its name.
    pub sha256: String,
    pub presets: Vec<Sf2Preset>,
}

impl Sf2Info {
    pub fn preset(&self, bank: u16, program: u8) -> Option<&Sf2Preset> {
        (self.presets.iter()).find(|p| p.bank == bank && p.program == program)
    }
}

/// A preset of an added file: what its samples are read and kept by.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sf2Key {
    pub file: Arc<str>,
    pub bank: u16,
    pub program: u8,
}

impl Sf2Key {
    pub fn of(preset: &Sf2Ref) -> Sf2Key {
        Sf2Key {
            file: preset.file.clone(),
            bank: preset.bank,
            program: preset.program,
        }
    }
}

/// What the file at `path` holds. Presets General MIDI has no place for (a program over
/// 127, a bank over 128) are left out.
pub(crate) fn describe(path: &Path) -> Result<Vec<Sf2Preset>, Sf2Error> {
    let file = Sf2File::open(path)?;
    let mut presets: Vec<Sf2Preset> = (file.presets().into_iter())
        .filter(|p| p.program <= 127 && p.bank <= SF2_DRUM_BANK)
        .map(|p| {
            let keys = if p.bank == SF2_DRUM_BANK {
                file.keys(p.bank, p.program).unwrap_or_default()
            } else {
                Vec::new()
            };
            Sf2Preset {
                bank: p.bank,
                program: p.program as u8,
                name: p.name,
                keys,
            }
        })
        .collect();
    presets.sort_by_key(|p| (p.family(), p.program, p.bank));
    Ok(presets)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_sf2_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sf2"))
}

/// Whether a file held over the window can be added, going by its name alone.
pub fn looks_like_sf2(path: &Path) -> bool {
    is_sf2_name(&file_name(path))
}

/// Where the hash of a copied file is noted, beside it: "<hex> <length of the file>".
fn hash_note(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".sha256");
    PathBuf::from(name)
}

/// The hash noted when the file was copied in. None when there is no note, or the file is
/// not as long as the one the note is of.
fn noted_hash(path: &Path) -> Option<String> {
    let note = std::fs::read_to_string(hash_note(path)).ok()?;
    let (hash, len) = note.trim_end().split_once(' ')?;
    let fits = hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let same = len.parse::<u64>().ok()? == std::fs::metadata(path).ok()?.len();
    (fits && same).then(|| hash.to_string())
}

/// Every SF2 file in `dir` that reads, in the order of their names. A copy left half-way by
/// a stop is cleared.
pub fn list(dir: &Path) -> Vec<Sf2Info> {
    let mut files: Vec<Sf2Info> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let file = file_name(&path);
            if file.starts_with('.') && file.ends_with(".tmp") {
                // A copy cut short: one an older meloet named `.<name>.tmp`, or one whose
                // meloet has ended.
                if meloet_os::fs::is_left_new_file(&file) != Some(false) {
                    let _ = std::fs::remove_file(&path);
                }
                return None;
            }
            if !is_sf2_name(&file) || !path.is_file() {
                return None;
            }
            match describe(&path) {
                Ok(presets) => Some(Sf2Info {
                    sha256: noted_hash(&path).unwrap_or_default(),
                    file,
                    presets,
                }),
                Err(e) => {
                    eprintln!("meloet: {} does not read: {e}", path.display());
                    None
                }
            }
        })
        .collect();
    files.sort_by(|a, b| a.file.cmp(&b.file));
    files
}

/// Copies `source` into `dir` under its own name and tells what it holds. The file is read
/// first: one that does not read is not copied. Whenever this stops, `dir` holds the file of
/// that name as it was before, or the new one whole: the copy is written beside it, synced
/// and renamed over it.
pub(crate) fn add(dir: &Path, source: &Path) -> Result<Sf2Info, Sf2Error> {
    let io = |e: std::io::Error| Sf2Error::Io(e.to_string());
    let file = file_name(source);
    let presets = describe(source)?;
    std::fs::create_dir_all(dir).map_err(io)?;
    let target = dir.join(&file);
    let copied = (|| {
        let mut from = std::fs::File::open(source)?;
        let mut to = meloet_os::fs::NewFile::create(&target)?;
        let (mut hash, mut len) = (Sha256::new(), 0u64);
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            let n = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            hash.update(&buffer[..n]);
            to.write_all(&buffer[..n])?;
            len += n as u64;
        }
        let sha256: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        // The note of a file this one takes the place of must not be read as this one's.
        let note = hash_note(&target);
        let _ = std::fs::remove_file(&note);
        to.put()?;
        // Without the note the hash is only not known at the next start.
        let _ = std::fs::write(&note, format!("{sha256} {len}\n"));
        let _ = meloet_os::fs::sync_dir(dir);
        Ok(sha256)
    })();
    match copied {
        Ok(sha256) => Ok(Sf2Info {
            file,
            sha256,
            presets,
        }),
        Err(e) => Err(io(e)),
    }
}

/// What the thread answers with.
pub enum Sf2Done {
    /// `Err`: the name of the file that was not added.
    Added(Result<Sf2Info, String>),
    Loaded(Sf2Key, Result<Arc<SampleBank>, Sf2Error>),
    /// `Err`: the name of the SFZ file that was not added, and why.
    SfzAdded(Result<SfzInfo, (String, SfzProblem)>),
    /// The samples of an added SFZ file did not read; a load that did is `Loaded`.
    SfzFailed(Sf2Key, SfzProblem),
}

enum Job {
    Add(PathBuf),
    Load(Sf2Key, u32),
    /// Delete the copy of this name (and its hash note; for an SFZ file, its
    /// folder). Not answered.
    Remove(String),
    AddSfz(PathBuf),
}

pub type Done = Box<dyn Fn(Sf2Done) + Send>;

/// The added files as the core thread knows them, the samples of the presets in use, and the
/// thread that reads both. The thread starts with its first job.
pub struct Sf2Store {
    dir: Option<PathBuf>,
    files: Vec<Sf2Info>,
    /// The SFZ files added, in the order of their names.
    sfz: Vec<SfzInfo>,
    banks: Vec<(Sf2Key, Arc<SampleBank>)>,
    done: Option<Done>,
    jobs: Option<Sender<Job>>,
    reader: Option<JoinHandle<()>>,
}

impl Sf2Store {
    /// Reads what `dir` holds. With `None` nothing can be added.
    pub fn open(dir: Option<PathBuf>, done: Done) -> Sf2Store {
        Sf2Store {
            files: dir.as_deref().map(list).unwrap_or_default(),
            sfz: (dir.as_deref())
                .map(|d| sfzstore::list(&sfzstore::dir(d)))
                .unwrap_or_default(),
            dir,
            banks: Vec::new(),
            done: Some(done),
            jobs: None,
            reader: None,
        }
    }

    pub fn files(&self) -> &[Sf2Info] {
        &self.files
    }

    pub fn sfz_files(&self) -> &[SfzInfo] {
        &self.sfz
    }

    /// Where the added file of this name is; `None` when none of that name was added.
    pub fn path_of(&self, file: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        (self.files.iter().any(|f| f.file == file)).then(|| dir.join(file))
    }

    /// The folder of the copy of the added SFZ file of this name.
    pub fn sfz_folder_of(&self, file: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        (self.sfz.iter().any(|f| f.file == file)).then(|| sfzstore::dir(dir).join(file))
    }

    fn job(&mut self, job: Job) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        if self.jobs.is_none()
            && let Some(done) = self.done.take()
        {
            let (tx, rx) = mpsc::channel();
            self.jobs = Some(tx);
            self.reader = std::thread::Builder::new()
                .name("meloet-sf2".into())
                .spawn(move || {
                    for job in rx {
                        if let Some(answer) = run(&dir, job) {
                            done(answer);
                        }
                    }
                })
                .ok();
        }
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Copies the file in, off this thread. Answered with [`Sf2Done::Added`]. Returns
    /// false when there is no folder to copy it into: no answer comes then.
    pub fn add(&mut self, source: PathBuf) -> bool {
        self.job(Job::Add(source));
        self.dir.is_some()
    }

    /// The file was added: it is listed from now on, in place of one of the same name, and
    /// the samples read from that one are let go.
    pub fn added(&mut self, info: Sf2Info) {
        self.banks.retain(|(key, _)| *key.file != *info.file);
        self.files.retain(|f| f.file != info.file);
        self.files.push(info);
        self.files.sort_by(|a, b| a.file.cmp(&b.file));
    }

    /// The file of this name (SF2 or SFZ) is removed. It is listed no more and its
    /// samples are let go now; the copy in the folder is deleted off this thread, after the
    /// jobs sent before. The file it was copied from is not touched.
    pub fn remove(&mut self, file: &str) {
        self.banks.retain(|(key, _)| *key.file != *file);
        let before = self.files.len() + self.sfz.len();
        self.files.retain(|f| f.file != file);
        self.sfz.retain(|f| f.file != file);
        if self.files.len() + self.sfz.len() != before {
            self.job(Job::Remove(file.to_owned()));
        }
    }

    /// Copies the SFZ file and its samples in, off this thread. Answered with
    /// [`Sf2Done::SfzAdded`]. False when there is no folder to copy into: no answer comes.
    pub fn add_sfz(&mut self, source: PathBuf) -> bool {
        self.job(Job::AddSfz(source));
        self.dir.is_some()
    }

    /// The SFZ file was added: as [`Sf2Store::added`].
    pub fn sfz_added(&mut self, info: SfzInfo) {
        self.banks.retain(|(key, _)| *key.file != *info.file);
        self.sfz.retain(|f| f.file != info.file);
        self.sfz.push(info);
        self.sfz.sort_by(|a, b| a.file.cmp(&b.file));
    }

    /// Reads the samples of the preset, off this thread. Answered with [`Sf2Done::Loaded`].
    pub fn load(&mut self, key: Sf2Key, sample_rate: u32) {
        self.job(Job::Load(key, sample_rate));
    }

    pub fn keep(&mut self, key: Sf2Key, bank: Arc<SampleBank>) {
        if !self.banks.iter().any(|(k, _)| *k == key) {
            self.banks.push((key, bank));
        }
    }

    /// As [`crate::Library::held`].
    #[cfg(feature = "dev-hooks")]
    pub fn held(&self) -> Vec<(String, usize, usize)> {
        (self.banks.iter())
            .map(|(k, bank)| {
                let name = format!("{}:{}:{}", k.file, k.bank, k.program);
                (name, bank.sample_bytes(), Arc::strong_count(bank))
            })
            .collect()
    }

    pub fn let_go(&mut self, key: &Sf2Key) {
        self.banks.retain(|(k, _)| k != key);
    }

    /// The preset does not read: it is listed no more.
    pub fn unreadable(&mut self, key: &Sf2Key) {
        self.let_go(key);
        if key.is_sfz() {
            self.sfz.retain(|f| *f.file != *key.file);
            return;
        }
        for f in self.files.iter_mut().filter(|f| *f.file == *key.file) {
            (f.presets).retain(|p| (p.bank, p.program) != (key.bank, key.program));
        }
    }

    pub fn samples(&self, preset: &Sf2Ref) -> Samples {
        let key = Sf2Key::of(preset);
        let listed = (self.files.iter())
            .any(|f| *f.file == *key.file && f.preset(key.bank, key.program).is_some());
        match self.banks.iter().find(|(k, _)| *k == key) {
            Some((_, bank)) => Samples::Ready(bank.clone()),
            None if listed => Samples::NotRead,
            None => Samples::NotInstalled,
        }
    }
}

impl Sf2Store {
    /// As [`Sf2Store::samples`], for an SFZ file.
    pub fn samples_sfz(&self, sfz: &SfzRef) -> Samples {
        let key = Sf2Key::sfz(&sfz.file);
        let listed = self.sfz.iter().any(|f| *f.file == *sfz.file);
        match self.banks.iter().find(|(k, _)| *k == key) {
            Some((_, bank)) => Samples::Ready(bank.clone()),
            None if listed => Samples::NotRead,
            None => Samples::NotInstalled,
        }
    }
}

impl Drop for Sf2Store {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Deletes the copy of `file` in `dir` and its hash note. A name that is not a plain name
/// of an SF2 file in `dir` deletes nothing.
pub(crate) fn remove(dir: &Path, file: &str) -> std::io::Result<()> {
    let plain = Path::new(file).file_name().is_some_and(|n| n == file);
    if !plain || !is_sf2_name(file) {
        return Err(std::io::Error::other("not a file of the folder"));
    }
    let path = dir.join(file);
    let _ = std::fs::remove_file(hash_note(&path));
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn run(dir: &Path, job: Job) -> Option<Sf2Done> {
    Some(match job {
        Job::Add(source) => Sf2Done::Added(add(dir, &source).map_err(|e| {
            eprintln!("meloet: {} was not added: {e}", source.display());
            file_name(&source)
        })),
        Job::AddSfz(source) => {
            let added = sfzstore::add(&sfzstore::dir(dir), &source).map_err(|problem| {
                eprintln!("meloet: {} was not added: {problem:?}", source.display());
                (file_name(&source), problem)
            });
            Sf2Done::SfzAdded(added)
        }
        Job::Load(key, _) if key.is_sfz() => {
            let threads = crate::decode_threads();
            match sfzstore::load(&sfzstore::dir(dir), &key.file, threads) {
                Ok(bank) => Sf2Done::Loaded(key, Ok(Arc::new(bank))),
                Err(problem) => Sf2Done::SfzFailed(key, problem),
            }
        }
        Job::Load(key, sample_rate) => {
            let read = Sf2File::open(&dir.join(&*key.file))
                .and_then(|file| file.load(key.bank, u16::from(key.program), sample_rate as f32));
            Sf2Done::Loaded(key, read.map(Arc::new))
        }
        Job::Remove(file) => {
            let removed = if sfzstore::is_sfz_name(&file) {
                sfzstore::remove(&sfzstore::dir(dir), &file)
            } else {
                remove(dir, &file)
            };
            if let Err(e) = removed {
                eprintln!("meloet: {file} was not deleted: {e}");
            }
            return None;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_deletes_the_copy_and_its_note_and_nothing_outside_the_folder() {
        let root = std::env::temp_dir().join(format!("meloet-sf2-remove-{}", std::process::id()));
        let dir = root.join("sf2");
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("A.sf2");
        std::fs::write(&copy, b"x").unwrap();
        std::fs::write(hash_note(&copy), "ab 1\n").unwrap();
        let outside = root.join("B.sf2");
        std::fs::write(&outside, b"x").unwrap();

        assert!(remove(&dir, "../B.sf2").is_err());
        assert!(remove(&dir, "A.sf2.sha256").is_err());
        assert!(outside.is_file() && copy.is_file());
        remove(&dir, "A.sf2").unwrap();
        assert!(!copy.exists() && !hash_note(&copy).exists());
        // Gone already: nothing to do.
        remove(&dir, "A.sf2").unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_cut_short_by_a_stop_is_cleared_at_the_next_start() {
        let dir = crate::test_help::temp_dir("sf2-cut-short");
        let left = [".Big.sf2.tmp", ".meloet-4000000000-0.Big.sf2.tmp"];
        // Still being copied, by this process.
        let going = format!(".meloet-{}-3.Big.sf2.tmp", std::process::id());
        for name in left.iter().chain([&going.as_str()]) {
            std::fs::write(dir.join(name), b"half a copy").unwrap();
        }
        std::fs::write(dir.join("notes.txt"), b"the person's").unwrap();
        assert!(list(&dir).is_empty());
        let mut names: Vec<String> = (std::fs::read_dir(&dir).unwrap())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [going, "notes.txt".into()]);
    }
}
