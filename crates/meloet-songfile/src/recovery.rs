//! The recovery file ("なおすためのファイル", spec 3): the song with its unsaved changes, written
//! when the PC ends and a little after the song changes, so that the next start can bring it
//! back. It wraps the song file's shape ([`crate`]) without changing it:
//!
//! ```json
//! {"format": "meloet-recovery", "version": 3, "writtenMs": 1794750060000, "cause": "pcEnding",
//!  "path": "/home/…/はじめての曲/はじめての曲.meloet", "song": { …a whole song file… }}
//! ```
//!
//! `path` is the song's file, `null` for a song never saved. The song comes last, so that the
//! head still reads when the song does not (a newer meloet, a broken rule).
//!
//! Beside it there can be the kept file ([`KEPT_NAME`]): the recovery file as it was when its
//! changes were dropped with "戻さない" (docs/architecture.md 15).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use meloet_model::Song;
use meloet_os::fs::sync_dir;
use serde::{Deserialize, Serialize};

pub(crate) const FORMAT: &str = "meloet-recovery";
/// The shape this meloet writes. 3: the song inside is a song file of version 7.
pub(crate) const VERSION: u32 = 3;
/// The oldest shape this meloet reads. 2: the song inside is a song file of version 6.
pub(crate) const OLDEST_VERSION: u32 = 2;
pub const FILE_NAME: &str = "recovery.json";
/// The recovery file as it was at "戻さない": the changes dropped then, in the same shape. New
/// changes are never written into it; it goes when the song is saved or let go, with "消す",
/// or when the next "戻さない" puts another in its place.
pub const KEPT_NAME: &str = "recovery-kept.json";
/// The kept file while it and the recovery file change places ([`swap`]).
const BETWEEN_NAME: &str = ".recovery-kept.json.between";

/// `$MELOET_STATE_DIR`, else meloet's state folder ([`meloet_os::dirs::state_dir`]).
pub fn dir() -> Option<PathBuf> {
    #[cfg(feature = "dev-hooks")]
    if let Some(dir) = std::env::var_os("MELOET_STATE_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    meloet_os::dirs::state_dir()
}

/// Why the file was written: the PC was ending, or a little after the song changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cause {
    PcEnding,
    Sudden,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    format: String,
    version: u32,
    written_ms: u64,
    cause: Cause,
    path: Option<String>,
}

#[derive(Deserialize)]
struct Whole {
    #[serde(flatten)]
    head: Head,
    song: serde_json::Value,
}

/// A recovery file that read.
#[derive(Debug, Clone, PartialEq)]
pub struct Recovered {
    pub song: Song,
    /// The song's file; `None` for a song never saved.
    pub path: Option<PathBuf>,
    pub cause: Cause,
    pub written_ms: u64,
}

/// A recovery file that did not read. `path`: the song's file, when the head read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: Option<PathBuf>,
}

pub fn encode(song: &Song, path: Option<&Path>, cause: Cause, written_ms: u64) -> Vec<u8> {
    let head = Head {
        format: FORMAT.into(),
        version: VERSION,
        written_ms,
        cause,
        // A path that is not UTF-8 cannot be written back as it is: the song counts as never
        // saved, and its first save makes a new folder.
        path: path.and_then(Path::to_str).map(str::to_owned),
    };
    let mut bytes = serde_json::to_vec(&head).expect("the head always serializes");
    let song = crate::encode(song);
    let song = song.strip_suffix(b"\n").unwrap_or(&song);
    bytes.pop();
    bytes.extend_from_slice(b",\"song\":");
    bytes.extend_from_slice(song);
    bytes.extend_from_slice(b"}\n");
    bytes
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Recovered, Unread> {
    let head_path = |head: &Head| head.path.as_ref().map(PathBuf::from);
    let Ok(whole) = serde_json::from_slice::<Whole>(bytes) else {
        // Unknown fields are skipped, the song too: only the head has to be right.
        let path = serde_json::from_slice::<Head>(bytes)
            .ok()
            .filter(|h| h.format == FORMAT)
            .and_then(|h| head_path(&h));
        return Err(Unread { path });
    };
    let head = whole.head;
    let path = head_path(&head);
    if head.format != FORMAT || !(OLDEST_VERSION..=VERSION).contains(&head.version) {
        return Err(Unread {
            path: path.filter(|_| head.format == FORMAT),
        });
    }
    let song = serde_json::to_vec(&whole.song)
        .ok()
        .and_then(|b| crate::decode(&b).ok());
    let Some(song) = song else {
        return Err(Unread { path });
    };
    Ok(Recovered {
        song,
        path,
        cause: head.cause,
        written_ms: head.written_ms,
    })
}

/// What the start finds in the recovery folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Read(Box<Recovered>),
    /// The file did not read. It was renamed to `kept`, so that the next start does not find
    /// it again.
    Unreadable {
        kept: PathBuf,
        unread: Unread,
    },
}

/// Reads the recovery file in `dir`, if there is one. A file that does not read is kept under
/// a name with the time in it.
pub fn find(dir: &Path) -> Option<Found> {
    settle(dir);
    find_named(dir, FILE_NAME)
}

/// Reads the kept file in `dir` ([`KEPT_NAME`]) as [`find`] reads the recovery file.
pub fn find_kept(dir: &Path) -> Option<Found> {
    settle(dir);
    find_named(dir, KEPT_NAME)
}

fn find_named(dir: &Path, name: &str) -> Option<Found> {
    let file = dir.join(name);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            eprintln!("meloet: cannot read {}: {e}", file.display());
            Vec::new()
        }
    };
    match decode(&bytes) {
        Ok(recovered) => Some(Found::Read(Box::new(recovered))),
        Err(unread) => {
            let kept = keep_unreadable(dir, &file, now_ms()).unwrap_or_else(|e| {
                eprintln!("meloet: cannot rename {}: {e}", file.display());
                file.clone()
            });
            Some(Found::Unreadable { kept, unread })
        }
    }
}

/// `recovery-unreadable-20261115-134100.json` (UTC), with " 2", " 3", … when taken.
fn keep_unreadable(dir: &Path, file: &Path, ms: u64) -> io::Result<PathBuf> {
    let stamp = utc_stamp(ms / 1000);
    for n in 1u32.. {
        let name = if n == 1 {
            format!("recovery-unreadable-{stamp}.json")
        } else {
            format!("recovery-unreadable-{stamp} {n}.json")
        };
        let kept = dir.join(name);
        if kept.exists() {
            continue;
        }
        fs::rename(file, &kept)?;
        sync_dir(dir)?;
        return Ok(kept);
    }
    unreachable!("u32 names run out")
}

/// `YYYYMMDD-HHMMSS` in UTC.
fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Howard Hinnant's days-from-civil, backwards.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Writes `bytes` as the recovery file in `dir`. Like a song's save: a whole temporary file,
/// synced, renamed into place, and the folder synced, so that the file there is always whole.
pub fn write(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let fresh = dir.join(format!(".{FILE_NAME}.new"));
    meloet_os::fs::write_whole_via(&dir.join(FILE_NAME), &fresh, bytes)
}

/// Removes the recovery file and the kept one. The kept one goes first: stopped in between,
/// what is left is the newer of the two.
pub fn remove(dir: &Path) -> io::Result<()> {
    let kept = remove_named(dir, KEPT_NAME);
    let between = remove_named(dir, BETWEEN_NAME);
    let file = remove_named(dir, FILE_NAME);
    let _ = sync_dir(dir);
    kept.and(between).and(file)
}

/// Removes the kept file only.
pub fn remove_kept(dir: &Path) -> io::Result<()> {
    remove_named(dir, KEPT_NAME)?;
    sync_dir(dir).or(Ok(()))
}

fn remove_named(dir: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(dir.join(name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Renames `from` to `to`, over whatever is there. Returns whether `from` was there.
fn rename_if_there(from: &Path, to: &Path) -> io::Result<bool> {
    match fs::rename(from, to) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// The recovery file becomes the kept file, in place of an older kept one. Without a
/// recovery file nothing changes: a kept one there stays.
pub fn set_aside(dir: &Path) -> io::Result<()> {
    if rename_if_there(&dir.join(FILE_NAME), &dir.join(KEPT_NAME))? {
        sync_dir(dir)?;
    }
    Ok(())
}

/// The kept file becomes the recovery file. Only for a folder with no recovery file.
pub fn bring_kept(dir: &Path) -> io::Result<()> {
    if rename_if_there(&dir.join(KEPT_NAME), &dir.join(FILE_NAME))? {
        sync_dir(dir)?;
    }
    Ok(())
}

/// The recovery file and the kept file change places; with only one of them there, it takes
/// the other's name. Every step is one rename, so wherever this stops both files are whole
/// under some name, and [`settle`] gives them their names at the next start.
pub fn swap(dir: &Path) -> io::Result<()> {
    settle(dir);
    let (file, kept, between) = (
        dir.join(FILE_NAME),
        dir.join(KEPT_NAME),
        dir.join(BETWEEN_NAME),
    );
    if rename_if_there(&kept, &between)? {
        rename_if_there(&file, &kept)?;
        fs::rename(&between, &file)?;
    } else {
        rename_if_there(&file, &kept)?;
    }
    sync_dir(dir)
}

/// Ends a [`swap`] that stopped half way. The kept file on its way goes on to be the
/// recovery file when that name is free (the recovery file is the kept one already), else
/// back to its own name. With both names taken it is left alone.
fn settle(dir: &Path) {
    let between = dir.join(BETWEEN_NAME);
    if !between.exists() {
        return;
    }
    let (file, kept) = (dir.join(FILE_NAME), dir.join(KEPT_NAME));
    let to = if !file.exists() {
        file
    } else if !kept.exists() {
        kept
    } else {
        return;
    };
    if let Err(e) = fs::rename(&between, &to).and_then(|()| sync_dir(dir)) {
        eprintln!("meloet: cannot rename {}: {e}", between.display());
    }
}

enum Job {
    Write {
        song: Box<Song>,
        path: Option<PathBuf>,
        cause: Cause,
        /// Told once the file is written (or failed to be).
        done: Vec<Sender<()>>,
        /// Told only when the file is written; let go of when it is not.
        written: Vec<Sender<()>>,
    },
    Remove,
    SetAside,
    Swap,
    RemoveKept,
}

/// The thread that writes and removes the recovery file and the kept one, in the order asked,
/// so that the core thread never waits for the disk. Of writes that pile up with nothing
/// else between them, only the last is done.
pub struct Writer {
    tx: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(dir: PathBuf) -> Writer {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("meloet-recovery".into())
            .spawn(move || writer_loop(&dir, &rx))
            .expect("failed to start the recovery thread");
        Writer {
            tx: Some(tx),
            thread: Some(thread),
        }
    }

    /// `done` is told once this song, or a later one written in its place, is done. `written`
    /// is told once this song, or a later one written in its place, is in the file; it is let
    /// go of when that write failed.
    pub fn write(
        &self,
        song: Box<Song>,
        path: Option<PathBuf>,
        cause: Cause,
        done: Vec<Sender<()>>,
        written: Vec<Sender<()>>,
    ) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Job::Write {
                song,
                path,
                cause,
                done,
                written,
            });
        }
    }

    /// Removes the recovery file and the kept one ([`remove`]).
    pub fn remove(&self) {
        self.send(Job::Remove);
    }

    /// [`set_aside`].
    pub fn set_aside(&self) {
        self.send(Job::SetAside);
    }

    /// [`swap`].
    pub fn swap(&self) {
        self.send(Job::Swap);
    }

    /// [`remove_kept`].
    pub fn remove_kept(&self) {
        self.send(Job::RemoveKept);
    }

    fn send(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
        }
    }
}

impl Drop for Writer {
    /// Waits for the jobs asked so far.
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn writer_loop(dir: &Path, rx: &Receiver<Job>) {
    // A job taken from the channel while looking for a later write.
    let mut ahead = None;
    while let Some(job) = ahead.take().or_else(|| rx.recv().ok()) {
        let failed = match job {
            Job::Write {
                mut song,
                mut path,
                mut cause,
                mut done,
                mut written,
            } => {
                loop {
                    match rx.try_recv() {
                        Ok(Job::Write {
                            song: s,
                            path: p,
                            cause: c,
                            done: d,
                            written: w,
                        }) => {
                            (song, path, cause) = (s, p, c);
                            done.extend(d);
                            written.extend(w);
                        }
                        Ok(other) => {
                            ahead = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let bytes = encode(&song, path.as_deref(), cause, now_ms());
                let result = write(dir, &bytes);
                if result.is_ok() {
                    for w in written {
                        let _ = w.send(());
                    }
                }
                for d in done {
                    let _ = d.send(());
                }
                result.err().map(|e| ("written", e))
            }
            Job::Remove => remove(dir).err().map(|e| ("removed", e)),
            Job::SetAside => set_aside(dir).err().map(|e| ("set aside", e)),
            Job::Swap => swap(dir).err().map(|e| ("set aside", e)),
            Job::RemoveKept => remove_kept(dir).err().map(|e| ("removed", e)),
        };
        if let Some((what, e)) = failed {
            eprintln!("meloet: the recovery file was not {what}: {e}");
        }
    }
}

#[cfg(test)]
mod tests;
