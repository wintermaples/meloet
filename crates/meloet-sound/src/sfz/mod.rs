//! Reads an SFZ file the person brings (text with the sample files beside it) and turns it
//! into a [`SampleBank`] (docs/architecture.md 27-25). Never called on the
//! audio thread.
//!
//! Followed: `<control>` (`default_path`, `note_offset`, `octave_offset`, `set_ccN`),
//! `<global>`, `<master>`, `<group>`, `<region>`; `sample`, `lokey`, `hikey`, `key`,
//! `pitch_keycenter`, `lovel`, `hivel`, `tune`, `transpose`, `pitch_keytrack`, `volume`, `pan`,
//! `amp_veltrack`, `offset`, `end`, `count`, `loop_mode`, `loop_start`, `loop_end` (and the
//! loop of a WAV file's `smpl` chunk), `ampeg_delay`, `ampeg_attack`, `ampeg_hold`,
//! `ampeg_decay`, `ampeg_sustain`, `ampeg_release`, `trigger=release`, `rt_decay`,
//! `seq_length`, `seq_position`, `lorand` and `hirand` (taken as turns), `group`, `off_by`,
//! `#define`, `#include`, comments. Everything else is counted in [`SfzFile::skipped`].

mod parse;
mod regions;
mod wav;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::sampler::{Budget, EnvShape, SampleBank, SfzPart, Shape, TOO_LONG, decode_file};
use parse::{Includes, Item, Parser};
use regions::{Env, LoopMode, Root, Rule};
use wav::SampleChunk;

/// The longest text file (the SFZ file and each file it includes).
pub const MAX_TEXT_BYTES: u64 = 4 << 20;
/// Files an SFZ file may include.
pub const MAX_TEXT_FILES: usize = 64;
/// Includes read, the same file again too: a library that includes one file for each key and
/// layer stays well under it, and `MAX_INCLUDED_BYTES` bounds the work anyway.
pub const MAX_INCLUDE_READS: usize = 1024;
/// The text of every include read, in all: four times the longest file, far more than
/// `MAX_REGIONS` regions take.
pub const MAX_INCLUDED_BYTES: u64 = 4 * MAX_TEXT_BYTES;
/// Folders a name may climb above the SFZ file's folder with `..`: libraries keep their samples
/// in `../Samples/`, some two folders up.
pub const MAX_UP: usize = 3;
/// The endings of the sample files the decoder reads: the formats and codecs this crate turns on
/// in symphonia (`Cargo.toml`), as their readers name them.
pub const SAMPLE_ENDINGS: [&str; 9] = [
    "wav", "wave", "aif", "aiff", "aifc", "flac", "ogg", "oga", "mp3",
];
/// The endings of the files `#include` reads: SFZ text. Any other file is never read, so an
/// SFZ file cannot take a person's notes into a copy.
pub const INCLUDE_ENDINGS: [&str; 2] = ["sfz", "sfzh"];
pub const MAX_REGIONS: usize = 20_000;
pub const MAX_SAMPLE_FILES: usize = 8_000;
/// The samples of one instrument in memory, at 16 bits.
pub const MAX_SAMPLE_BYTES: u64 = 2 << 30;
/// A region whose part of its file is shorter than this is left out.
const MIN_FRAMES: u64 = 4;
const MIN_LOOP_FRAMES: u64 = 8;
/// sfizz's decay and release fall by e^-9 (78.2 dB) in their time, a straight line in dB, and
/// take at least 6 ms; the player counts its times over 96 dB.
const FALL_DB: f32 = 78.17;
const RANGE_DB: f32 = 96.0;
const SHORTEST_FALL_S: f32 = 0.006;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SfzError {
    /// The file could not be opened or read; the text is the system's.
    Io(String),
    /// Not an SFZ file (no region at all, or text too long to be one).
    NotSfz(String),
    /// More regions, sample files or samples in memory than this meloet takes.
    TooBig,
    /// None of its regions can be played (no sample file found or read).
    NoSound,
}

impl fmt::Display for SfzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SfzError::Io(what) => write!(f, "could not read the file: {what}"),
            SfzError::NotSfz(what) => write!(f, "not an SFZ file: {what}"),
            SfzError::TooBig => write!(
                f,
                "more than {MAX_REGIONS} regions, {MAX_SAMPLE_FILES} sample files or {} MB \
                 of samples",
                MAX_SAMPLE_BYTES >> 20
            ),
            SfzError::NoSound => write!(f, "no region can be played"),
        }
    }
}

impl std::error::Error for SfzError {}

/// An opened SFZ file: its text is read and its sample files found; the samples are read
/// by [`SfzFile::load`].
pub struct SfzFile {
    path: PathBuf,
    rules: Vec<Rule>,
    /// For each rule, its file in `samples`.
    found: Vec<u32>,
    samples: Vec<PathBuf>,
    missing: Vec<String>,
    texts: Vec<PathBuf>,
    skipped: Vec<(String, u32)>,
    left_out: u32,
}

impl SfzFile {
    /// An SFZ file the person brings: its names reach at most `MAX_UP` folders above its own.
    pub fn open(path: &Path) -> Result<SfzFile, SfzError> {
        let path = std::path::absolute(path).map_err(|e| SfzError::Io(e.to_string()))?;
        let dir = path.parent().unwrap_or(Path::new("/"));
        let top = (dir.ancestors().take(MAX_UP + 1).last())
            .unwrap_or(dir)
            .to_path_buf();
        SfzFile::read(path, top)
    }

    /// The SFZ file of a copy meloet made (its own, or one in a pack): its names reach nothing
    /// above `folder`, and nothing between `folder` and the file is a link.
    pub fn open_copy(path: &Path, folder: &Path) -> Result<SfzFile, SfzError> {
        let io = |e: std::io::Error| SfzError::Io(e.to_string());
        let path = std::path::absolute(path).map_err(io)?;
        let folder = std::path::absolute(folder).map_err(io)?;
        let outside = || SfzError::Io(format!("not a plain file inside {}", folder.display()));
        let below = path.strip_prefix(&folder).map_err(|_| outside())?;
        let mut at = folder.clone();
        for part in below.components() {
            let Component::Normal(part) = part else {
                return Err(outside());
            };
            at.push(part);
            if std::fs::symlink_metadata(&at).map_err(io)?.is_symlink() {
                return Err(outside());
            }
        }
        SfzFile::read(path, folder)
    }

    /// Reads the file at `path` (absolute); no name in it reaches above `top`.
    fn read(path: PathBuf, top: PathBuf) -> Result<SfzFile, SfzError> {
        let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        let text = read_text(&path).map_err(|e| match e {
            TextError::Io(what) => SfzError::Io(what),
            TextError::TooLong => SfzError::NotSfz(format!("over {MAX_TEXT_BYTES} bytes")),
        })?;
        let mut finder = Finder::new(top);
        let mut includes = IncludeFiles {
            dir: &dir,
            finder: &mut finder,
            read: Vec::new(),
            reads: 0,
            bytes: 0,
            too_much: false,
        };
        let mut parser = Parser::new(&mut includes);
        parser.text(&text);
        let unread = std::mem::take(&mut parser.unread);
        let items = std::mem::take(&mut parser.items);
        let too_big = parser.too_big;
        drop(parser);
        if too_big {
            return Err(SfzError::TooBig);
        }
        let mut texts = vec![path.clone()];
        texts.extend(includes.read);
        if !items
            .iter()
            .any(|i| matches!(i, Item::Header(h) if h == "region"))
        {
            return Err(SfzError::NotSfz("no <region>".into()));
        }
        let read = regions::read(&items);
        let mut skipped = read.skipped;
        for name in unread {
            *skipped.entry(format!("#include \"{name}\"")).or_default() += 1;
        }
        if read.rules.len() > MAX_REGIONS {
            return Err(SfzError::TooBig);
        }

        let mut places: HashMap<PathBuf, u32> = HashMap::new();
        let mut samples = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        let mut rules = Vec::with_capacity(read.rules.len());
        let mut found = Vec::with_capacity(read.rules.len());
        for rule in read.rules {
            match finder.find(&dir, &rule.sample) {
                Some(file) => {
                    let next = samples.len() as u32;
                    let place = *places.entry(file.clone()).or_insert_with(|| {
                        samples.push(file);
                        next
                    });
                    rules.push(rule);
                    found.push(place);
                }
                None => {
                    if !missing.contains(&rule.sample) {
                        missing.push(rule.sample);
                    }
                }
            }
        }
        if samples.len() > MAX_SAMPLE_FILES {
            return Err(SfzError::TooBig);
        }
        Ok(SfzFile {
            path,
            rules,
            found,
            samples,
            missing,
            texts,
            skipped: skipped.into_iter().collect(),
            left_out: read.left_out,
        })
    }

    /// The name of the file without `.sfz`.
    pub fn name(&self) -> String {
        (self.path.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Regions whose sample file is found.
    pub fn regions(&self) -> usize {
        self.rules.len()
    }

    /// Regions left out: they do not sound before anything is played (key switches,
    /// controllers), or never here (`trigger=legato`).
    pub fn left_out(&self) -> u32 {
        self.left_out
    }

    /// Sample names (with `default_path`) that are not found, each once.
    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    /// Opcodes and headers this meloet does not follow, numbers written `N`, with how many
    /// times each came, in the order of their names.
    pub fn skipped(&self) -> &[(String, u32)] {
        &self.skipped
    }

    /// Every file it needs, each once: the SFZ file, the files it includes, the sample files
    /// found.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        (self.texts.iter().chain(&self.samples))
            .filter(|f| seen.insert(*f))
            .cloned()
            .collect()
    }

    /// The SFZ file and the files it includes.
    pub fn texts(&self) -> &[PathBuf] {
        &self.texts
    }

    /// The deepest folder that holds every file of [`SfzFile::files`].
    pub fn root(&self) -> PathBuf {
        let mut root: Vec<Component> = self
            .path
            .parent()
            .unwrap_or(Path::new("/"))
            .components()
            .collect();
        for file in self.files() {
            let parent: Vec<Component> = file
                .parent()
                .unwrap_or(Path::new("/"))
                .components()
                .collect();
            let same = root.iter().zip(&parent).take_while(|(a, b)| a == b).count();
            root.truncate(same);
        }
        root.iter().collect()
    }

    /// A drum kit: every region on at most three keys, and the regions do not follow the key
    /// (`pitch_keytrack=0`) or the file's or its folder's name says drum, kit or percussion.
    pub fn kit(&self) -> bool {
        let mut attack = self.rules.iter().filter(|r| !r.release_trigger).peekable();
        if attack.peek().is_none() {
            return false;
        }
        let narrow = attack.clone().all(|r| r.keys.1 - r.keys.0 < 3);
        let unpitched = attack.all(|r| r.keytrack_cents == 0.0);
        let names = [
            self.path.file_stem(),
            self.path.parent().and_then(|p| p.file_name()),
        ];
        let named = names.iter().flatten().any(|n| {
            let n = n.to_string_lossy().to_lowercase();
            ["drum", "kit", "perc"].iter().any(|w| n.contains(w))
        });
        narrow && (unpitched || named)
    }

    /// The keys a note starts a region on, lowest first.
    pub fn keys(&self) -> Vec<u8> {
        let mut has = [false; 128];
        for r in self.rules.iter().filter(|r| !r.release_trigger) {
            for key in r.keys.0..=r.keys.1 {
                has[usize::from(key)] = true;
            }
        }
        (0..=127u8).filter(|k| has[usize::from(*k)]).collect()
    }

    /// Reads the sample files on `threads` threads that live only for this call, and builds
    /// the bank. A file that does not read leaves its regions out.
    pub fn load(&self, threads: usize) -> Result<SampleBank, SfzError> {
        self.load_within(threads, MAX_SAMPLE_BYTES)
    }

    fn load_within(&self, threads: usize, max_bytes: u64) -> Result<SampleBank, SfzError> {
        let budget = (max_bytes / 2) as usize;
        let decoded = decode_all(&self.samples, threads, budget)?;
        let mut used = decoded.iter().flatten().map(|d| d.values()).sum::<usize>();

        // Every channel of every file that read, then the cuts of `offset` and `end`.
        let mut out: Vec<(f32, Vec<i16>)> = Vec::new();
        let mut first_of: Vec<Option<u32>> = Vec::with_capacity(decoded.len());
        let mut facts: Vec<Option<(usize, usize, SampleChunk)>> = Vec::with_capacity(decoded.len());
        for d in decoded {
            match d {
                Some(d) => {
                    first_of.push(Some(out.len() as u32));
                    facts.push(Some((d.channels.len(), d.frames, d.chunk)));
                    for channel in d.channels {
                        out.push((d.rate, channel));
                    }
                }
                None => {
                    first_of.push(None);
                    facts.push(None);
                }
            }
        }
        let mut cuts: HashMap<(u32, u64, u64), u32> = HashMap::new();
        let turns = turns(&self.rules);
        let groups = choke_bits(&self.rules);
        let mut parts = Vec::new();
        for (index, rule) in self.rules.iter().enumerate() {
            let file = self.found[index] as usize;
            let (Some(first), Some((channels, frames, chunk))) = (first_of[file], facts[file])
            else {
                continue;
            };
            let Some(turn) = turns[index] else {
                continue;
            };
            let frames = frames as u64;
            if frames < MIN_FRAMES {
                continue;
            }
            let last = rule.end.map_or(frames - 1, |e| e.min(frames - 1));
            let start = rule.offset;
            if start > last || last + 1 - start < MIN_FRAMES {
                continue;
            }
            let mode = match rule.loop_mode {
                _ if rule.release_trigger => LoopMode::OneShot,
                Some(mode) => mode,
                None if chunk.looped.is_some() => LoopMode::Continuous,
                None => LoopMode::NoLoop,
            };
            let loop_start = rule.loop_start.or(chunk.looped.map(|l| l.0)).unwrap_or(0);
            let loop_end = rule.loop_end.or(chunk.looped.map(|l| l.1)).unwrap_or(last);
            let fits = start <= loop_start
                && loop_start < loop_end
                && loop_end <= last
                && loop_end + 1 - loop_start >= MIN_LOOP_FRAMES;
            let looped =
                (matches!(mode, LoopMode::Continuous | LoopMode::Sustain) && fits).then(|| {
                    (
                        (loop_start - start) as usize,
                        (loop_end + 1 - start) as usize,
                    )
                });
            let root = match rule.root {
                Root::Key(k) => k,
                Root::FromSample => chunk.unity_key.map_or(60, i32::from),
            };
            let whole = start == 0 && last == frames - 1;
            for channel in 0..channels {
                let full = first + channel as u32;
                let sample = if whole {
                    full
                } else {
                    let next = out.len() as u32;
                    match cuts.get(&(full, start, last)) {
                        Some(&cut) => cut,
                        None => {
                            used += (last + 1 - start) as usize;
                            if used > budget {
                                return Err(SfzError::TooBig);
                            }
                            let data =
                                out[full as usize].1[start as usize..=last as usize].to_vec();
                            out.push((out[full as usize].0, data));
                            cuts.insert((full, start, last), next);
                            next
                        }
                    }
                };
                let side = match (channels, channel) {
                    (2, 0) => -1.0,
                    (2, _) => 1.0,
                    _ => 0.0,
                };
                let (choke_group, choked_by) = groups[index];
                parts.push(SfzPart {
                    sample,
                    keys: rule.keys,
                    velocities: rule.velocities,
                    root: root.clamp(0, 127) as u8,
                    tune_cents: rule.tune_cents,
                    keytrack_cents: rule.keytrack_cents,
                    gain_db: rule.volume_db,
                    side,
                    pan: rule.pan,
                    veltrack: rule.veltrack,
                    looped,
                    loop_until_release: mode == LoopMode::Sustain && looped.is_some(),
                    one_shot: mode == LoopMode::OneShot,
                    release_trigger: rule.release_trigger,
                    rt_decay_db_per_s: rule.rt_decay,
                    turn,
                    choke_group,
                    choked_by,
                    envelope: envelope(&rule.env),
                });
            }
        }
        if parts.is_empty() {
            return Err(SfzError::NoSound);
        }
        // Files only cuts were made of are not kept.
        let mut keep = vec![false; out.len()];
        for p in &parts {
            keep[p.sample as usize] = true;
        }
        let mut new_place = vec![0u32; out.len()];
        let mut kept = Vec::with_capacity(out.len());
        for (i, sample) in out.into_iter().enumerate() {
            if keep[i] {
                new_place[i] = kept.len() as u32;
                kept.push(sample);
            }
        }
        for p in &mut parts {
            p.sample = new_place[p.sample as usize];
        }
        Ok(SampleBank::from_sfz(self.name(), kept, parts))
    }
}

/// The player's volume envelope for SFZ's.
fn envelope(env: &Env) -> EnvShape {
    let over_range = |seconds: f32| seconds.max(SHORTEST_FALL_S) * RANGE_DB / FALL_DB;
    let level = env.sustain / 100.0;
    EnvShape {
        delay_s: env.delay,
        attack_s: env.attack,
        hold_s: env.hold,
        decay_s: over_range(env.decay),
        sustain: if level <= 0.0 {
            1.0
        } else {
            (-20.0 * level.log10() / RANGE_DB).clamp(0.0, 1.0)
        },
        release_s: over_range(env.release),
        key_hold: 0.0,
        key_decay: 0.0,
    }
}

/// For each rule, its turn: `Some(None)` plays every time, `Some(Some((turn, turns)))` on one
/// turn of several, `None` never (a `seq_position` past its `seq_length`). Regions that split
/// `lorand` and `hirand` between them on the same keys and velocities take turns in the order
/// of their `lorand`: the player picks by turns, not by chance.
fn turns(rules: &[Rule]) -> Vec<Option<Option<(u32, u32)>>> {
    type Set = (bool, (u8, u8), (u8, u8));
    let mut lows: BTreeMap<Set, Vec<u32>> = BTreeMap::new();
    let by_chance = |r: &Rule| r.seq.1 <= 1 && (r.rand.0 > 0.0 || r.rand.1 < 1.0);
    for r in rules.iter().filter(|r| by_chance(r)) {
        let low = (r.rand.0 * 1_000_000.0) as u32;
        let list = lows
            .entry((r.release_trigger, r.keys, r.velocities))
            .or_default();
        if !list.contains(&low) {
            list.push(low);
        }
    }
    for list in lows.values_mut() {
        list.sort_unstable();
    }
    rules
        .iter()
        .map(|r| {
            if r.seq.1 > 1 {
                let turn = r.seq.0 - 1;
                return (turn < r.seq.1).then_some(Some((turn, r.seq.1)));
            }
            if !by_chance(r) {
                return Some(None);
            }
            let list = &lows[&(r.release_trigger, r.keys, r.velocities)];
            let low = (r.rand.0 * 1_000_000.0) as u32;
            let turn = list.iter().position(|l| *l == low).unwrap_or(0) as u32;
            Some((list.len() > 1).then_some((turn, list.len() as u32)))
        })
        .collect()
}

/// For each rule, (the bit of its own group, the bit of the group that stops it). Only groups
/// some region's `off_by` names get a bit, the first 64 of them.
fn choke_bits(rules: &[Rule]) -> Vec<(u64, u64)> {
    let mut named: Vec<i64> = Vec::new();
    for r in rules {
        if let Some(by) = r.off_by
            && !named.contains(&by)
        {
            named.push(by);
        }
    }
    let bit = |group: i64| {
        (named.iter().position(|g| *g == group))
            .and_then(|place| 1_u64.checked_shl(place as u32))
            .unwrap_or(0)
    };
    rules
        .iter()
        .map(|r| (bit(r.group), r.off_by.map_or(0, bit)))
        .collect()
}

enum TextError {
    Io(String),
    TooLong,
}

/// Whether the file's ending is one of [`SAMPLE_ENDINGS`], in either case.
pub fn has_sample_ending(path: &Path) -> bool {
    has_ending(path, &SAMPLE_ENDINGS)
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    (path.extension().and_then(|e| e.to_str()))
        .is_some_and(|e| endings.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// A plain file, not a link, a folder, a pipe or a device: one that can be opened and read to
/// its end without waiting.
fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// The SFZ file the person picked may be a link; what it names was found without links.
fn read_text(path: &Path) -> Result<String, TextError> {
    let io = |e: std::io::Error| TextError::Io(e.to_string());
    let facts = std::fs::metadata(path).map_err(io)?;
    if !facts.is_file() {
        return Err(TextError::Io("not a plain file".into()));
    }
    if facts.len() > MAX_TEXT_BYTES {
        return Err(TextError::TooLong);
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(io)?;
    (file.take(MAX_TEXT_BYTES + 1))
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(TextError::TooLong);
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

struct IncludeFiles<'a> {
    /// `#include` names are counted from the folder of the first file.
    dir: &'a Path,
    finder: &'a mut Finder,
    read: Vec<PathBuf>,
    /// Every read, of the same file again too, and the bytes read.
    reads: usize,
    bytes: u64,
    too_much: bool,
}

impl Includes for IncludeFiles<'_> {
    fn read(&mut self, name: &str) -> Option<String> {
        let text_name = has_ending(Path::new(&name.replace('\\', "/")), &INCLUDE_ENDINGS);
        if !text_name || self.read.len() >= MAX_TEXT_FILES {
            return None;
        }
        if self.reads == MAX_INCLUDE_READS {
            self.too_much = true;
            return None;
        }
        self.reads += 1;
        let path = self.finder.find(self.dir, name)?;
        let text = read_text(&path).ok()?;
        self.bytes += text.len() as u64;
        if self.bytes > MAX_INCLUDED_BYTES {
            self.too_much = true;
            return None;
        }
        if !self.read.contains(&path) {
            self.read.push(path);
        }
        Some(text)
    }

    fn too_much(&self) -> bool {
        self.too_much
    }
}

/// Finds files by the names an SFZ file gives them: `/` or `\` between folders, `..` up, and
/// letters in the other case when the name as written is not there (files made on a PC that
/// does not tell cases apart). Not followed: a name from the root, `..` above `top`, a hidden
/// name (`.ssh`), a link. What it finds is a plain file.
struct Finder {
    /// The highest folder a name may reach.
    top: PathBuf,
    folders: HashMap<PathBuf, Listing>,
}

/// The names in a folder, once read: each in lower case with its path and whether it is a
/// link (or cannot be told), and the names as they are.
struct Listing {
    lower: Vec<(String, PathBuf, bool)>,
    names: HashSet<OsString>,
}

impl Listing {
    fn of(dir: &Path) -> Listing {
        let mut listing = Listing {
            lower: Vec::new(),
            names: HashSet::new(),
        };
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let link = e.file_type().ok().is_none_or(|t| t.is_symlink());
            let name = e.file_name();
            let lower = name.to_string_lossy().to_lowercase();
            listing.lower.push((lower, e.path(), link));
            listing.names.insert(name);
        }
        listing
    }
}

impl Finder {
    fn new(top: PathBuf) -> Finder {
        Finder {
            top,
            folders: HashMap::new(),
        }
    }

    /// `dir` is `top` or a folder below it.
    fn find(&mut self, dir: &Path, name: &str) -> Option<PathBuf> {
        let name = name.replace('\\', "/");
        let drive = name.as_bytes().get(1) == Some(&b':');
        if name.is_empty() || name.starts_with('/') || drive {
            return None;
        }
        let mut at = dir.to_path_buf();
        for part in name.split('/') {
            match part {
                "" | "." => continue,
                ".." => {
                    if at == self.top || !at.pop() {
                        return None;
                    }
                    continue;
                }
                _ => {}
            }
            // One plain name: not hidden, and not a drive that would take the place of `at`.
            if part.starts_with('.') || Path::new(part).file_name() != Some(part.as_ref()) {
                return None;
            }
            let exact = at.join(part);
            let lower = part.to_lowercase();
            let there = match std::fs::symlink_metadata(&exact) {
                Ok(facts) if facts.is_symlink() => return None,
                Ok(_) => true,
                Err(_) => false,
            };
            let listed = (self.folders.entry(at.clone())).or_insert_with(|| Listing::of(&at));
            if there {
                // A disk that ignores case finds `C4.wav` for `c4.wav`: the file's own name is
                // taken then, so one file is always one path.
                let other_case = !listed.names.contains(OsStr::new(part));
                let own = (other_case.then(|| listed.lower.iter().find(|(n, _, _)| *n == lower)))
                    .flatten();
                at = own.map_or(exact, |(_, p, _)| p.clone());
                continue;
            }
            let (_, path, link) = listed.lower.iter().find(|(n, _, _)| *n == lower)?;
            if *link {
                return None;
            }
            at = path.clone();
        }
        plain_file(&at).then_some(at)
    }
}

/// One sample file in memory, a vector for each channel.
struct Decoded {
    rate: f32,
    frames: usize,
    channels: Vec<Vec<i16>>,
    chunk: SampleChunk,
}

impl Decoded {
    fn values(&self) -> usize {
        self.channels.iter().map(Vec::len).sum()
    }
}

/// Decodes every file; `None` for one that does not read. More than `budget` values in all
/// is [`SfzError::TooBig`]; the threads share it, so they never hold more together.
fn decode_all(
    paths: &[PathBuf],
    threads: usize,
    budget: usize,
) -> Result<Vec<Option<Decoded>>, SfzError> {
    let threads = threads.clamp(1, paths.len().max(1));
    let next = AtomicUsize::new(0);
    let budget = Budget::new(budget);
    let work = || {
        let mut done = Vec::new();
        while !budget.over() {
            let index = next.fetch_add(1, Relaxed);
            let Some(path) = paths.get(index) else { break };
            if !plain_file(path) {
                done.push((index, None));
                continue;
            }
            let decoded = match decode_file(path, &budget, Shape::PerChannel) {
                Ok(file) => Some(Decoded {
                    rate: file.rate,
                    frames: file.frames,
                    channels: file.data,
                    chunk: wav::sample_chunk(path).unwrap_or_default(),
                }),
                Err(e) if e.what == TOO_LONG => None,
                Err(e) => {
                    eprintln!("meloet: {e}");
                    None
                }
            };
            done.push((index, decoded));
        }
        done
    };
    let mut all = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let mut all = Vec::with_capacity(paths.len());
        for worker in workers {
            if let Ok(done) = worker.join() {
                all.extend(done);
            }
        }
        all
    });
    if budget.over() {
        return Err(SfzError::TooBig);
    }
    all.sort_by_key(|(index, _)| *index);
    let mut out: Vec<Option<Decoded>> = (0..paths.len()).map(|_| None).collect();
    for (index, decoded) in all {
        out[index] = decoded;
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
