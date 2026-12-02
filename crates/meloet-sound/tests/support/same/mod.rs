//! Renders songs of the built-in sounds and effects on the real engine and keeps everything
//! that comes out of it: every sample, the meters after every block, the heard position,
//! what is handed back while recording, and the rings for listening. Two takes of a song are
//! compared bit for bit; where they part, the report says where first and by how much.
//!
//! A song is rendered as a stream renders it ([`Mode::Live`]: commands taken at the head of a
//! block, keys and the device's timing) or as an export does ([`Mode::Export`], meloet-core's
//! `export/render.rs`: commands taken between blocks with `Engine::settle`, nothing cut at
//! 0 dB, no timing, no rings for listening). Both go through `Engine::process`.
#![allow(dead_code)]

pub mod songs;

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

use meloet_engine::crew::CrewPriority;
use meloet_engine::{
    AnalysisReader, AutoLane, BlockTiming, ClipRegion, ClipTable, Effect, Engine, EngineCommand,
    EngineConfig, EngineParts, InputFeed, InputTap, Instrument, MidiIn, MixStrip, Sequence,
    StreamChunk, StreamLayout, StreamWant, StreamWants, StreamWriter, TrackSet, TransportState,
    input_ends, stream_ring,
};
use meloet_model::effects::EffectKind;
use meloet_model::{TempoMap, Timeline};
use meloet_sound::effects::create;

pub use songs::{Kit, Song, songs};

pub const RATE: u32 = 48_000;
/// When the first block is called, on the clock of [`MidiIn::t_us`].
const BASE_US: u64 = 1_000_000;
/// From a block's callback to its first frame at the DAC.
const DAC_US: u64 = 5_000;
/// The frames of a vocal track's ring the feeder keeps waiting.
const FEED_FRAMES: usize = RATE as usize;
/// The returns whose meters are kept: the songs send to A and B only.
const RETURNS_KEPT: usize = 2;
/// How long an export lets the engine rest before it plays (`REST_S` of `export/render.rs`).
const EXPORT_REST_S: f64 = 0.25;

/// How a song is cut into device blocks: these sizes in turn, and the most the engine renders
/// at once (a larger block is rendered in pieces).
pub struct Plan {
    pub name: &'static str,
    pub max_frames: usize,
    pub sizes: &'static [usize],
}

pub const PLANS: [Plan; 8] = [
    Plan {
        name: "mixed",
        max_frames: 1024,
        sizes: &[256, 128, 333, 64, 512, 7],
    },
    Plan {
        name: "b256",
        max_frames: 1024,
        sizes: &[256],
    },
    Plan {
        name: "b128",
        max_frames: 1024,
        sizes: &[128],
    },
    Plan {
        name: "b333",
        max_frames: 1024,
        sizes: &[333],
    },
    Plan {
        name: "b64",
        max_frames: 1024,
        sizes: &[64],
    },
    Plan {
        name: "b512",
        max_frames: 1024,
        sizes: &[512],
    },
    Plan {
        name: "b7",
        max_frames: 1024,
        sizes: &[7],
    },
    Plan {
        name: "pieces",
        max_frames: 96,
        sizes: &[333, 512, 7, 256, 1000],
    },
];

/// One rendering of a song.
#[derive(Clone, Copy)]
pub struct Run {
    pub plan: &'static Plan,
    /// Threads besides the audio thread that render tracks.
    pub workers: usize,
    /// Not 0: the threads spin or yield for random times as they hand out the tracks (only
    /// when the engine is built with its `dev-hooks`).
    pub jitter: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Live,
    Export,
}

/// The engine of a run. With workers they take part in every block, at the priority they
/// start with, so that all of them can at once.
fn engine(run: &Run) -> EngineParts {
    let mut parts = Engine::new(EngineConfig {
        sample_rate: RATE,
        max_frames: run.plan.max_frames,
        workers: run.workers,
        worker_priority: CrewPriority::Normal,
        ..EngineConfig::default()
    });
    assert_eq!(parts.engine.crew_fit(), run.workers);
    parts.engine.crew_always();
    parts.engine.crew_jitter(run.jitter);
    parts
}

pub fn render(song: &Song, run: &Run, kit: &Kit) -> Take {
    let mut rig = Rig::new(song, run);
    (song.play)(&mut rig, kit);
    rig.take()
}

// --- What is kept ---

#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    F32(Vec<f32>),
    F64(Vec<f64>),
    Text(Vec<String>),
}

impl Values {
    fn len(&self) -> usize {
        match self {
            Values::F32(v) => v.len(),
            Values::F64(v) => v.len(),
            Values::Text(v) => v.len(),
        }
    }
}

/// Values in rows of `width`, one row a frame or one a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub name: String,
    pub width: usize,
    /// A row is a frame at [`RATE`]; else a block.
    pub frames: bool,
    /// What each column of a row is; may be empty.
    pub labels: Vec<String>,
    pub values: Values,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Take {
    pub lanes: Vec<Lane>,
}

const MAGIC: &[u8; 12] = b"meloet-same\0";
const VERSION: u32 = 1;

impl Take {
    pub fn lane(&self, name: &str) -> Option<&Lane> {
        self.lanes.iter().find(|l| l.name == name)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        fn text(b: &mut Vec<u8>, s: &str) {
            b.extend((s.len() as u32).to_le_bytes());
            b.extend(s.as_bytes());
        }
        let mut b = Vec::new();
        b.extend(MAGIC);
        b.extend(VERSION.to_le_bytes());
        b.extend((self.lanes.len() as u32).to_le_bytes());
        for lane in &self.lanes {
            text(&mut b, &lane.name);
            b.extend((lane.width as u32).to_le_bytes());
            b.push(u8::from(lane.frames));
            b.extend((lane.labels.len() as u32).to_le_bytes());
            for label in &lane.labels {
                text(&mut b, label);
            }
            let kind = match lane.values {
                Values::F32(_) => 0u8,
                Values::F64(_) => 1,
                Values::Text(_) => 2,
            };
            b.push(kind);
            b.extend((lane.values.len() as u64).to_le_bytes());
            match &lane.values {
                Values::F32(v) => v.iter().for_each(|x| b.extend(x.to_bits().to_le_bytes())),
                Values::F64(v) => v.iter().for_each(|x| b.extend(x.to_bits().to_le_bytes())),
                Values::Text(v) => v.iter().for_each(|s| text(&mut b, s)),
            }
        }
        b
    }

    pub fn from_bytes(bytes: &[u8]) -> io::Result<Take> {
        let mut r = Reader(bytes);
        if r.take(MAGIC.len())? != MAGIC || r.u32()? != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a take of this version",
            ));
        }
        let mut take = Take::default();
        for _ in 0..r.u32()? {
            let name = r.text()?;
            let width = r.u32()? as usize;
            let frames = r.take(1)?[0] != 0;
            let labels = (0..r.u32()?).map(|_| r.text()).collect::<io::Result<_>>()?;
            let kind = r.take(1)?[0];
            let count = r.u64()? as usize;
            let values = match kind {
                0 => Values::F32(
                    (0..count)
                        .map(|_| r.u32().map(f32::from_bits))
                        .collect::<io::Result<_>>()?,
                ),
                1 => Values::F64(
                    (0..count)
                        .map(|_| r.u64().map(f64::from_bits))
                        .collect::<io::Result<_>>()?,
                ),
                _ => Values::Text((0..count).map(|_| r.text()).collect::<io::Result<_>>()?),
            };
            take.lanes.push(Lane {
                name,
                width,
                frames,
                labels,
                values,
            });
        }
        Ok(take)
    }

    /// What the take holds, in short: that a song sounds and does what it is for.
    pub fn summary(&self) -> String {
        let f32s = |name: &str| match self.lane(name).map(|l| &l.values) {
            Some(Values::F32(v)) => v.as_slice(),
            _ => &[],
        };
        let out = f32s("out");
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let mut text = format!(
            "{:.1} s, peak {:.1} dB",
            out.len() as f64 / 2.0 / f64::from(RATE),
            db(f64::from(peak))
        );
        if let Some(meters) = self.lane("meters") {
            let heard = |prefix: &str| {
                let columns: Vec<usize> = (meters.labels.iter().enumerate())
                    .filter(|(_, l)| l.starts_with(prefix))
                    .map(|(i, _)| i)
                    .collect();
                let width = meters.width.max(1);
                let names: std::collections::BTreeSet<&str> = (columns.iter())
                    .filter(|&&c| {
                        f32s("meters")
                            .iter()
                            .skip(c)
                            .step_by(width)
                            .any(|v| *v > 0.0)
                    })
                    .map(|&c| {
                        meters.labels[c]
                            .trim_end_matches(".L")
                            .trim_end_matches(".R")
                    })
                    .collect();
                let all = columns.len() / 2;
                format!("{}/{all}", names.len())
            };
            text += &format!(
                ", heard: tracks {}, returns {}, folders {}",
                heard("track "),
                heard("return "),
                heard("folder ")
            );
        }
        if let Some(Values::Text(events)) = self.lane("events").map(|l| &l.values) {
            text += &format!(", {} events", events.len());
        }
        if let Some(Values::F32(master)) = self.lane("master").map(|l| &l.values) {
            let missing = master.chunks(5).map(|row| row[4]).fold(0.0, f32::max);
            let clipped = master.chunks(5).filter(|row| row[1] > 0.0).count();
            text += &format!(", {missing} frames missing, {clipped} blocks clipped");
        }
        for ring in ["analysis", "compare", "watch"] {
            if self.lane(ring).is_some() {
                let lane = self.lane(ring).unwrap();
                let frames = f32s(ring).len() / lane.width.max(1);
                text += &format!(", {ring} {frames} frames");
            }
        }
        text
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, self.to_bytes())
    }

    pub fn read(path: &Path) -> io::Result<Take> {
        Take::from_bytes(&std::fs::read(path)?)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn text(&mut self) -> io::Result<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

// --- Comparing ---

/// How one lane of a take compares with the same lane of the reference.
#[derive(Clone, Debug, PartialEq)]
pub enum Parted {
    Same,
    /// Only one of the two has the lane.
    Missing {
        in_reference: bool,
    },
    Numbers {
        /// Values that differ in their bits, over the length both have.
        count: usize,
        len: [usize; 2],
        /// The first value that differs.
        first: usize,
        /// The largest difference (infinite when one of the two is not finite), where, and
        /// the largest value of the reference's lane.
        max: f64,
        max_at: usize,
        peak: f64,
    },
    Text {
        count: usize,
        len: [usize; 2],
        first: usize,
        lines: [String; 2],
    },
}

pub struct Report {
    pub name: String,
    pub lanes: Vec<(Lane, Parted)>,
}

fn numbers(a: &[f64], b: &[f64], same: impl Fn(usize) -> bool) -> Parted {
    let n = a.len().min(b.len());
    let mut count = 0;
    let (mut first, mut max, mut max_at) = (usize::MAX, 0.0f64, 0);
    for i in (0..n).filter(|&i| !same(i)) {
        count += 1;
        first = first.min(i);
        let d = if a[i].is_finite() && b[i].is_finite() {
            (a[i] - b[i]).abs()
        } else {
            f64::INFINITY
        };
        if d > max || count == 1 {
            (max, max_at) = (d, i);
        }
    }
    if count == 0 && a.len() == b.len() {
        return Parted::Same;
    }
    let peak = (a.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    Parted::Numbers {
        count,
        len: [a.len(), b.len()],
        first: if count == 0 { n } else { first },
        max,
        max_at,
        peak,
    }
}

fn parted(reference: &Values, now: &Values) -> Parted {
    match (reference, now) {
        (Values::F32(a), Values::F32(b)) => {
            let wide = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>();
            numbers(&wide(a), &wide(b), |i| a[i].to_bits() == b[i].to_bits())
        }
        (Values::F64(a), Values::F64(b)) => numbers(a, b, |i| a[i].to_bits() == b[i].to_bits()),
        (Values::Text(a), Values::Text(b)) => {
            let n = a.len().min(b.len());
            let differ: Vec<usize> = (0..n).filter(|&i| a[i] != b[i]).collect();
            if differ.is_empty() && a.len() == b.len() {
                return Parted::Same;
            }
            let first = differ.first().copied().unwrap_or(n);
            let line = |v: &[String]| v.get(first).cloned().unwrap_or_default();
            Parted::Text {
                count: differ.len(),
                len: [a.len(), b.len()],
                first,
                lines: [line(a), line(b)],
            }
        }
        _ => Parted::Missing {
            in_reference: false,
        },
    }
}

/// `now` against `reference`, lane by lane.
pub fn compare(name: &str, reference: &Take, now: &Take) -> Report {
    let mut lanes = Vec::new();
    for lane in &reference.lanes {
        let parted = match now.lane(&lane.name) {
            Some(other) => parted(&lane.values, &other.values),
            None => Parted::Missing { in_reference: true },
        };
        lanes.push((lane.clone(), parted));
    }
    for lane in (now.lanes.iter()).filter(|l| reference.lane(&l.name).is_none()) {
        let parted = Parted::Missing {
            in_reference: false,
        };
        lanes.push((lane.clone(), parted));
    }
    Report {
        name: name.to_string(),
        lanes,
    }
}

pub fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

impl Report {
    pub fn same(&self) -> bool {
        self.lanes.iter().all(|(_, p)| *p == Parted::Same)
    }

    /// The largest difference of the sound that comes out; 0 when it is the same.
    pub fn out_max(&self) -> f64 {
        match self.lanes.iter().find(|(l, _)| l.name == "out") {
            Some((_, Parted::Numbers { max, len, .. })) if len[0] == len[1] => *max,
            Some((_, Parted::Same)) => 0.0,
            _ => f64::INFINITY,
        }
    }
}

impl Lane {
    fn place(&self, index: usize) -> String {
        let width = self.width.max(1);
        let (row, column) = (index / width, index % width);
        let column = match self.labels.get(column) {
            Some(label) => label.clone(),
            None => format!("{column}"),
        };
        if self.frames {
            let s = row as f64 / f64::from(RATE);
            format!("frame {row} ({s:.4} s) {column}")
        } else {
            format!("block {row} {column}")
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.same() {
            return writeln!(f, "same     {}", self.name);
        }
        writeln!(f, "PARTED   {}", self.name)?;
        for (lane, parted) in &self.lanes {
            let name = &lane.name;
            match parted {
                Parted::Same => {}
                Parted::Missing { in_reference } => {
                    let side = if *in_reference {
                        "now"
                    } else {
                        "the reference"
                    };
                    writeln!(f, "  {name}: not in {side}")?;
                }
                Parted::Numbers {
                    count,
                    len,
                    first,
                    max,
                    max_at,
                    peak,
                } => {
                    if len[0] != len[1] {
                        writeln!(f, "  {name}: {} values, now {}", len[0], len[1])?;
                    }
                    if *count > 0 {
                        writeln!(
                            f,
                            "  {name}: {count} of {} differ; first at {}; most {max:.3e} \
                             ({:.1} dB) at {}; peak {peak:.3}",
                            len[0].min(len[1]),
                            lane.place(*first),
                            db(*max),
                            lane.place(*max_at),
                        )?;
                    }
                }
                Parted::Text {
                    count,
                    len,
                    first,
                    lines,
                } => {
                    writeln!(
                        f,
                        "  {name}: {count} of {} lines differ ({} and now {} lines); \
                         first, line {first}:\n    was: {}\n    now: {}",
                        len[0].min(len[1]),
                        len[0],
                        len[1],
                        lines[0],
                        lines[1],
                    )?;
                }
            }
        }
        Ok(())
    }
}

// --- The rig ---

/// Plays the read-ahead thread for the vocal tracks: every frame it puts into a ring is made
/// from the song frame it is of, so it is the same however the engine asks.
struct Feeder {
    track: usize,
    writer: StreamWriter,
    /// The generation it feeds, how it lies on the song, and the next frame to put in.
    now: Option<(u32, StreamLayout, u64)>,
    fresh: bool,
}

/// What a vocal track's ring holds at a song frame: a saw on the left, another on the right.
fn clip_sample(track: usize, song: u64) -> [f32; 2] {
    let period = 97 + track as u64 * 31;
    let left = (song % period) as f32 / period as f32 - 0.5;
    let right = ((song * 3) % (period + 7)) as f32 / (period + 7) as f32 - 0.5;
    [0.4 * left, 0.3 * right]
}

/// What the PC's input gives at its frame `n`, on two channels.
fn input_sample(n: u64) -> [f32; 2] {
    let left = (n % 211) as f32 / 211.0 - 0.5;
    let right = ((n * 5) % 307) as f32 / 307.0 - 0.5;
    [0.3 * left, 0.2 * right]
}

pub struct Rig {
    pub parts: EngineParts,
    mode: Mode,
    plan: &'static Plan,
    block: usize,
    frames: u64,
    out: Vec<f32>,
    tracks: usize,
    folders: usize,
    keys: Vec<MidiIn>,
    maps: Vec<(u32, Arc<TempoMap>)>,
    feeders: Vec<Feeder>,
    wants: Option<StreamWants>,
    input: Option<(InputTap, u64)>,
    analysis: Option<AnalysisReader>,
    silent: TrackSet,
    key_only: TrackSet,
    // What is kept.
    sound: Vec<f32>,
    meters: Vec<f32>,
    master: Vec<f32>,
    heard: Vec<f64>,
    sizes: Vec<f32>,
    events: Vec<String>,
    ring: Vec<f32>,
    reference: Vec<f32>,
    compared: Vec<f32>,
    watched: Vec<f32>,
    serials: Vec<f64>,
}

impl Rig {
    pub fn new(song: &Song, run: &Run) -> Rig {
        let mut parts = engine(run);
        if song.mode == Mode::Export {
            parts.engine.prepare(RATE);
            parts.engine.keep_overs();
        }
        let wants = parts.handle.take_stream_wants();
        let analysis = if song.listen {
            parts.handle.take_analysis()
        } else {
            None
        };
        let (map, map_gen) = parts.handle.tempo_map();
        let maps = vec![(map_gen, map.clone())];
        Rig {
            parts,
            mode: song.mode,
            plan: run.plan,
            block: 0,
            frames: 0,
            out: vec![0.0; 2 * run.plan.sizes.iter().max().copied().unwrap_or(1)],
            tracks: song.tracks,
            folders: song.folders,
            keys: Vec::new(),
            maps,
            feeders: Vec::new(),
            wants,
            input: None,
            analysis,
            silent: TrackSet::default(),
            key_only: TrackSet::default(),
            sound: Vec::new(),
            meters: Vec::new(),
            master: Vec::new(),
            heard: Vec::new(),
            sizes: Vec::new(),
            events: Vec::new(),
            ring: Vec::new(),
            reference: Vec::new(),
            compared: Vec::new(),
            watched: Vec::new(),
            serials: Vec::new(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// When the next block is called, on the clock of [`MidiIn::t_us`].
    pub fn now_us(&self) -> u64 {
        BASE_US + self.frames * 1_000_000 / u64::from(RATE)
    }

    /// The map last sent to the engine.
    pub fn map_now(&self) -> Arc<TempoMap> {
        self.parts.handle.tempo_map().0.clone()
    }

    fn settle(&mut self) {
        loop {
            self.parts.engine.settle();
            if self.parts.handle.drop_retired() == 0 {
                break;
            }
        }
    }

    /// Every command is taken, in the order sent: while a stream runs at the head of a later
    /// block, in an export at once.
    pub fn send(&mut self, mut command: EngineCommand) {
        match self.mode {
            Mode::Live => self.parts.handle.queue(command),
            Mode::Export => {
                loop {
                    command = match self.parts.handle.send(command) {
                        Ok(()) => break,
                        Err(command) => command,
                    };
                    self.settle();
                }
                self.settle();
            }
        }
    }

    fn sent(&mut self, sent: Result<(), EngineCommand>) {
        match (sent, self.mode) {
            (Ok(()), Mode::Live) => {}
            (Ok(()), Mode::Export) => self.settle(),
            (Err(command), _) => self.send(command),
        }
    }

    pub fn instrument(&mut self, track: usize, instrument: Box<dyn Instrument>) {
        let sent = self.parts.handle.swap_instrument(track, instrument);
        self.sent(sent);
    }

    pub fn try_instrument(&mut self, track: usize, instrument: Box<dyn Instrument>) {
        let sent = self.parts.handle.try_instrument(track, instrument);
        self.sent(sent);
    }

    pub fn sample_on_beat(&mut self, instrument: Box<dyn Instrument>) {
        let sent = self.parts.handle.play_sample_on_beat(instrument);
        self.sent(sent);
    }

    pub fn effect(&mut self, strip: MixStrip, slot: usize, effect: Option<Box<dyn Effect>>) {
        let sent = self.parts.handle.set_effect(strip, slot, effect);
        self.sent(sent);
    }

    /// A built-in effect with these values set.
    pub fn builtin(
        &mut self,
        strip: MixStrip,
        slot: usize,
        kind: EffectKind,
        params: &[(u32, f32)],
    ) {
        let mut effect = create(kind);
        for &(param, value) in params {
            effect.set_param(param, value);
        }
        self.effect(strip, slot, Some(effect));
    }

    pub fn voice_effects(&mut self, track: usize, effects: Option<Box<dyn Effect>>) {
        let sent = self.parts.handle.set_voice_effects(track, effects);
        self.sent(sent);
    }

    pub fn sequence(&mut self, track: usize, sequence: Sequence) {
        let sent = self.parts.handle.swap_sequence(track, sequence);
        self.sent(sent);
    }

    pub fn grow(&mut self, track: usize, sequence: Sequence) {
        let sent = self.parts.handle.grow_sequence(track, sequence);
        self.sent(sent);
    }

    pub fn lanes(&mut self, track: usize, lanes: Vec<AutoLane>) {
        let sent = self.parts.handle.set_automation(track, lanes);
        self.sent(sent);
    }

    pub fn master_lanes(&mut self, lanes: Vec<AutoLane>) {
        let sent = self.parts.handle.set_master_automation(lanes);
        self.sent(sent);
    }

    pub fn map(&mut self, timeline: &Timeline) {
        let map = Arc::new(TempoMap::new(timeline));
        match self.mode {
            Mode::Live => self.parts.handle.queue_tempo_map(map),
            Mode::Export => {
                while self.parts.handle.set_tempo_map(map.clone()).is_err() {
                    self.settle();
                }
                self.settle();
            }
        }
        let (map, map_gen) = self.parts.handle.tempo_map();
        self.maps.push((map_gen, map.clone()));
    }

    /// The tracks whose sequence does not play; remembered for [`Rig::export_from`].
    pub fn silent(&mut self, tracks: &[usize]) {
        self.silent = tracks.iter().copied().collect();
        let tracks = self.silent;
        self.send(EngineCommand::SetSilentTracks { tracks });
    }

    /// The tracks only the keys hear; remembered for [`Rig::export_from`].
    pub fn key_only(&mut self, tracks: &[usize]) {
        self.key_only = tracks.iter().copied().collect();
        let tracks = self.key_only;
        self.send(EngineCommand::SetKeyOnlyTracks { tracks });
    }

    /// The vocal clips of a track, in song frames. The first time, the track gets a ring
    /// and a feeder for it.
    pub fn clips(&mut self, track: usize, regions: Vec<ClipRegion>, refeed: bool) {
        if !self.feeders.iter().any(|f| f.track == track) {
            let (writer, reader) = stream_ring(RATE);
            let sent = self.parts.handle.set_stream(track, Some(reader));
            self.sent(sent);
            self.feeders.push(Feeder {
                track,
                writer,
                now: None,
                fresh: false,
            });
        }
        let table = ClipTable::new(regions).expect("the regions make a table");
        let sent = self.parts.handle.set_clips(track, Some(table), refeed);
        self.sent(sent);
    }

    /// The PC's input, two channels, fed a block before every block of the output.
    pub fn input(&mut self) {
        let ends = input_ends(2, RATE);
        let feed = InputFeed::new(ends.monitor, ends.meters.clone());
        let sent = self.parts.handle.set_input(Some(feed));
        self.sent(sent);
        self.input = Some((ends.tap, 0));
    }

    /// A key of keyboard `source` (from 1; 0: the PC's), played now: the next block takes it.
    pub fn key(&mut self, source: u8, event: meloet_engine::InstrumentEvent) {
        let t_us = self.now_us();
        self.keys.push(MidiIn {
            event,
            t_us,
            source,
        });
    }

    /// As an export plays (`ExportEngine::play_from`): stops, goes to `tick`, rests there and
    /// plays.
    pub fn export_from(&mut self, tick: u64) {
        self.send(EngineCommand::Stop { t_us: 0 });
        let (silent, key_only) = (self.silent, self.key_only);
        self.send(EngineCommand::SetSilentTracks { tracks: silent });
        self.send(EngineCommand::SetKeyOnlyTracks { tracks: key_only });
        self.send(EngineCommand::Locate { tick });
        self.run(EXPORT_REST_S);
        self.send(EngineCommand::Play { from: tick });
    }

    pub fn stop(&mut self) {
        let t_us = match self.mode {
            Mode::Live => self.now_us(),
            Mode::Export => 0,
        };
        self.send(EngineCommand::Stop { t_us });
    }

    /// Renders `seconds`, in blocks of the plan's sizes in turn.
    pub fn run(&mut self, seconds: f64) {
        let mut left = (seconds * f64::from(RATE)).round() as usize;
        while left > 0 {
            let sizes = self.plan.sizes;
            let frames = sizes[self.block % sizes.len()].min(left);
            left -= frames;
            self.render_block(frames);
        }
    }

    fn feed(&mut self) {
        if let Some(wants) = self.wants.as_mut() {
            while let Ok(want) = wants.pop() {
                let Some(feeder) =
                    (self.feeders.iter_mut()).find(|f| f.track == want.track as usize)
                else {
                    continue;
                };
                take_want(feeder, &want, &self.maps);
            }
        }
        for feeder in &mut self.feeders {
            let Some((generation, layout, next)) = &mut feeder.now else {
                continue;
            };
            // A new generation goes in at once, behind what is left of the old one.
            let fresh = std::mem::take(&mut feeder.fresh);
            while fresh || feeder.writer.waiting_frames() < FEED_FRAMES {
                let (song, run) = layout.at(*next);
                let room = feeder.writer.room_frames() as u64;
                let frames = run.min(1024).min(room) as u32;
                if frames == 0 {
                    break;
                }
                let data: Vec<f32> = (song..song + u64::from(frames))
                    .flat_map(|s| clip_sample(feeder.track, s))
                    .collect();
                let chunk = StreamChunk {
                    generation: *generation,
                    first_frame: *next,
                    frames,
                };
                assert!(feeder.writer.push(chunk, &data), "the ring has room");
                *next += u64::from(frames);
            }
        }
    }

    fn render_block(&mut self, frames: usize) {
        let callback_us = self.now_us();
        let timing = match self.mode {
            Mode::Live => {
                while self.keys.first().is_some_and(|k| k.t_us <= callback_us) {
                    let key = self.keys.remove(0);
                    assert!(self.parts.midi_in.push(key).is_ok(), "the key ring is full");
                }
                self.parts.handle.flush();
                BlockTiming {
                    callback_us,
                    playback_us: callback_us + DAC_US,
                }
            }
            Mode::Export => BlockTiming::default(),
        };
        self.feed();
        if let Some((tap, given)) = self.input.as_mut() {
            let data: Vec<f32> = (*given..*given + frames as u64)
                .flat_map(input_sample)
                .collect();
            tap.block(&data, callback_us, callback_us);
            *given += frames as u64;
        }
        let out = &mut self.out[..2 * frames];
        self.parts.engine.process(out, timing);
        self.sound.extend_from_slice(out);
        self.keep(frames, timing);
        self.block += 1;
        self.frames += frames as u64;
        self.parts.handle.drop_retired();
        while self.parts.handle.pop_latency().is_some() {}
        while self.parts.handle.pop_probe().is_some() {}
    }

    fn keep(&mut self, frames: usize, timing: BlockTiming) {
        let block = self.block;
        self.sizes.push(frames as f32);
        let handle = &mut self.parts.handle;
        let meters = handle.meters().clone();
        for track in (0..self.tracks).chain([handle.audition_track()]) {
            self.meters.extend(meters.take_track_peak(track));
        }
        for bus in 0..RETURNS_KEPT {
            self.meters.extend(meters.take_return_peak(bus));
        }
        for folder in 0..self.folders {
            self.meters.extend(meters.take_folder_peak(folder));
        }
        self.meters.extend(meters.take_master_peak());
        self.master.extend([
            meters.take_master_reduction(),
            f32::from(u8::from(meters.take_clipped())),
            f32::from(u8::from(meters.master_limited())),
            f32::from(u8::from(meters.take_aside())),
            meters.stream_missing() as f32,
        ]);
        if self.mode == Mode::Live {
            let heard = handle.heard_at(timing.playback_us).map_or([-1.0; 7], |h| {
                let state = match h.state {
                    TransportState::Stopped => 0.0,
                    TransportState::CountIn => 1.0,
                    TransportState::Playing => 2.0,
                    TransportState::Recording => 3.0,
                };
                [
                    h.tick,
                    state,
                    f64::from(h.lap),
                    f64::from(h.count_in_beats_left),
                    h.ticks_per_us,
                    f64::from(h.run),
                    f64::from(h.run_lap),
                ]
            });
            self.heard.extend(heard);
        }
        while let Some(recorded) = handle.pop_recorded() {
            self.events.push(format!("{block} {recorded:?}"));
        }
        if let Some(analysis) = self.analysis.as_mut() {
            analysis.read(|f| self.ring.extend(f.iter().flatten()));
            analysis.read_reference(|f| self.reference.extend(f.iter().flatten()));
            let serials = [analysis.compare_serial(), analysis.watch_serial()];
            analysis.read_compare(|f| self.compared.extend(f.iter().flatten()));
            analysis.read_watch(|f| self.watched.extend(f.iter().flatten()));
            let (playing, plays) = analysis.playing();
            self.serials.extend([
                f64::from(serials[0]),
                f64::from(serials[1]),
                f64::from(u8::from(playing)),
                f64::from(plays),
                analysis.dropped() as f64,
            ]);
        }
    }

    pub fn take(self) -> Take {
        let mut labels = Vec::new();
        let mut pair = |name: String| {
            labels.push(format!("{name}.L"));
            labels.push(format!("{name}.R"));
        };
        for track in 0..self.tracks {
            pair(format!("track {track}"));
        }
        pair("audition".to_string());
        for bus in 0..RETURNS_KEPT {
            pair(format!("return {bus}"));
        }
        for folder in 0..self.folders {
            pair(format!("folder {folder}"));
        }
        pair("master".to_string());
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let lane = |name: &str, width, frames, labels, values| Lane {
            name: name.to_string(),
            width,
            frames,
            labels,
            values,
        };
        let mut lanes = vec![
            lane(
                "blocks",
                1,
                false,
                names(&["frames"]),
                Values::F32(self.sizes),
            ),
            lane("out", 2, true, names(&["L", "R"]), Values::F32(self.sound)),
            lane(
                "meters",
                labels.len(),
                false,
                labels,
                Values::F32(self.meters),
            ),
            lane(
                "master",
                5,
                false,
                names(&["reduction", "clipped", "limited", "aside", "missing"]),
                Values::F32(self.master),
            ),
            lane("events", 1, false, Vec::new(), Values::Text(self.events)),
        ];
        if self.mode == Mode::Live {
            let columns = [
                "tick", "state", "lap", "count-in", "ticks/us", "run", "run lap",
            ];
            lanes.push(lane(
                "heard",
                7,
                false,
                names(&columns),
                Values::F64(self.heard),
            ));
        }
        if self.analysis.is_some() {
            let lr = names(&["L", "R"]);
            lanes.extend([
                lane("analysis", 2, true, lr.clone(), Values::F32(self.ring)),
                lane(
                    "reference",
                    2,
                    true,
                    lr.clone(),
                    Values::F32(self.reference),
                ),
                lane(
                    "compare",
                    4,
                    true,
                    names(&["in.L", "in.R", "out.L", "out.R"]),
                    Values::F32(self.compared),
                ),
                lane("watch", 2, true, lr, Values::F32(self.watched)),
                lane(
                    "rings",
                    5,
                    false,
                    names(&[
                        "compare serial",
                        "watch serial",
                        "playing",
                        "plays",
                        "dropped",
                    ]),
                    Values::F64(self.serials),
                ),
            ]);
        }
        Take { lanes }
    }
}

fn take_want(feeder: &mut Feeder, want: &StreamWant, maps: &[(u32, Arc<TempoMap>)]) {
    match &mut feeder.now {
        Some((generation, _, next)) if *generation == want.generation => {
            *next = (*next).max(want.frame);
        }
        _ => {
            let map = (maps.iter().rev())
                .find(|(map_gen, _)| *map_gen == want.map_gen)
                .map(|(_, map)| map.clone())
                .expect("the want's map was sent");
            let layout = StreamLayout::new(want, &map, f64::from(RATE));
            feeder.now = Some((want.generation, layout, want.frame));
            feeder.fresh = true;
        }
    }
}
