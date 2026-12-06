//! The song file: its JSON shape, and how it is written so that a crash at any moment leaves
//! `<name>.meloet` whole, either as it was or as it is now. With it the recovery file
//! ([`recovery`]), which wraps the same shape, and the thread that writes it.
//!
//! The shape lives here and not in `meloet-model`, which stays free of serde and files. Not
//! here: when a song is saved or the recovery file written, and what the start offers (the
//! rules in `meloet-core`), nor anything of the screen.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::effects::{EffectKind, OldParam, ParamShape, ParamSpec};
use meloet_model::mute_sets::MuteSet;
use meloet_model::{
    AudioId, AudioShape, AudioSource, AudioTake, AutoPoint, AutoTarget, BlobFix, BuiltinInstrument,
    Bus, Channel, Clip, ClipGain, ClipId, ClipTake, ClipTakes, ControlPoint, ControlValue, Curve,
    CurveKind, Doc, Gain, Grid, Insert, InsertId, Inserts, InstrumentRef, Kept, Lane, LaneId,
    MAX_TICK, MAX_TRACKS, Marker, MarkerId, Meter, MeterChange, MusicalScale, Note, OriginIndex,
    Pan, PitchMethod, PluginOutputs, PluginRef, QuantizeAlign, QuantizeSettings, Return,
    RollSettings, ScaleMode, Session, Sf2Ref, Song, SourceTempo, Take, TakeId, TakeOrigin, Tempo,
    TempoPoint, TickRange, Timeline, Track, TrackColor, TrackId, TrackKind, VocalInput, mixer,
    mute_sets,
};
use meloet_os::fs::{NewFile, real_path};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

pub(crate) const FORMAT: &str = "meloet-song";
/// The shape this meloet writes. 7 has fields that a meloet of
/// version 6 would drop without a word when it saves; it reads every field of 6 the same way.
pub const VERSION: u32 = 7;
/// The oldest shape this meloet reads. 6: 1920 ticks to a quarter note, and the tempo is
/// quarter notes a minute whatever the meter. The versions before it (480 ticks, the tempo in
/// beats of the meter) do not read.
pub(crate) const OLDEST_VERSION: u32 = 6;
pub const EXTENSION: &str = "meloet";

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    /// Not JSON, not a song, or a song that breaks a rule of the model. The text says why, for
    /// the log: serde's message with the line and column, when the shape is wrong.
    Broken(String),
    /// Written by a newer meloet.
    TooNew {
        version: u32,
    },
    /// Of a version from before [`OLDEST_VERSION`], whose ticks and tempos mean something else.
    TooOld {
        version: u32,
    },
}

// ---- the shape ----

#[derive(Deserialize)]
struct Head {
    format: String,
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SongFile {
    format: String,
    version: u32,
    /// The meloet that wrote it. Only for people.
    #[serde(default)]
    app: String,
    song: DocFile,
    takes: Vec<TakeFile>,
    /// The takes of the vocal clips. They share their ids with `takes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    audio_takes: Vec<AudioTakeFile>,
    session: SessionFile,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocFile {
    name: String,
    /// Hundredths: 9600 is 96.00.
    tempo: u32,
    /// `[num, den]`.
    meter: [u8; 2],
    /// The tempo goes in a straight line from the head to the first tempo point.
    #[serde(default)]
    head_ramp: bool,
    /// In the order of `tick`; each tick 1 or more and only once.
    #[serde(default)]
    tempo_points: Vec<TempoPointFile>,
    /// In the order of `bar`; each bar 1 or more and only once.
    #[serde(default)]
    meter_changes: Vec<MeterChangeFile>,
    #[serde(default)]
    markers: Vec<MarkerFile>,
    /// The mute sets (`MuteSetFile`), left out when there are none: a song with none is
    /// written as before, and a meloet of the same version that does not know the field skips
    /// it. A set that is not understood is skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mute_sets: Vec<serde_json::Value>,
    /// The lyric lines (`lyrics`), left out when the song has no lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lyrics: Vec<serde_json::Value>,
    #[serde(default, rename = "loop")]
    loop_range: Option<SpanFile>,
    next_id: u32,
    tracks: Vec<TrackFile>,
    /// The returns and the master. Missing or not understood: the ones of a new song.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    mixer: Option<MixerFile>,
    /// The audio table: every audio file a take of the song plays.
    #[serde(default)]
    audio: Vec<AudioFile>,
    /// The keyboard knobs (`ties.rs`), left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    knob_ties: Vec<serde_json::Value>,
    /// The folders (`folders`), left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<serde_json::Value>,
    /// The chords (`chords.rs`), left out when the lane is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chords: Option<serde_json::Value>,
    /// The ids of the frozen tracks (`freeze.rs`), left out when there are none.
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    frozen: Vec<u32>,
    /// The mix snapshots (`mix_snapshots.rs`), left out when there are none.
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    mix_snapshots: Vec<serde_json::Value>,
    /// The kept grooves and 「ノリの親」 (`grooves.rs`), left out when there are
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grooves: Option<serde_json::Value>,
    /// Who made what (`made.rs`), left out when all is the person's.
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    made: Vec<serde_json::Value>,
}

/// What `bits` of the audio table can say: the bits of a sample of a file brought in.
pub const AUDIO_BITS: [u8; 5] = [8, 16, 24, 32, 64];

/// `{"id": 31, "uid": "0f…" (32 hex digits), "file": "歌 テイク 1.wav", "frames": 480000,
/// "rate": 48000, "channels": 1, "bits": 24}`, and `"sha256"` (64 hex digits) for a file brought
/// in. `bits` is one of [`AUDIO_BITS`], left out for a file whose kind has none (mp3, ogg).
/// `file` is a name inside the song's audio folder, never a path.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioFile {
    id: u32,
    #[serde(deserialize_with = "hex_text::<_, 16>")]
    uid: String,
    file: String,
    frames: u64,
    rate: u32,
    channels: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bits: Option<u8>,
    #[serde(
        default,
        deserialize_with = "hex_text_or_none::<_, 32>",
        skip_serializing_if = "Option::is_none"
    )]
    sha256: Option<String>,
}

/// Refused here rather than in `to_song`, so that the log tells where.
fn hex_text<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<String, D::Error> {
    checked_hex::<D, N>(String::deserialize(d)?)
}

fn hex_text_or_none<'de, D: Deserializer<'de>, const N: usize>(
    d: D,
) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(checked_hex::<D, N>)
        .transpose()
}

fn checked_hex<'de, D: Deserializer<'de>, const N: usize>(
    text: String,
) -> Result<String, D::Error> {
    match unhex::<N>(&text) {
        Some(_) => Ok(text),
        None => Err(serde::de::Error::custom(format!(
            "{text:?} is not {} hex digits",
            2 * N
        ))),
    }
}

/// `audio`: an id of the audio table. `firstFrame`: the frame of the file at the take's
/// tick 0. `sync`: the tempo the audio was recorded at; left out for audio with no tempo.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioTakeFile {
    id: u32,
    audio: u32,
    first_frame: u64,
    frames: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sync: Option<SyncFile>,
    /// 「音程を直す」: `[from, to, cents, flatten]` for each fixed note, the
    /// frames of the file at its own rate. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fixes: Vec<(u64, u64, i16, u8)>,
    /// Warp: `[src, at]` for each marker, frames of the file at its own
    /// rate. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    warp: Vec<(u64, u64)>,
}

/// As the song's own tempo: hundredths, and the points in ticks from the take's tick 0.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncFile {
    tempo: u32,
    #[serde(default)]
    head_ramp: bool,
    #[serde(default)]
    points: Vec<TempoPointFile>,
}

/// What only a vocal clip has. The fades are ticks; `gainDb` −60..=12.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShapeFile {
    fade_in: u64,
    fade_out: u64,
    gain_db: f64,
    follow: bool,
    semitones: i8,
    cents: i8,
    keep_formant: bool,
    /// See `tune`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    tune: Option<tune::TuneFile>,
    /// 「作り方」 (the owner's decision): `"stretch"`; left out at 「声向き（PSOLA）」, and
    /// read as it when it is not understood.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    pitch_method: Option<PitchMethodFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum PitchMethodFile {
    Psola,
    Stretch,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TempoPointFile {
    tick: u64,
    /// Hundredths, as the head's.
    tempo: u32,
    /// To the next point in a straight line.
    ramp: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MeterChangeFile {
    /// From 0: the bar shown as "9" is 8.
    bar: u32,
    /// `[num, den]`.
    meter: [u8; 2],
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkerFile {
    id: u32,
    tick: u64,
    name: String,
    /// The color of its box in the section lane, 1..=5. Left out with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<u8>,
}

/// `{"name": "爽快セット", "tracks": [1, 2, 5], "muted": [2], "mutedReturns": ["b"],
/// "soloed": [5]}`: track ids. `mutedReturns` and `soloed` are left out when empty.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MuteSetFile {
    name: String,
    tracks: Vec<u32>,
    #[serde(default)]
    muted: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    muted_returns: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    soloed: Vec<u32>,
}

fn mute_set_file(set: &MuteSet) -> serde_json::Value {
    let ids = |ids: &[TrackId]| ids.iter().map(|t| t.0).collect();
    let file = MuteSetFile {
        name: set.name.clone(),
        tracks: ids(&set.tracks),
        muted: ids(&set.muted),
        muted_returns: (mute_sets::SET_RETURNS.into_iter())
            .filter(|b| set.muted_returns[b.index()])
            .map(|b| bus_name(b).to_owned())
            .collect(),
        soloed: ids(&set.soloed),
    };
    serde_json::to_value(file).expect("a mute set always serializes")
}

/// The sets that are understood, each name once, as many as a song holds. An id of a track
/// the song does not have stays when it was given out (`kept`): the set skips it when
/// recalled. One that was not could be given to a new track, and is left out.
fn mute_sets_of(values: Vec<serde_json::Value>, kept: impl Fn(u32) -> bool) -> Vec<MuteSet> {
    let mut sets: Vec<MuteSet> = Vec::new();
    for value in values {
        let Ok(file) = serde_json::from_value::<MuteSetFile>(value) else {
            continue;
        };
        let name = file.name.trim();
        if name.is_empty()
            || sets.iter().any(|s| s.name == name)
            || sets.len() >= mute_sets::MAX_MUTE_SETS
        {
            continue;
        }
        let ids = |ids: Vec<u32>| {
            let set: BTreeSet<TrackId> = ids
                .into_iter()
                .filter(|&id| kept(id))
                .map(TrackId)
                .collect();
            set.into_iter().collect::<Vec<_>>()
        };
        let tracks = ids(file.tracks);
        let of_set = |list: Vec<u32>| {
            let mut list = ids(list);
            list.retain(|id| tracks.binary_search(id).is_ok());
            list
        };
        sets.push(MuteSet {
            name: name.to_owned(),
            muted: of_set(file.muted),
            soloed: of_set(file.soloed),
            muted_returns: mute_sets::SET_RETURNS
                .map(|b| file.muted_returns.iter().any(|n| n == bus_name(b))),
            tracks,
        });
    }
    sets
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackFile {
    id: u32,
    name: String,
    color: u8,
    /// "vocal" for a vocal track; left out for a keys track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    /// The input of a vocal track: "mono1", "mono2" or "stereo12".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    /// Of a vocal track the sine wave, which nothing reads.
    instrument: InstrumentFile,
    /// The fader; `null` is −∞.
    #[serde(deserialize_with = "db")]
    gain_db: Option<f64>,
    /// -100..=100. Missing or not understood: the middle.
    #[serde(default, deserialize_with = "or_default")]
    pan: Option<i64>,
    /// Missing or not understood: nothing is sent.
    #[serde(default, deserialize_with = "or_default")]
    sends: Option<SendsFile>,
    /// The sends taken before the fader, and where the track goes (`routing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sends_pre: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output: Option<serde_json::Value>,
    /// One entry for each insert slot, top first.
    #[serde(default, deserialize_with = "or_default")]
    inserts: Option<Vec<SlotFile>>,
    /// Left out when off: a song with no muted track is written as before, and a meloet of
    /// the same version that does not know the field skips it (an unknown field).
    #[serde(default, skip_serializing_if = "is_false")]
    muted: bool,
    clips: Vec<ClipFile>,
    #[serde(default)]
    plugins: Vec<serde_json::Value>,
    /// The lanes (`LaneFile`), in the order they were added. Read in `lanes_of`
    /// once the inserts have their ids.
    #[serde(default)]
    automation: Vec<serde_json::Value>,
    /// See `arp` and `knobs`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    arp: Option<arp::ArpFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    knobs: Option<knobs::KnobsFile>,
    /// See `voice_preset`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    voice: Option<voice_preset::VoiceFile>,
}

/// `{"target": {"kind": "volume"}, "step": false, "resting": false, "points": [[0, 0.8],
/// [1920, 0.5]]}`. `target` is one of `{"kind": "volume" | "pan" | "mute"}`,
/// `{"kind": "send", "bus": "a" | "b"}`, `{"kind": "instrument", "param": 12}` (the plugin's
/// own number) and `{"kind": "insert", "insert": 7, "param": "threshold" | 12}` (the insert's
/// id; the parameter's name for an effect of meloet, the plugin's own number for a plugin).
/// The points are `[tick, value]`, the value the place of the knob, 0..=1. A lane's id is
/// not written: it is given when the song is read. `curves` (left out when
/// every line is straight) has the lines that are bent, in the order of the points:
/// `{"at": 0, "amount": 0.5}` bends the line that leaves the point 0, `"s": true` makes it
/// an S (docs/architecture.md 27-4).
#[derive(Serialize, Deserialize)]
struct LaneFile {
    target: serde_json::Value,
    #[serde(default)]
    step: bool,
    #[serde(default)]
    resting: bool,
    points: Vec<(u64, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    curves: Vec<CurveFile>,
}

#[derive(Serialize, Deserialize)]
struct CurveFile {
    at: usize,
    amount: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    s: bool,
}

impl LaneFile {
    fn new(target: serde_json::Value, lane: &Lane) -> LaneFile {
        let curved = (lane.points.iter().enumerate()).filter(|(_, p)| !p.curve.is_line());
        LaneFile {
            target,
            step: lane.step,
            resting: lane.resting,
            points: lane.points.iter().map(|p| (p.tick, p.value)).collect(),
            curves: curved
                .map(|(at, p)| CurveFile {
                    at,
                    amount: p.curve.amount(),
                    s: p.curve.kind() == CurveKind::S,
                })
                .collect(),
        }
    }

    /// The points with their curves. `None` for points out of order, on one tick, past the
    /// end of the song or with a value outside 0..=1, and for a curve of a point that is
    /// not there, out of order, with an amount outside −1..=1, or on a lane of steps.
    fn points(&self, step: bool) -> Option<Vec<AutoPoint>> {
        let mut points: Vec<AutoPoint> = (self.points.iter())
            .map(|&(tick, value)| AutoPoint::new(tick, value))
            .collect();
        let ordered = points.windows(2).all(|w| w[0].tick < w[1].tick);
        let inside = (points.iter()).all(|p| p.tick <= MAX_TICK && (0.0..=1.0).contains(&p.value));
        let curves = self.curves.windows(2).all(|w| w[0].at < w[1].at)
            && (self.curves.iter())
                .all(|c| c.at < points.len() && (-1.0..=1.0).contains(&c.amount))
            && !(step && !self.curves.is_empty());
        if !ordered || !inside || !curves {
            return None;
        }
        for c in &self.curves {
            let kind = if c.s { CurveKind::S } else { CurveKind::Bend };
            points[c.at].curve = Curve::new(kind, c.amount);
        }
        Some(points)
    }
}

/// `{"track": 1, "target": {…}}`, the target as in `LaneFile`.
#[derive(Serialize, Deserialize)]
struct LaneRefFile {
    track: u32,
    target: serde_json::Value,
}

/// The fields of an entry that is kept as it was read: the ones this meloet knows are taken
/// out, the others go back into the file untouched.
type Fields = serde_json::Map<String, serde_json::Value>;

/// One of
/// - `{"kind": "builtin", "name": "grandPiano"}`.
/// - `{"kind": "plugin", "key": "vst3:…", "name": "Surge XT", "vendor": "Surge Synth Team",
///   "path": "/usr/lib/vst3/Surge XT.vst3", "state": "<base64>", "outputs": {…}}`. `path`
///   and `state` are left out when empty, `outputs` (`outputs.rs`) at its default.
/// - `{"kind": "sf2", "file": "FluidR3_GM.sf2", "sha256": "<hex>", "bank": 0, "program": 27,
///   "name": "Clean Guitar"}`.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct InstrumentFile(Fields);

/// `null` is −∞.
#[derive(Serialize, Deserialize)]
struct SendsFile {
    #[serde(default)]
    a: Option<f64>,
    #[serde(default)]
    b: Option<f64>,
    // The returns after B, left out at −∞.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    d: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    e: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    f: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    g: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    h: Option<f64>,
}

impl SendsFile {
    fn of(sends: &meloet_model::Sends) -> SendsFile {
        let db = |bus: Bus| sends[bus.index()].db();
        SendsFile {
            a: db(Bus::A),
            b: db(Bus::B),
            c: db(Bus::C),
            d: db(Bus::D),
            e: db(Bus::E),
            f: db(Bus::F),
            g: db(Bus::G),
            h: db(Bus::H),
        }
    }

    fn sends(&self) -> meloet_model::Sends {
        [
            self.a, self.b, self.c, self.d, self.e, self.f, self.g, self.h,
        ]
        .map(gain_of)
    }
}

/// An insert slot: `null` when empty. An entry that is neither an effect nor a plugin is read
/// as empty.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum SlotFile {
    Insert(InsertFile),
    Plugin(PluginSlotFile),
    Other(serde_json::Value),
}

/// `{"effect": "reverb", "params": {"decay": 2.4, …}}`. The parameters go by the names of
/// their tables (`meloet_model::effects`), so that a table can grow or change its order.
#[derive(Serialize, Deserialize)]
struct InsertFile {
    /// `Insert::id`. Missing: given when read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    effect: String,
    #[serde(default)]
    params: BTreeMap<String, ParamFile>,
    /// 「とばす」. Left out when off; not a switch, or missing: off.
    #[serde(
        default,
        deserialize_with = "bool_or_false",
        skip_serializing_if = "is_false"
    )]
    bypassed: bool,
    /// 「何の音で下げるか」: the id of the track the compressor or the gate hears.
    /// Left out for 「このトラック」; one that cannot be is dropped when read
    /// (`mixer::drop_bad_keys`).
    #[serde(
        default,
        deserialize_with = "id_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    key: Option<u32>,
    /// A voice preset put it there (`voice_preset`). As `bypassed`.
    #[serde(
        default,
        deserialize_with = "bool_or_false",
        skip_serializing_if = "is_false"
    )]
    voice: bool,
}

fn id_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_u64()
        .and_then(|id| u32::try_from(id).ok()))
}

/// `{"plugin": {"key": "lv2:…", "name": "MVerb", "vendor": "DISTRHO", "state": "<base64>"}}`,
/// with the fields of a plugin instrument.
#[derive(Serialize, Deserialize)]
struct PluginSlotFile {
    /// As `InsertFile::id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    plugin: Fields,
    #[serde(
        default,
        deserialize_with = "bool_or_false",
        skip_serializing_if = "is_false"
    )]
    bypassed: bool,
}

fn bool_or_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_bool()
        .unwrap_or(false))
}

/// A number in the parameter's unit, the name of a step, or a switch.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamFile {
    Switch(bool),
    Number(f32),
    Step(String),
    Other(serde_json::Value),
}

/// A value of the parameter as the file writes it.
pub fn param_file(spec: &ParamSpec, v: f32) -> ParamFile {
    match spec.shape {
        ParamShape::Continuous => ParamFile::Number(v),
        ParamShape::Steps(names) => ParamFile::Step(names[v as usize].into()),
        ParamShape::Switch => ParamFile::Switch(v >= 0.5),
    }
}

/// The value the file gives the parameter; `None` for one of another shape. Not brought into
/// range.
pub fn param_value(spec: &ParamSpec, file: ParamFile) -> Option<f32> {
    match (spec.shape, file) {
        (ParamShape::Continuous, ParamFile::Number(v)) => Some(v),
        (ParamShape::Steps(names), ParamFile::Step(step)) => {
            names.iter().position(|n| *n == step).map(|i| i as f32)
        }
        (ParamShape::Switch, ParamFile::Switch(on)) => Some(f32::from(u8::from(on))),
        _ => None,
    }
}

#[derive(Serialize, Deserialize)]
struct MixerFile {
    returns: ReturnsFile,
    master: MasterFile,
}

#[derive(Serialize, Deserialize)]
struct ReturnsFile {
    a: ReturnFile,
    b: ReturnFile,
    // The returns that were added. One that is not understood is not there.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    c: Option<ReturnFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    d: Option<ReturnFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    e: Option<ReturnFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    f: Option<ReturnFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    g: Option<ReturnFile>,
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    h: Option<ReturnFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReturnFile {
    #[serde(default = "unity")]
    gain_db: Option<f64>,
    /// Missing, or not a whole number: the middle.
    #[serde(default, deserialize_with = "pan_or_middle")]
    pan: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    muted: bool,
    #[serde(default)]
    inserts: Vec<SlotFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MasterFile {
    #[serde(default = "unity")]
    gain_db: Option<f64>,
    /// Missing, or not a whole number: the middle.
    #[serde(default, deserialize_with = "pan_or_middle")]
    pan: i64,
    #[serde(default)]
    inserts: Vec<SlotFile>,
    /// The lanes of the master's volume (`master_lanes`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    automation: Vec<serde_json::Value>,
}

fn unity() -> Option<f64> {
    Some(0.0)
}

fn pan_or_middle<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_i64().unwrap_or(0))
}

/// A number or `null`. A field read with this must be there.
fn db<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Option::<f64>::deserialize(d)
}

fn gain_of(db: Option<f64>) -> Gain {
    db.map_or(Gain::SILENT, Gain::from_db)
}

fn pan_of(pan: i64) -> Pan {
    Pan::new(pan.clamp(-100, 100) as i32)
}

fn slots_file(inserts: &Inserts) -> Vec<SlotFile> {
    inserts
        .iter()
        .map(|slot| match (slot, slot.as_ref().and_then(Insert::kind)) {
            (None, _) => SlotFile::Other(serde_json::Value::Null),
            (Some(insert), None) => match insert.plugin_ref() {
                Some(plugin) => SlotFile::Plugin(PluginSlotFile {
                    id: Some(insert.id.0),
                    plugin: plugin_fields(plugin),
                    bypassed: insert.bypassed,
                }),
                None => SlotFile::Other(serde_json::Value::Null),
            },
            (Some(insert), Some(kind)) => {
                // The EQ's later rows only when they are not at their defaults.
                let params = (kind.params().iter().zip(insert.values()).enumerate())
                    .filter(|&(i, (spec, &v))| {
                        !(kind.left_out_at_default(i as u32) && v == spec.default)
                    })
                    .map(|(_, param)| param);
                SlotFile::Insert(InsertFile {
                    id: Some(insert.id.0),
                    effect: kind.name().into(),
                    bypassed: insert.bypassed,
                    key: insert.key.map(|k| k.0),
                    voice: insert.voice,
                    params: params
                        .map(|(spec, &v)| (spec.name.to_owned(), param_file(spec, v)))
                        .collect(),
                })
            }
        })
        .collect()
}

/// An effect this meloet does not know leaves its slot empty; a parameter it does not know
/// is skipped, one that is missing or of another shape has its default, and a value out of
/// range is brought into range. A plugin stays in its slot whether or not this PC has it.
/// Slots past the last one are dropped. An insert the file gives no id has `NO_INSERT_ID`
/// until `give_insert_ids`.
fn inserts_of(slots: Vec<SlotFile>) -> Inserts {
    let id = |id: Option<u32>| InsertId(id.unwrap_or(NO_INSERT_ID.0));
    let mut inserts = Inserts::default();
    for (place, slot) in inserts.iter_mut().zip(slots) {
        let file = match slot {
            SlotFile::Insert(file) => file,
            SlotFile::Plugin(file) => {
                *place = plugin_of(file.plugin).map(|plugin| {
                    let mut insert = Insert::plugin(id(file.id), Arc::new(plugin));
                    insert.bypassed = file.bypassed;
                    insert
                });
                continue;
            }
            SlotFile::Other(_) => continue,
        };
        let Some(kind) = EffectKind::from_name(&file.effect) else {
            continue;
        };
        let mut insert = Insert::new(id(file.id), kind);
        insert.bypassed = file.bypassed;
        insert.key = file.key.map(TrackId);
        insert.voice = file.voice;
        for (name, value) in file.params {
            if let Some(old) = kind.old_param(&name) {
                if let Some(v) = param_value(old.was, value) {
                    insert.set(old.index, old.value(v));
                }
                continue;
            }
            let Some(index) = kind.param_index(&name) else {
                continue;
            };
            if let Some(v) = param_value(&kind.params()[index as usize], value) {
                insert.set(index, v);
            }
        }
        *place = Some(insert);
    }
    inserts
}

/// Stands for "the file gives no id" while a song is read. Ids start at 1.
const NO_INSERT_ID: InsertId = InsertId(0);

fn inserts_mut(doc: &mut Doc) -> impl Iterator<Item = &mut Insert> {
    let tracks = (doc.tracks.iter_mut()).map(|t| &mut Arc::make_mut(t).channel);
    let returns = (doc.returns.iter_mut()).map(|r| &mut Arc::make_mut(r).channel);
    let folders = (doc.folders.iter_mut()).map(|f| &mut Arc::make_mut(f).channel);
    tracks
        .chain(returns)
        .chain(std::iter::once(Arc::make_mut(&mut doc.master)))
        .chain(folders)
        .flat_map(|c| c.inserts.iter_mut().flatten())
}

/// Checks the ids the file gave its inserts (below `next_id`, each once, none `taken` by a
/// clip, a take or a marker), and gives the inserts without one theirs from `next_id`.
fn give_insert_ids(doc: &mut Doc, taken: impl Fn(u32) -> bool) -> Option<()> {
    let mut next_id = doc.next_id;
    let mut seen = HashSet::new();
    for insert in inserts_mut(doc) {
        if insert.id == NO_INSERT_ID {
            insert.id = InsertId(next_id);
            next_id = next_id.checked_add(1)?;
        } else if insert.id.0 >= next_id || taken(insert.id.0) || !seen.insert(insert.id) {
            return None;
        }
    }
    doc.next_id = next_id;
    Some(())
}

#[cfg(test)]
use test_help::renumber_inserts;

fn target_json(track: &Track, target: AutoTarget) -> serde_json::Value {
    use serde_json::json;
    match target {
        AutoTarget::Volume => json!({"kind": "volume"}),
        AutoTarget::Pan => json!({"kind": "pan"}),
        AutoTarget::Mute => json!({"kind": "mute"}),
        AutoTarget::Send(bus) => json!({"kind": "send", "bus": bus_name(bus)}),
        AutoTarget::Instrument { param } => json!({"kind": "instrument", "param": param}),
        AutoTarget::Insert { insert, param } => {
            let kind = (track.channel.inserts.iter().flatten())
                .find(|i| i.id == insert)
                .and_then(Insert::kind);
            match kind.and_then(|k| k.param(param)) {
                Some(spec) => json!({"kind": "insert", "insert": insert.0, "param": spec.name}),
                None => json!({"kind": "insert", "insert": insert.0, "param": param}),
            }
        }
    }
}

fn bus_name(bus: Bus) -> &'static str {
    ["a", "b", "c", "d", "e", "f", "g", "h"][bus.index()]
}

/// What a target of the file names on `track`; `None` when it is not understood or the track
/// does not have it (an effect this meloet does not know left its slot empty).
fn target_of(track: &Track, value: &serde_json::Value) -> Option<AutoTarget> {
    let number = |name: &str| u32::try_from(value.get(name)?.as_u64()?).ok();
    let target = match value.get("kind")?.as_str()? {
        "volume" => AutoTarget::Volume,
        "pan" => AutoTarget::Pan,
        "mute" => AutoTarget::Mute,
        "send" => AutoTarget::Send(routing::bus_named(value.get("bus")?.as_str()?)?),
        "instrument" => AutoTarget::Instrument {
            param: number("param")?,
        },
        "insert" => {
            let insert = InsertId(number("insert")?);
            let held = (track.channel.inserts.iter().flatten()).find(|i| i.id == insert)?;
            let param = match (held.kind(), value.get("param")?) {
                (Some(kind), serde_json::Value::String(name)) => (kind.param_index(name))
                    .or_else(|| kind.old_param(name).map(|old| old.index))?,
                (None, _) => number("param")?,
                (Some(_), _) => return None,
            };
            AutoTarget::Insert { insert, param }
        }
        _ => return None,
    };
    track.has_target(target).then_some(target)
}

/// The parameter of an effect of meloet that a lane of the file names by an older name
/// (`EffectKind::old_param`).
fn old_param_of(track: &Track, target: AutoTarget, file: &serde_json::Value) -> Option<OldParam> {
    let AutoTarget::Insert { insert, .. } = target else {
        return None;
    };
    let held = (track.channel.inserts.iter().flatten()).find(|i| i.id == insert)?;
    held.kind()?.old_param(file.get("param")?.as_str()?)
}

/// Whether a lane of `target` holds steps: what the target itself says, and for a plugin's
/// parameter what the file says.
fn steps_of(track: &Track, target: AutoTarget, file: bool) -> bool {
    match target {
        AutoTarget::Volume | AutoTarget::Pan | AutoTarget::Send(_) => false,
        AutoTarget::Mute => true,
        AutoTarget::Instrument { .. } => file,
        AutoTarget::Insert { insert, param } => {
            let held = track
                .channel
                .inserts
                .iter()
                .flatten()
                .find(|i| i.id == insert);
            match held.and_then(Insert::kind).and_then(|k| k.param(param)) {
                Some(spec) => !matches!(spec.shape, ParamShape::Continuous),
                None => file,
            }
        }
    }
}

/// The lanes of a track, each with an id from `next_id`. A lane whose target is not
/// understood, or that the track does not have, is skipped. `None` for two lanes of one
/// target, and for points out of order, on one tick, past the end of the song, or with a
/// value outside 0..=1.
fn lanes_of(
    track: &Track,
    files: Vec<serde_json::Value>,
    next_id: &mut u32,
) -> Option<Vec<Arc<Lane>>> {
    let mut lanes: Vec<Arc<Lane>> = Vec::with_capacity(files.len());
    for value in files {
        let Ok(file) = serde_json::from_value::<LaneFile>(value) else {
            continue;
        };
        let Some(target) = target_of(track, &file.target) else {
            continue;
        };
        if lanes.iter().any(|l| l.target == target) {
            return None;
        }
        let step = steps_of(track, target, file.step);
        let mut points = file.points(step)?;
        if let Some(old) = old_param_of(track, target, &file.target) {
            for p in &mut points {
                p.value = old.position(p.value);
            }
        }
        let id = LaneId(*next_id);
        *next_id = next_id.checked_add(1)?;
        lanes.push(Arc::new(Lane {
            id,
            target,
            step,
            points: points.into(),
            resting: file.resting,
        }));
    }
    Some(lanes)
}

fn mixer_file(doc: &Doc) -> MixerFile {
    let file = |r: &Arc<Return>| ReturnFile {
        gain_db: r.channel.gain.db(),
        pan: i64::from(r.channel.pan.get()),
        muted: r.muted,
        inserts: slots_file(&r.channel.inserts),
    };
    let more = |bus: Bus| doc.returns.get(bus).map(file);
    MixerFile {
        returns: ReturnsFile {
            a: file(&doc.returns[Bus::A.index()]),
            b: file(&doc.returns[Bus::B.index()]),
            c: more(Bus::C),
            d: more(Bus::D),
            e: more(Bus::E),
            f: more(Bus::F),
            g: more(Bus::G),
            h: more(Bus::H),
        },
        master: MasterFile {
            gain_db: doc.master.gain.db(),
            pan: i64::from(doc.master.pan.get()),
            inserts: slots_file(&doc.master.inserts),
            automation: master_lanes::master_lanes_file(&doc.master_lanes),
        },
    }
}

fn return_of(file: ReturnFile) -> Arc<Return> {
    Arc::new(Return {
        channel: Channel {
            gain: gain_of(file.gain_db),
            pan: pan_of(file.pan),
            inserts: inserts_of(file.inserts),
        },
        muted: file.muted,
    })
}

const KIND_BUILTIN: &str = "builtin";
const KIND_PLUGIN: &str = "plugin";
const KIND_SF2: &str = "sf2";

fn text(text: &str) -> serde_json::Value {
    serde_json::Value::String(text.to_owned())
}

/// The field `name` when it is text. It is taken out either way.
fn take_text(fields: &mut Fields, name: &str) -> Option<String> {
    match fields.remove(name)? {
        serde_json::Value::String(text) => Some(text),
        _ => None,
    }
}

fn take_number<T: TryFrom<u64>>(fields: &mut Fields, name: &str) -> Option<T> {
    T::try_from(fields.remove(name)?.as_u64()?).ok()
}

/// What is left of an entry after the known fields were taken out.
fn kept_of(fields: Fields) -> Kept {
    if fields.is_empty() {
        return Kept::NONE;
    }
    Kept::new(&serde_json::to_string(&fields).expect("a map of JSON values serializes"))
}

fn kept_fields(kept: &Kept) -> Fields {
    (kept.text())
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

/// The fields of a plugin: the ones it was read with that this meloet does not know, and
/// over them the ones it knows.
fn plugin_fields(plugin: &PluginRef) -> Fields {
    let mut fields = kept_fields(&plugin.kept);
    fields.insert("key".into(), text(&plugin.key));
    fields.insert("name".into(), text(&plugin.name));
    fields.insert("vendor".into(), text(&plugin.vendor));
    if !plugin.path.is_empty() {
        fields.insert("path".into(), text(&plugin.path));
    }
    if !plugin.state.is_empty() {
        fields.insert("state".into(), text(&base64::encode(&plugin.state)));
    }
    fields
}

/// `None` without a key. Whether this PC has the plugin, or reads its format, is not asked
/// here: the song keeps it either way. A state that is not base64 is read as no state.
fn plugin_of(mut fields: Fields) -> Option<PluginRef> {
    let key = take_text(&mut fields, "key").filter(|key| !key.is_empty())?;
    let mut word = |name| take_text(&mut fields, name).unwrap_or_default();
    let (name, vendor, path) = (word("name"), word("vendor"), word("path"));
    let state = take_text(&mut fields, "state")
        .and_then(|state| base64::decode(&state))
        .unwrap_or_default();
    Some(PluginRef {
        key: key.into(),
        name: name.into(),
        vendor: vendor.into(),
        path: path.into(),
        state: state.into(),
        outputs: PluginOutputs::default(),
        kept: kept_of(fields),
    })
}

fn sf2_fields(sf2: &Sf2Ref) -> Fields {
    let mut fields = kept_fields(&sf2.kept);
    fields.insert("file".into(), text(&sf2.file));
    fields.insert("sha256".into(), text(&sf2.sha256));
    fields.insert("bank".into(), sf2.bank.into());
    fields.insert("program".into(), sf2.program.into());
    fields.insert("name".into(), text(&sf2.name));
    fields
}

/// `None` without the name of the file, a bank and a program from 0 to 127.
fn sf2_of(mut fields: Fields) -> Option<Sf2Ref> {
    let file = take_text(&mut fields, "file").filter(|file| !file.is_empty())?;
    let bank = take_number::<u16>(&mut fields, "bank")?;
    let program = take_number::<u8>(&mut fields, "program").filter(|p| *p <= 127)?;
    let mut word = |name| take_text(&mut fields, name).unwrap_or_default();
    let (sha256, name) = (word("sha256"), word("name"));
    Some(Sf2Ref {
        file: file.into(),
        sha256: sha256.into(),
        bank,
        program,
        name: name.into(),
        kept: kept_of(fields),
    })
}

fn instrument_file(instrument: &InstrumentRef) -> InstrumentFile {
    let (kind, mut fields) = match instrument {
        InstrumentRef::Builtin(b) => {
            let mut fields = Fields::new();
            fields.insert("name".into(), text(b.name()));
            (KIND_BUILTIN, fields)
        }
        InstrumentRef::Plugin(plugin) => {
            let mut fields = plugin_fields(plugin);
            if let Some(outputs) = outputs::outputs_file(&plugin.outputs) {
                fields.insert(outputs::FIELD.into(), outputs);
            }
            (KIND_PLUGIN, fields)
        }
        InstrumentRef::Sf2(sf2) => (KIND_SF2, sf2_fields(sf2)),
        InstrumentRef::Sampler(s) => (sampler::KIND_SAMPLER, sampler::sampler_fields(s)),
        InstrumentRef::Sfz(s) => (sfz::KIND_SFZ, sfz::sfz_fields(s)),
        InstrumentRef::Outside(o) => (outside::KIND_OUTSIDE, outside::outside_fields(o)),
    };
    fields.insert("kind".into(), text(kind));
    InstrumentFile(fields)
}

/// An instrument this meloet does not know (a sound of a later meloet, a name spelled by
/// hand, a kind it has no word for) becomes the sine: the notes of a song are worth more than
/// the name of a sound, so the song is not refused for it. A plugin or an SF2 preset is not
/// such a one: it is kept as it was read, whether or not this PC has it.
fn instrument_of(file: InstrumentFile, audio: &HashMap<u32, Arc<AudioSource>>) -> InstrumentRef {
    let mut fields = file.0;
    let known = match take_text(&mut fields, "kind").as_deref() {
        Some(KIND_BUILTIN) => take_text(&mut fields, "name")
            .and_then(|name| BuiltinInstrument::from_name(&name))
            .map(InstrumentRef::Builtin),
        Some(KIND_PLUGIN) => {
            let outputs = outputs::outputs_of(fields.remove(outputs::FIELD));
            plugin_of(fields).map(|p| InstrumentRef::Plugin(Arc::new(PluginRef { outputs, ..p })))
        }
        Some(KIND_SF2) => sf2_of(fields).map(|s| InstrumentRef::Sf2(Arc::new(s))),
        Some(sampler::KIND_SAMPLER) => {
            sampler::sampler_of(fields, audio).map(|s| InstrumentRef::Sampler(Arc::new(s)))
        }
        Some(sfz::KIND_SFZ) => sfz::sfz_of(fields).map(|s| InstrumentRef::Sfz(Arc::new(s))),
        Some(outside::KIND_OUTSIDE) => {
            outside::outside_of(fields).map(|o| InstrumentRef::Outside(Arc::new(o)))
        }
        _ => None,
    };
    known.unwrap_or(InstrumentRef::SINE)
}

mod keys_in;
mod monitor;
mod outside;
mod sampler;
mod sfz;

/// Base64 with the usual alphabet and padding: how a plugin's state sits in the JSON. The one
/// place that names the `base64` crate.
pub mod base64 {
    use base64::Engine as _;
    use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};

    /// Like `STANDARD`, but the bits after the last byte need not be zero.
    const LOOSE: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
    );

    pub fn encode(bytes: &[u8]) -> String {
        STANDARD.encode(bytes)
    }

    /// `None` for text that `encode` does not write.
    pub fn decode(text: &str) -> Option<Vec<u8>> {
        STANDARD.decode(text).ok()
    }

    /// For text written by others (plugin states from AI apps): spaces and line breaks are
    /// passed over, and the bits after the last byte need not be zero.
    pub fn decode_loose(text: &str) -> Option<Vec<u8>> {
        let text: Vec<u8> = (text.bytes())
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        LOOSE.decode(text).ok()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipFile {
    id: u32,
    name: String,
    start: u64,
    end: u64,
    /// Index into `takes` of the take shown and played.
    active: usize,
    takes: Vec<ClipTakeFile>,
    /// On a vocal clip, whose takes are then ids of `audioTakes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shape: Option<ShapeFile>,
    /// See `comp`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    comp: Option<Vec<(u64, usize)>>,
    /// See `level`.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    level: Option<Vec<(u64, i32)>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipTakeFile {
    take: u32,
    /// Below 0 when the head of the take is trimmed off.
    offset: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TakeFile {
    id: u32,
    length: u64,
    notes: Vec<NoteFile>,
    /// In tick order, both kinds in one list so that the order at the same tick stays.
    #[serde(default)]
    controls: Vec<ControlFile>,
    /// A quantized take: the recorded take it was made from, and how it was quantized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<OriginFile>,
    /// The notes that are not the person's alone (`made.rs`).
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    made: Vec<serde_json::Value>,
}

/// `[start, length, key, velocity]`, and the index of the note in the origin take when it came
/// from there.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum NoteFile {
    Plain(u64, u64, u8, u8),
    From(u64, u64, u8, u8, u32),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OriginFile {
    take: u32,
    division: u16,
    triplet: bool,
    /// Percent.
    strength: u8,
    /// Percent.
    swing: u8,
    align: AlignFile,
    /// Left out for the grid (`grooves.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    groove: Option<serde_json::Value>,
    /// The quantize kept the habit. Left out when it did not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    habit: bool,
}

/// `[tick, number, value]` for a CC, `[tick, "bend", value]` for the pitch bend.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ControlFile {
    Cc(u64, u8, u8),
    Bend(u64, BendTag, i16),
}

#[derive(Serialize, Deserialize)]
enum BendTag {
    #[serde(rename = "bend")]
    Bend,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionFile {
    /// `null` in a song with no tracks.
    #[serde(default)]
    play_target: Option<u32>,
    loop_on: bool,
    /// The piano roll's settings. Missing or not understood: the default.
    #[serde(default, deserialize_with = "or_default")]
    grid: Option<GridFile>,
    #[serde(default, deserialize_with = "or_default")]
    scale: Option<ScaleFile>,
    #[serde(default, deserialize_with = "or_default")]
    quantize: Option<QuantizeFile>,
    /// The folded lanes: `{"track", "target"}`, and `{"master": true, "target"}` for the
    /// master's. One that is not understood, or names no lane, is skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folded_lanes: Vec<serde_json::Value>,
    /// 「パンチ」. Left out while off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    punch_on: bool,
    /// 「録音の範囲」, in ticks. Left out when there is none; one that is not
    /// understood is none.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    punch: Option<SpanFile>,
    /// See `monitor.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    monitor_effects: Vec<serde_json::Value>,
    /// See `keys_in.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys_from: Vec<serde_json::Value>,
    /// 「参考曲」: the whole path of its file on the PC. Left out without one; one that is not
    /// a whole path, or not text, is skipped.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Option::is_none"
    )]
    reference: Option<String>,
    /// The ids of the folders folded (`folders`).
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    folded_folders: Vec<u32>,
    /// The baked sounds of the frozen tracks (`freeze.rs`).
    #[serde(
        default,
        deserialize_with = "or_empty",
        skip_serializing_if = "Vec::is_empty"
    )]
    baked: Vec<serde_json::Value>,
}

/// A list that is not understood is empty.
fn or_empty<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(or_default(d)?.unwrap_or_default())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GridFile {
    /// Steps to a whole note; 0 is one bar.
    division: u16,
    triplet: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScaleFile {
    /// 0..=11 is C..B.
    root: u8,
    mode: ScaleModeFile,
    lock: bool,
    /// Missing (version 6): on.
    #[serde(default = "yes")]
    highlight: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ScaleModeFile {
    Major,
    Minor,
    HarmonicMinor,
    MelodicMinor,
    MajorPentatonic,
    MinorPentatonic,
    Blues,
    Dorian,
    Mixolydian,
}

fn yes() -> bool {
    true
}

fn scale_mode_file(mode: ScaleMode) -> ScaleModeFile {
    match mode {
        ScaleMode::Major => ScaleModeFile::Major,
        ScaleMode::Minor => ScaleModeFile::Minor,
        ScaleMode::HarmonicMinor => ScaleModeFile::HarmonicMinor,
        ScaleMode::MelodicMinor => ScaleModeFile::MelodicMinor,
        ScaleMode::MajorPentatonic => ScaleModeFile::MajorPentatonic,
        ScaleMode::MinorPentatonic => ScaleModeFile::MinorPentatonic,
        ScaleMode::Blues => ScaleModeFile::Blues,
        ScaleMode::Dorian => ScaleModeFile::Dorian,
        ScaleMode::Mixolydian => ScaleModeFile::Mixolydian,
    }
}

fn scale_mode_of(mode: &ScaleModeFile) -> ScaleMode {
    match mode {
        ScaleModeFile::Major => ScaleMode::Major,
        ScaleModeFile::Minor => ScaleMode::Minor,
        ScaleModeFile::HarmonicMinor => ScaleMode::HarmonicMinor,
        ScaleModeFile::MelodicMinor => ScaleMode::MelodicMinor,
        ScaleModeFile::MajorPentatonic => ScaleMode::MajorPentatonic,
        ScaleModeFile::MinorPentatonic => ScaleMode::MinorPentatonic,
        ScaleModeFile::Blues => ScaleMode::Blues,
        ScaleModeFile::Dorian => ScaleMode::Dorian,
        ScaleModeFile::Mixolydian => ScaleMode::Mixolydian,
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuantizeFile {
    division: u16,
    triplet: bool,
    /// Percent.
    strength: u8,
    /// Percent.
    swing: u8,
    align: AlignFile,
    /// 「型」 (`grooves.rs`), left out for the grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    groove: Option<serde_json::Value>,
    /// 「クセを残す」, left out when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    habit: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum AlignFile {
    Start,
    StartAndEnd,
}

fn is_false(b: &bool) -> bool {
    !b
}

/// A value of a shape this meloet does not know is read as `None`, not as a broken song.
fn or_default<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Serialize, Deserialize)]
struct SpanFile {
    start: u64,
    end: u64,
}

// ---- song ↔ bytes ----

pub fn encode(song: &Song) -> Vec<u8> {
    let doc = &song.doc;
    let mut takes: Vec<TakeFile> = Vec::new();
    let mut audio_takes: Vec<AudioTakeFile> = Vec::new();
    let mut seen = HashSet::new();
    let tracks = doc
        .tracks
        .iter()
        .map(|t| TrackFile {
            id: t.id.0,
            name: t.name.clone(),
            color: t.color.get(),
            kind: t.kind.is_vocal().then(|| KIND_VOCAL.to_owned()),
            input: t.kind.input().map(|i| input_name(i).to_owned()),
            instrument: instrument_file(&t.instrument),
            gain_db: t.channel.gain.db(),
            pan: Some(i64::from(t.channel.pan.get())),
            sends: Some(SendsFile::of(&t.sends)),
            sends_pre: routing::sends_pre_file(&t.sends_pre),
            output: routing::output_file(t.output),
            inserts: Some(slots_file(&t.channel.inserts)),
            muted: t.muted,
            clips: t
                .clips
                .iter()
                .map(|c| ClipFile {
                    id: c.id.0,
                    name: c.name.clone(),
                    start: c.start,
                    end: c.end,
                    active: c.active,
                    takes: match &c.takes {
                        ClipTakes::Keys(keys) => keys
                            .iter()
                            .map(|ct| {
                                if let Some(o) = &ct.take.origin
                                    && seen.insert(o.take.id)
                                {
                                    takes.push(take_file(&o.take));
                                }
                                if seen.insert(ct.take.id) {
                                    takes.push(take_file(&ct.take));
                                }
                                ClipTakeFile {
                                    take: ct.take.id.0,
                                    offset: ct.offset,
                                }
                            })
                            .collect(),
                        ClipTakes::Vocal { takes: vocal, .. } => vocal
                            .iter()
                            .map(|ct| {
                                if seen.insert(ct.take.id) {
                                    audio_takes.push(audio_take_file(&ct.take));
                                }
                                ClipTakeFile {
                                    take: ct.take.id.0,
                                    offset: ct.offset,
                                }
                            })
                            .collect(),
                    },
                    shape: c.takes.shape().map(|s| ShapeFile {
                        fade_in: s.fade_in,
                        fade_out: s.fade_out,
                        gain_db: s.gain.db(),
                        follow: s.follow,
                        semitones: s.semitones,
                        cents: s.cents,
                        keep_formant: s.keep_formant,
                        tune: tune::tune_file(s.tune),
                        pitch_method: match s.method {
                            PitchMethod::Psola => None,
                            PitchMethod::Stretch => Some(PitchMethodFile::Stretch),
                        },
                    }),
                    comp: Some(comp::comp_file(c)).filter(|p| !p.is_empty()),
                    level: level::level_file(c),
                })
                .collect(),
            plugins: Vec::new(),
            automation: (t.automation.iter())
                .map(|l| {
                    let file = LaneFile::new(target_json(t, l.target), l);
                    serde_json::to_value(file).expect("a lane always serializes")
                })
                .collect(),
            arp: arp::arp_file(&t.arp),
            knobs: knobs::knobs_file(&t.knobs),
            voice: voice_preset::voice_file(t.voice),
        })
        .collect();
    let s = &song.session;
    let timeline = &doc.timeline;
    let file = SongFile {
        format: FORMAT.into(),
        version: VERSION,
        app: concat!("meloet ", env!("CARGO_PKG_VERSION")).into(),
        song: DocFile {
            name: doc.name.clone(),
            tempo: timeline.tempo.centi(),
            meter: [timeline.meter.num(), timeline.meter.den()],
            head_ramp: timeline.head_ramp,
            tempo_points: (timeline.tempo_points.iter())
                .map(|p| TempoPointFile {
                    tick: p.tick,
                    tempo: p.tempo.centi(),
                    ramp: p.ramp,
                })
                .collect(),
            meter_changes: (timeline.meter_changes.iter())
                .map(|c| MeterChangeFile {
                    bar: c.bar,
                    meter: [c.meter.num(), c.meter.den()],
                })
                .collect(),
            markers: (doc.markers.iter())
                .map(|m| MarkerFile {
                    id: m.id.0,
                    tick: m.tick,
                    name: m.name.clone(),
                    color: m.color.map(TrackColor::get),
                })
                .collect(),
            mute_sets: doc.mute_sets.iter().map(mute_set_file).collect(),
            lyrics: lyrics::lyrics_file(doc),
            loop_range: doc.loop_range.map(|r| SpanFile {
                start: r.start(),
                end: r.end(),
            }),
            next_id: doc.next_id,
            tracks,
            mixer: Some(mixer_file(doc)),
            audio: (used_audio(doc).iter())
                .map(|a| AudioFile {
                    id: a.id.0,
                    uid: hex(&a.uid),
                    file: a.file.clone(),
                    frames: a.frames,
                    rate: a.sample_rate,
                    channels: a.channels,
                    bits: a.bits,
                    sha256: a.sha256.as_ref().map(|h| hex(h)),
                })
                .collect(),
            knob_ties: ties::ties_file(doc),
            folders: folders::folders_file(doc),
            chords: chords::chords_file(doc),
            frozen: freeze::frozen_file(doc),
            mix_snapshots: mix_snapshots::snapshots_file(doc),
            grooves: grooves::grooves_file(doc),
            made: made::made_file(doc),
        },
        takes,
        audio_takes,
        session: SessionFile {
            play_target: s.play_target.map(|t| t.0),
            loop_on: s.loop_on,
            punch_on: s.punch_on && s.punch_range.is_some(),
            punch: s.punch_range.map(|r| SpanFile {
                start: r.start(),
                end: r.end(),
            }),
            grid: Some(grid_file(s.roll.grid)),
            scale: Some(ScaleFile {
                root: s.roll.scale.root(),
                mode: scale_mode_file(s.roll.scale.mode),
                lock: s.roll.scale.lock,
                highlight: s.roll.scale.highlight,
            }),
            quantize: Some({
                let q = s.roll.quantize;
                QuantizeFile {
                    division: q.grid.division(),
                    triplet: q.grid.triplet,
                    strength: q.strength(),
                    swing: q.swing(),
                    align: align_file(q.align),
                    groove: grooves::choice_file(&q),
                    habit: q.keep_habit,
                }
            }),
            folded_lanes: (s.folded_lanes.iter())
                .filter_map(|&(track, target)| {
                    let t = doc.track(track)?;
                    let file = LaneRefFile {
                        track: track.0,
                        target: target_json(t, target),
                    };
                    Some(serde_json::to_value(file).expect("a lane always serializes"))
                })
                .chain(s.master_lane_folded.then(master_lanes::master_fold_file))
                .collect(),
            monitor_effects: monitor::monitor_fx_file(&s.monitor_fx, doc),
            keys_from: keys_in::keys_from_file(&s.keys_in.from, doc),
            reference: (s.reference.as_deref())
                .and_then(|p| p.to_str())
                .map(str::to_owned),
            folded_folders: folders::folded_file(doc, &s.folded_folders),
            baked: freeze::baked_file(song),
        },
    };
    let mut bytes = serde_json::to_vec(&file).expect("a song always serializes");
    bytes.push(b'\n');
    bytes
}

fn align_file(align: QuantizeAlign) -> AlignFile {
    match align {
        QuantizeAlign::Start => AlignFile::Start,
        QuantizeAlign::StartAndEnd => AlignFile::StartAndEnd,
    }
}

fn align_of(align: &AlignFile) -> QuantizeAlign {
    match align {
        AlignFile::Start => QuantizeAlign::Start,
        AlignFile::StartAndEnd => QuantizeAlign::StartAndEnd,
    }
}

fn grid_file(grid: Grid) -> GridFile {
    GridFile {
        division: grid.division(),
        triplet: grid.triplet,
    }
}

/// Values out of range fall back to the default, one setting at a time.
fn roll_settings(s: &SessionFile) -> RollSettings {
    let grid = |division, triplet| Grid::new(division, triplet);
    RollSettings {
        grid: s
            .grid
            .as_ref()
            .and_then(|g| grid(g.division, g.triplet))
            .unwrap_or_default(),
        scale: s
            .scale
            .as_ref()
            .and_then(|sc| {
                let mut scale = MusicalScale::new(sc.root, scale_mode_of(&sc.mode), sc.lock)?;
                scale.highlight = sc.highlight;
                Some(scale)
            })
            .unwrap_or_default(),
        quantize: s
            .quantize
            .as_ref()
            .and_then(|q| {
                let align = align_of(&q.align);
                QuantizeSettings::new(grid(q.division, q.triplet)?, q.strength, q.swing, align)
                    .map(|new| grooves::with_choice(new, q.groove.as_ref()).with_habit(q.habit))
            })
            .unwrap_or_default(),
    }
}

const KIND_VOCAL: &str = "vocal";
const KIND_KEYS: &str = "keys";

fn input_name(input: VocalInput) -> &'static str {
    match input {
        VocalInput::Mono1 => "mono1",
        VocalInput::Mono2 => "mono2",
        VocalInput::Stereo12 => "stereo12",
    }
}

fn input_of(name: &str) -> Option<VocalInput> {
    VocalInput::ALL.into_iter().find(|&i| input_name(i) == name)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `N` bytes from `2 * N` hex digits, lower case as `hex` writes them or upper.
fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.as_bytes();
    if text.len() != 2 * N {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}

/// The audio files of the table that a take of a clip plays, shown or not, or that a sound
/// of a track is made of, in the order of the table: what a song file names,
/// and what a save puts into the song's folder
/// (docs/architecture.md 22-4, 22-18 A2). The table of an open song may hold more: files of
/// clips that were deleted, which an undo brings back.
pub fn used_audio(doc: &Doc) -> Vec<Arc<AudioSource>> {
    let sounds = (doc.tracks.iter()).filter_map(|t| match &t.instrument {
        InstrumentRef::Sampler(s) => Some(s.audio.id.0),
        _ => None,
    });
    let used: HashSet<u32> = (doc.tracks.iter())
        .flat_map(|t| t.clips.iter())
        .flat_map(|c| c.takes.vocal().iter().map(|ct| ct.take.source.id.0))
        .chain(sounds)
        .collect();
    (doc.audio.iter())
        .filter(|a| used.contains(&a.id.0))
        .cloned()
        .collect()
}

fn audio_take_file(take: &AudioTake) -> AudioTakeFile {
    AudioTakeFile {
        id: take.id.0,
        audio: take.source.id.0,
        first_frame: take.first_frame,
        frames: take.frames,
        sync: take.sync.as_ref().map(|s| SyncFile {
            tempo: s.tempo.centi(),
            head_ramp: s.head_ramp,
            points: (s.points.iter())
                .map(|p| TempoPointFile {
                    tick: p.tick,
                    tempo: p.tempo.centi(),
                    ramp: p.ramp,
                })
                .collect(),
        }),
        fixes: (take.fixes.iter())
            .map(|f| (f.from, f.to, f.cents, f.flatten))
            .collect(),
        warp: take.warp.iter().map(|m| (m.src, m.at)).collect(),
    }
}

/// `bits` of the audio table as it is read. A number between those of [`AUDIO_BITS`] is the
/// valid bits of a wav's extensible head (20 in containers of 24), which songs may hold: it
/// reads as the next one up, the container such a file is read from. `None` for a number no
/// file says (0, more than 64).
fn audio_bits(bits: u8) -> Option<u8> {
    AUDIO_BITS
        .into_iter()
        .find(|&b| b >= bits)
        .filter(|_| bits > 0)
}

/// `None` for a name that could lead out of the song's audio folder.
fn audio_source(a: AudioFile) -> Option<AudioSource> {
    let plain = !a.file.is_empty()
        && a.file != "."
        && a.file != ".."
        && !a.file.contains(['/', '\\', '\0']);
    let bits = match a.bits {
        Some(bits) => Some(audio_bits(bits)?),
        None => None,
    };
    (plain && a.rate > 0 && matches!(a.channels, 1 | 2)).then_some(())?;
    Some(AudioSource {
        id: AudioId(a.id),
        uid: unhex(&a.uid)?,
        file: a.file,
        frames: a.frames,
        sample_rate: a.rate,
        channels: a.channels,
        bits,
        sha256: match a.sha256 {
            Some(h) => Some(unhex(&h)?),
            None => None,
        },
    })
}

fn audio_take(t: AudioTakeFile, audio: &HashMap<u32, Arc<AudioSource>>) -> Option<AudioTake> {
    let source = audio.get(&t.audio)?.clone();
    let end = t.first_frame.checked_add(t.frames)?;
    (t.frames > 0 && end <= source.frames).then_some(())?;
    let sync = match t.sync {
        None => None,
        Some(s) => {
            let mut points = Vec::with_capacity(s.points.len());
            for p in s.points {
                let after = points.last().is_none_or(|b: &TempoPoint| b.tick < p.tick);
                (p.tick >= 1 && p.tick <= MAX_TICK && after).then_some(())?;
                points.push(TempoPoint {
                    tick: p.tick,
                    tempo: Tempo::from_centi(p.tempo)?,
                    ramp: p.ramp,
                });
            }
            Some(SourceTempo {
                tempo: Tempo::from_centi(s.tempo)?,
                head_ramp: s.head_ramp,
                points,
            })
        }
    };
    // Fixes that cannot be read as fixes are none: the take sounds as it was sung.
    let fixes: Vec<BlobFix> = (t.fixes.into_iter())
        .map(|(from, to, cents, flatten)| BlobFix {
            from,
            to,
            cents,
            flatten,
        })
        .collect();
    // And markers that cannot be are none: the take is not warped.
    let warp: Vec<meloet_model::WarpMarker> = (t.warp.into_iter())
        .map(|(src, at)| meloet_model::WarpMarker { src, at })
        .collect();
    Some(AudioTake {
        id: TakeId(t.id),
        source,
        first_frame: t.first_frame,
        frames: t.frames,
        sync,
        fixes: Some(fixes)
            .filter(|f| meloet_model::fixes_are_valid(f))
            .unwrap_or_default(),
        warp: Some(warp)
            .filter(|w| meloet_model::warp_is_valid(w))
            .unwrap_or_default(),
    })
}

fn take_file(take: &Take) -> TakeFile {
    TakeFile {
        id: take.id.0,
        length: take.length,
        notes: take
            .notes
            .iter()
            .map(|n| match n.from {
                None => NoteFile::Plain(n.start, n.length, n.key, n.velocity),
                Some(f) => NoteFile::From(n.start, n.length, n.key, n.velocity, f.get()),
            })
            .collect(),
        controls: take
            .controls
            .iter()
            .map(|c| match c.value {
                ControlValue::Cc { number, value } => ControlFile::Cc(c.tick, number, value),
                ControlValue::PitchBend(v) => ControlFile::Bend(c.tick, BendTag::Bend, v),
            })
            .collect(),
        origin: take.origin.as_ref().map(|o| OriginFile {
            take: o.take.id.0,
            division: o.settings.grid.division(),
            triplet: o.settings.grid.triplet,
            strength: o.settings.strength(),
            swing: o.settings.swing(),
            align: align_file(o.settings.align),
            groove: grooves::choice_file(&o.settings),
            habit: o.settings.keep_habit,
        }),
        made: made::note_marks_file(take),
    }
}

pub fn decode(bytes: &[u8]) -> Result<Song, ReadError> {
    let broken = |e: serde_json::Error| ReadError::Broken(e.to_string());
    let head: Head = serde_json::from_slice(bytes).map_err(broken)?;
    if head.format != FORMAT {
        return Err(ReadError::Broken(format!(
            "the format is {:?}",
            head.format
        )));
    }
    let version = head.version;
    if version > VERSION {
        return Err(ReadError::TooNew { version });
    }
    if version < OLDEST_VERSION {
        return Err(ReadError::TooOld { version });
    }
    let file: SongFile = serde_json::from_slice(bytes).map_err(broken)?;
    to_song(file).ok_or_else(|| ReadError::Broken("a value breaks a rule of the song".to_owned()))
}

/// `None` when anything breaks a rule the model keeps.
fn to_song(file: SongFile) -> Option<Song> {
    let mut takes = HashMap::new();
    // Origin takes first: they have no origin themselves.
    let (derived, recorded): (Vec<TakeFile>, Vec<TakeFile>) =
        file.takes.into_iter().partition(|t| t.origin.is_some());
    for t in recorded.into_iter().chain(derived) {
        if takes.contains_key(&t.id) {
            return None;
        }
        let origin = match &t.origin {
            None => None,
            Some(o) => {
                let take: &Arc<Take> = takes.get(&o.take)?;
                if take.origin.is_some() {
                    return None;
                }
                let grid = Grid::new(o.division, o.triplet)?;
                let settings =
                    QuantizeSettings::new(grid, o.strength, o.swing, align_of(&o.align))?;
                let settings =
                    grooves::with_choice(settings, o.groove.as_ref()).with_habit(o.habit);
                Some(TakeOrigin {
                    take: take.clone(),
                    settings,
                })
            }
        };
        takes.insert(t.id, Arc::new(to_take(t, origin)?));
    }
    let mut d = file.song;
    // The audio table, then the takes that play it. Their ids are no keys take's.
    let mut audio = HashMap::new();
    let mut audio_table = Vec::with_capacity(d.audio.len());
    for a in std::mem::take(&mut d.audio) {
        let source = Arc::new(audio_source(a)?);
        if takes.contains_key(&source.id.0) || audio.insert(source.id.0, source.clone()).is_some() {
            return None;
        }
        audio_table.push(source);
    }
    audio_table.sort_by_key(|a| a.id);
    let mut audio_takes = HashMap::new();
    for t in file.audio_takes {
        let id = t.id;
        if takes.contains_key(&id) || audio.contains_key(&id) {
            return None;
        }
        if audio_takes
            .insert(id, Arc::new(audio_take(t, &audio)?))
            .is_some()
        {
            return None;
        }
    }
    let (returns, mut master) = d.mixer.map(|m| (m.returns, m.master)).unzip();
    let master_lane_files = (master.as_mut())
        .map(|m| std::mem::take(&mut m.automation))
        .unwrap_or_default();
    let tracks_n = d.tracks.len();
    if tracks_n > MAX_TRACKS {
        return None;
    }
    let mut track_ids = HashSet::new();
    let mut clip_ids = HashSet::new();
    let mut tracks = Vec::with_capacity(tracks_n);
    let mut lane_files = Vec::with_capacity(tracks_n);
    for t in d.tracks {
        if !track_ids.insert(t.id) {
            return None;
        }
        let kind = match (t.kind.as_deref(), t.input.as_deref()) {
            (None | Some(KIND_KEYS), None) => TrackKind::Keys,
            (Some(KIND_VOCAL), input) => TrackKind::Vocal {
                input: match input {
                    Some(name) => input_of(name)?,
                    None => VocalInput::default(),
                },
            },
            _ => return None,
        };
        let mut clips: Vec<Arc<Clip>> = Vec::with_capacity(t.clips.len());
        for c in t.clips {
            if !clip_ids.insert(c.id) {
                return None;
            }
            let range = TickRange::new(c.start, c.end).filter(|_| c.end <= MAX_TICK)?;
            if clips
                .last()
                .is_some_and(|before| before.end > range.start())
                || c.active >= c.takes.len()
            {
                return None;
            }
            // A clip holds what its track holds: audio with a shape, or notes without.
            if c.shape.is_some() != kind.is_vocal() {
                return None;
            }
            let clip_takes = match &c.shape {
                None => ClipTakes::Keys(
                    (c.takes.iter())
                        .map(|ct| {
                            let take = takes.get(&ct.take)?;
                            let zero = (c.start as i64).checked_add(ct.offset)?;
                            (zero.unsigned_abs() <= MAX_TICK && take.length <= MAX_TICK)
                                .then_some(())?;
                            Some(ClipTake {
                                take: take.clone(),
                                offset: ct.offset,
                            })
                        })
                        .collect::<Option<Vec<_>>>()?,
                ),
                Some(shape) => {
                    let shape = AudioShape {
                        fade_in: shape.fade_in,
                        fade_out: shape.fade_out,
                        gain: Some(shape.gain_db)
                            .filter(|db| (ClipGain::MIN_DB..=ClipGain::MAX_DB).contains(db))
                            .and_then(ClipGain::from_db)?,
                        follow: shape.follow,
                        semitones: shape.semitones,
                        cents: shape.cents,
                        keep_formant: shape.keep_formant,
                        tune: tune::tune_of(shape.tune.as_ref()),
                        method: match shape.pitch_method {
                            None | Some(PitchMethodFile::Psola) => PitchMethod::Psola,
                            Some(PitchMethodFile::Stretch) => PitchMethod::Stretch,
                        },
                    };
                    let fades = shape.fade_in.checked_add(shape.fade_out)?;
                    (shape.is_valid() && fades <= c.end - c.start).then_some(())?;
                    ClipTakes::Vocal {
                        takes: (c.takes.iter())
                            .map(|ct| {
                                let take = audio_takes.get(&ct.take)?;
                                let zero = (c.start as i64).checked_add(ct.offset)?;
                                (zero.unsigned_abs() <= MAX_TICK).then_some(())?;
                                Some(ClipTake {
                                    take: take.clone(),
                                    offset: ct.offset,
                                })
                            })
                            .collect::<Option<Vec<_>>>()?,
                        shape,
                    }
                }
            };
            let comp = comp::comp_of(
                c.comp.unwrap_or_default(),
                kind.is_vocal(),
                c.end - c.start,
                c.takes.len(),
            );
            let level = level::level_of(c.level, kind.is_vocal(), c.end - c.start);
            clips.push(Arc::new(Clip {
                id: ClipId(c.id),
                name: c.name,
                start: c.start,
                end: c.end,
                takes: clip_takes,
                active: c.active,
                comp,
                level,
            }));
        }
        tracks.push(Arc::new(Track {
            id: TrackId(t.id),
            name: t.name,
            color: TrackColor::new(t.color)?,
            kind,
            instrument: instrument_of(t.instrument, &audio),
            channel: Channel {
                gain: gain_of(t.gain_db),
                pan: pan_of(t.pan.unwrap_or(0)),
                inserts: inserts_of(t.inserts.unwrap_or_default()),
            },
            sends: (t.sends).map_or(meloet_model::NO_SENDS, |s| s.sends()),
            sends_pre: routing::sends_pre_of(t.sends_pre),
            output: routing::output_of(t.output),
            muted: t.muted,
            clips,
            automation: Vec::new(),
            arp: arp::arp_of(t.arp),
            knobs: knobs::knobs_of(t.knobs),
            voice: voice_preset::voice_of(t.voice, kind.is_vocal()),
        }));
        lane_files.push(t.automation);
    }
    if clip_ids
        .iter()
        .chain(takes.keys())
        .chain(audio.keys())
        .chain(audio_takes.keys())
        .any(|&id| id >= d.next_id)
        || clip_ids
            .iter()
            .any(|id| audio.contains_key(id) || audio_takes.contains_key(id))
    {
        return None;
    }
    // An id of the audio is no clip's, no take's, no marker's and no insert's.
    let other_id = |id: u32| audio.contains_key(&id) || audio_takes.contains_key(&id);
    let mut timeline = Timeline::new(
        Tempo::from_centi(d.tempo)?,
        Meter::new(d.meter[0], d.meter[1])?,
    );
    let s = file.session;
    timeline.head_ramp = d.head_ramp;
    for p in d.tempo_points {
        timeline.tempo_points.push(TempoPoint {
            tick: Some(p.tick).filter(|&t| t <= MAX_TICK)?,
            tempo: Tempo::from_centi(p.tempo)?,
            ramp: p.ramp,
        });
    }
    for c in d.meter_changes {
        timeline.meter_changes.push(MeterChange {
            bar: c.bar,
            meter: Meter::new(c.meter[0], c.meter[1])?,
        });
    }
    // Out of order, two at one place, or one at the head.
    timeline.check().ok()?;
    let loop_range = d.loop_range;
    let lyric_files = std::mem::take(&mut d.lyrics);
    let chord_file = d.chords.take();
    let frozen_file = std::mem::take(&mut d.frozen);
    let mix_snapshot_file = std::mem::take(&mut d.mix_snapshots);
    let groove_file = d.grooves.take();
    let made_file = std::mem::take(&mut d.made);
    let mut markers = Vec::with_capacity(d.markers.len());
    let mut marker_ids = HashSet::new();
    for m in d.markers {
        // A marker's id is no clip's, no take's and no other marker's.
        if !marker_ids.insert(m.id)
            || m.id >= d.next_id
            || clip_ids.contains(&m.id)
            || takes.contains_key(&m.id)
            || other_id(m.id)
            || m.tick > MAX_TICK
        {
            return None;
        }
        markers.push(Marker {
            id: MarkerId(m.id),
            tick: m.tick,
            name: m.name,
            // A color a newer meloet wrote is no color here.
            color: m.color.and_then(TrackColor::new),
        });
    }
    markers.sort_by_key(|m| (m.tick, m.id));
    let (own_returns, own_master) = (returns.is_some(), master.is_some());
    let mut doc = Doc {
        name: d.name,
        timeline: Arc::new(timeline),
        markers: Arc::new(markers),
        mute_sets: Arc::new(mute_sets_of(d.mute_sets, |id| {
            track_ids.contains(&id) || id < d.next_id
        })),
        lyrics: Arc::default(),
        loop_range: match loop_range {
            Some(r) => Some(TickRange::new(r.start, r.end).filter(|_| r.end <= MAX_TICK)?),
            None => None,
        },
        tracks,
        returns: match returns {
            Some(r) => {
                let mut returns = mixer::Returns::new(return_of(r.a), return_of(r.b));
                let more = [r.c, r.d, r.e, r.f, r.g, r.h];
                for (bus, file) in Bus::ALL[2..].iter().zip(more) {
                    if let Some(file) = file {
                        returns.put(*bus, return_of(file));
                    }
                }
                returns
            }
            None => mixer::new_song_returns(),
        },
        master: match master {
            Some(m) => Arc::new(Channel {
                gain: gain_of(m.gain_db),
                pan: pan_of(m.pan),
                inserts: inserts_of(m.inserts),
            }),
            None => mixer::new_song_master(),
        },
        master_lanes: Vec::new(),
        audio: Arc::new(audio_table),
        next_id: d.next_id,
        knob_ties: Arc::default(),
        folders: folders::folders_of(d.folders),
        chords: Arc::default(),
        frozen: Arc::default(),
        mix_snapshots: Arc::default(),
        grooves: Arc::default(),
        made: Arc::default(),
    };
    // The returns and the master of a new song come with ids of their own, which this song
    // may have given to something else.
    if !own_returns {
        for r in &mut doc.returns {
            for insert in Arc::make_mut(r).channel.inserts.iter_mut().flatten() {
                insert.id = NO_INSERT_ID;
            }
        }
    }
    if !own_master {
        for insert in Arc::make_mut(&mut doc.master).inserts.iter_mut().flatten() {
            insert.id = NO_INSERT_ID;
        }
    }
    let taken = |id| {
        clip_ids.contains(&id)
            || takes.contains_key(&id)
            || marker_ids.contains(&id)
            || other_id(id)
    };
    give_insert_ids(&mut doc, taken)?;
    // No id given out from now on is a sound's.
    let sounds = (doc.tracks.iter()).filter_map(|t| match &t.instrument {
        InstrumentRef::Sampler(s) => Some(s.id.0),
        _ => None,
    });
    if let Some(high) = sounds.max() {
        doc.next_id = doc.next_id.max(high.saturating_add(1));
    }
    let folded_folders = folders::settle_folders(&mut doc, s.folded_folders.clone(), taken)?;
    meloet_model::mixer::drop_bad_keys(&mut doc);
    for (slot, files) in doc.tracks.iter_mut().zip(lane_files) {
        let track = Arc::make_mut(slot);
        track.automation = lanes_of(track, files, &mut doc.next_id)?;
    }
    meloet_model::mixer::mend_routing(&mut doc);
    doc.master_lanes = master_lanes::master_lanes_of(master_lane_files, &mut doc.next_id)?;
    doc.lyrics = Arc::new(lyrics::lyrics_of(lyric_files, &mut doc.next_id)?);
    let mut next_id = doc.next_id;
    doc.chords = Arc::new(chords::chords_of(chord_file, &doc, &mut next_id)?);
    doc.next_id = next_id;
    freeze::frozen_of(frozen_file, &mut doc);
    doc.mix_snapshots = Arc::new(mix_snapshots::snapshots_of(mix_snapshot_file, &doc));
    doc.grooves = Arc::new(grooves::grooves_of(groove_file, &doc));
    doc.made = Arc::new(made::made_of(made_file, &doc));
    doc.knob_ties = Arc::new(ties::ties_of(d.knob_ties, &doc));
    let known = |id: u32| track_ids.contains(&id).then_some(TrackId(id));
    let roll = roll_settings(&s);
    let punch_range = (s.punch)
        .filter(|p| p.end <= meloet_model::MAX_TICK)
        .and_then(|p| meloet_model::TickRange::new(p.start, p.end));
    let session = Session {
        // A target that is gone falls back to the first track rather than failing the song.
        play_target: s
            .play_target
            .and_then(known)
            .or(doc.tracks.first().map(|t| t.id)),
        last_keys: None,
        armed_vocals: BTreeSet::new(),
        monitored: BTreeSet::new(),
        loop_on: s.loop_on,
        punch_on: s.punch_on && punch_range.is_some(),
        punch_range,
        roll,
        soloed: BTreeSet::new(),
        master_lane_folded: (s.folded_lanes.iter()).any(|v| master_lanes::is_master_fold(v, &doc)),
        folded_lanes: (s.folded_lanes.into_iter())
            .filter_map(|v| {
                let file: LaneRefFile = serde_json::from_value(v).ok()?;
                let t = doc.track(TrackId(file.track))?;
                let target = target_of(t, &file.target)?;
                t.lane(target).map(|_| (t.id, target))
            })
            .collect(),
        monitor_fx: monitor::monitor_fx_of(s.monitor_effects, &doc),
        keys_in: meloet_model::KeysIn {
            armed: BTreeSet::new(),
            from: keys_in::keys_from_of(s.keys_from, &doc),
        },
        baked: freeze::baked_of(s.baked, &doc),
        reference: (s.reference.map(PathBuf::from)).filter(|p| p.is_absolute()),
        folded_folders,
    };
    Some(Song { doc, session })
}

fn to_take(t: TakeFile, origin: Option<TakeOrigin>) -> Option<Take> {
    let from_len = origin.as_ref().map_or(0, |o| o.take.notes.len());
    let mut notes = t
        .notes
        .into_iter()
        .map(|n| {
            let (start, length, key, velocity, from) = match n {
                NoteFile::Plain(s, l, k, v) => (s, l, k, v, None),
                // An index into the origin take. A take with no origin reads the note as plain.
                NoteFile::From(s, l, k, v, _) if origin.is_none() => (s, l, k, v, None),
                NoteFile::From(s, l, k, v, f) => {
                    ((f as usize) < from_len).then_some((s, l, k, v, OriginIndex::new(f)))?
                }
            };
            (length >= 1 && key <= 127 && (1..=127).contains(&velocity)).then_some(Note {
                start,
                length,
                key,
                velocity,
                from,
                made: meloet_model::Made::Person,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    made::put_note_marks(&mut notes, t.made);
    let controls = t
        .controls
        .into_iter()
        .map(|c| match c {
            ControlFile::Cc(tick, number, value) => {
                (number <= 127 && value <= 127).then_some(ControlPoint {
                    tick,
                    value: ControlValue::Cc { number, value },
                })
            }
            ControlFile::Bend(tick, _, v) => (-8192..=8191).contains(&v).then_some(ControlPoint {
                tick,
                value: ControlValue::PitchBend(v),
            }),
        })
        .collect::<Option<Vec<_>>>()?;
    if !notes.is_sorted_by_key(|n| n.start)
        || !controls.is_sorted_by_key(|c| c.tick)
        || (notes.iter()).any(|n| n.start.checked_add(n.length).is_none_or(|e| e > MAX_TICK))
        || controls.last().is_some_and(|c| c.tick > MAX_TICK)
    {
        return None;
    }
    Some(Take {
        id: TakeId(t.id),
        length: t.length,
        notes: notes.into(),
        controls: controls.into(),
        origin,
    })
}

// ---- files ----

/// The folder of meloet's songs in the PC's music folder.
pub const SONGS_FOLDER: &str = "meloet";

/// Where songs go when nothing else is said: `$MELOET_SONGS_DIR`, or [`SONGS_FOLDER`] in the
/// PC's music folder (`~/Music` when the PC names none). It is made when a save needs it.
pub fn songs_dir() -> Option<PathBuf> {
    #[cfg(feature = "dev-hooks")]
    if let Some(dir) = std::env::var_os("MELOET_SONGS_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let music = meloet_os::dirs::music_dir()
        .or_else(|| meloet_os::dirs::home_dir().map(|h| h.join("Music")))?;
    Some(music.join(SONGS_FOLDER))
}

/// Whether `dir` is a song's folder as a first save makes it: it holds `<its name>.meloet`.
pub fn is_song_folder(dir: &Path) -> bool {
    dir.file_name().is_some_and(|name| {
        let mut file = name.to_os_string();
        file.push(format!(".{EXTENSION}"));
        dir.join(file).is_file()
    })
}

/// `<name>.meloet.prev`: the file as it was before the last save, beside the file `path` is or
/// points at.
pub fn previous_path(path: &Path) -> PathBuf {
    let path = &real_path(path).unwrap_or_else(|_| path.to_path_buf());
    let name = path.file_name().unwrap_or_default();
    if name.len() + ".prev".len() > FILE_NAME_BYTES {
        return path.with_file_name(fitted("", &name.to_string_lossy(), ".prev"));
    }
    let mut name = OsString::from(name);
    name.push(".prev");
    path.with_file_name(name)
}

pub fn read(path: &Path) -> Result<Song, ReadError> {
    decode(&fs::read(path).map_err(ReadError::Io)?)
}

/// Writes the song over `path`. Before that, the file there (when it reads as a song and is
/// not these same bytes) becomes `<name>.meloet.prev`; a song of a version this meloet does
/// not read is copied to `<name>.meloet.v<version>` instead, and `.prev` stays. Every file is
/// a [`NewFile`], synced before it is renamed into place, and the folder after, so `path` is
/// always one whole song: the one before or this one. A link at `path` stays a link: the file
/// it points at is replaced, and the copies go beside that file. They all keep the permissions
/// of the song.
pub fn save(path: &Path, song: &Song) -> io::Result<()> {
    let path = &real_path(path)?;
    let bytes = encode(song);
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    let dir = dir.unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?
        .to_string_lossy()
        .into_owned();
    let mut fresh = NewFile::create(path)?;
    fresh.write_all(&bytes)?;
    fresh.sync_all()?;
    // A file that does not read as a song is not kept: it would push out a good copy. Nor is
    // the song as it is written now: `.prev` stays the one before it.
    if let Ok(old) = fs::read(path)
        && old != bytes
    {
        match decode(&old) {
            Ok(_) => keep_beside(&previous_path(path), &old, path)?,
            Err(ReadError::TooNew { version } | ReadError::TooOld { version }) => {
                keep_other_version(dir, &name, &old, version, path)?;
            }
            Err(_) => {}
        }
    }
    fresh.put_synced()
}

/// `bytes` as the whole of `place`, with the permissions of the song at `song`.
fn keep_beside(place: &Path, bytes: &[u8], song: &Path) -> io::Result<()> {
    let mut copy = NewFile::create(place)?;
    copy.keep_mode_of(song);
    copy.write_all(bytes)?;
    copy.put()
}

/// A song this meloet cannot read, of `version`, is copied to `<name>.v<version>` (then
/// `<name>.v<version> 2`, … when that name holds other bytes) beside the song at `song`, so
/// that a save never writes over it. Nothing is written when one of those names already holds
/// these bytes.
fn keep_other_version(
    dir: &Path,
    name: &str,
    old: &[u8],
    version: u32,
    song: &Path,
) -> io::Result<()> {
    for n in 1u32.. {
        let after = if n == 1 {
            format!(".v{version}")
        } else {
            format!(".v{version} {n}")
        };
        let place = dir.join(fitted("", name, &after));
        match fs::read(&place) {
            Ok(there) if there == old => return Ok(()),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return keep_beside(&place, old, song),
            // A folder, or a file that does not open, of that name.
            Err(_) if place.symlink_metadata().is_ok() => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("u32 names run out")
}

/// The bytes a file name holds.
const FILE_NAME_BYTES: usize = 255;

/// `{before}{name}{after}`, with `name` cut between two characters so that it fits a file
/// name.
fn fitted(before: &str, name: &str, after: &str) -> String {
    let room = FILE_NAME_BYTES.saturating_sub(before.len() + after.len());
    let mut end = name.len().min(room);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{before}{}{after}", &name[..end])
}

/// The first save: makes `<base>/<name>/<name>.meloet`. When `<base>/<name>` is there already
/// (another song, or anything), the name gets " 2", " 3", … (a number it ends with counts up:
/// `new_folder_names`) and so does the song. Returns the path and the name the song has now.
pub fn save_new(base: &Path, song: &Song) -> io::Result<(PathBuf, String)> {
    save_new_with(base, song, |_| Ok(()))
}

/// As [`save_new`]. `before` is called with the new folder before the song's file is
/// written into it: the song's audio is put there first (docs/architecture.md 22-4).
pub fn save_new_with(
    base: &Path,
    song: &Song,
    mut before: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<(PathBuf, String)> {
    fs::create_dir_all(base)?;
    for name in new_folder_names(&song.doc.name) {
        let dir = base.join(&name);
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        let path = dir.join(format!("{name}.{EXTENSION}"));
        let mut named = song.clone();
        named.doc.name = name.clone();
        return match before(&dir).and_then(|()| save(&path, &named)) {
            Ok(()) => Ok((path, name)),
            Err(e) => {
                // Only when it is empty: audio that was moved in stays where it is found.
                let _ = fs::remove_dir(&dir);
                Err(e)
            }
        };
    }
    unreachable!("u32 names run out")
}

/// The names [`save_new_with`] tries, in order, for a song named `song`: its folder's name,
/// then that with " 2", " 3", …. A folder's name that ends in " N" (N a whole number from 2,
/// in ASCII digits with no leading 0) counts up instead: "曲 2", then "曲 3", "曲 4", ….
fn new_folder_names(song: &str) -> impl Iterator<Item = String> {
    let name = folder_name(song);
    let (stem, next) = match counted(&name) {
        Some((stem, n)) => (stem.to_owned(), u128::from(n) + 1),
        None => (name.clone(), 2),
    };
    std::iter::once(name)
        .chain((0..u32::MAX).map(move |k| format!("{stem} {}", next + u128::from(k))))
}

/// `name` as the stem and N when it ends in " N" with N a whole number from 2 written in ASCII
/// digits with no leading 0, below `u64::MAX`.
fn counted(name: &str) -> Option<(&str, u64)> {
    let (stem, number) = name.rsplit_once(' ')?;
    if stem.is_empty()
        || number.starts_with('0')
        || number.is_empty()
        || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let n: u64 = number.parse().ok()?;
    (n >= 2 && n.checked_add(1).is_some()).then_some((stem, n))
}

/// The name a first save into `base` gives a song named `song` ([`save_new_with`]) as things
/// are now: the first of its names that nothing in `base` has.
pub fn new_folder_name(base: &Path, song: &str) -> String {
    (new_folder_names(song))
        .find(|name| base.join(name).symlink_metadata().is_err())
        .expect("u32 names run out")
}

/// Where a first save into `base` puts a song named `song` while the name is free: the song's
/// file `<base>/<name>/<name>.meloet`, and `<name>`, the song's name made fit for a folder.
/// A song is there when that file is.
pub fn first_place(base: &Path, song: &str) -> (PathBuf, String) {
    let name = folder_name(song);
    (base.join(&name).join(format!("{name}.{EXTENSION}")), name)
}

/// The name of the file of a song named `song`, as the first save names it.
pub fn file_name_for(song: &str) -> String {
    format!("{}.{EXTENSION}", folder_name(song))
}

/// The song's name made fit for a folder (`meloet_os::fs::clean_name`), cut so that the file
/// names made from it ([`save_new_with`], [`save`]) fit. What only Windows refuses is `_` on
/// every OS here: a song's folder is carried from one PC to another.
fn folder_name(song: &str) -> String {
    let carried: String = song
        .chars()
        .map(|c| if ":*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let name = meloet_os::fs::clean_name(&carried);
    if name.is_empty() {
        "meloet".into()
    } else {
        name
    }
}

mod arp;
mod chords;
mod comp;
#[cfg(test)]
mod eq_tests;
mod folders;
#[cfg(test)]
mod folders_tests;
mod freeze;
mod grooves;
#[cfg(test)]
mod grooves_tests;
#[cfg(test)]
mod habit_tests;
#[cfg(test)]
mod key_tests;
mod knobs;
#[cfg(test)]
mod left_out_tests;
mod level;
#[cfg(test)]
mod level_tests;
mod lyrics;
mod made;
#[cfg(test)]
mod made_tests;
mod master_lanes;
mod mix_snapshots;
#[cfg(test)]
mod mix_snapshots_tests;
#[cfg(test)]
mod multiband_tests;
mod outputs;
#[cfg(test)]
mod punch_tests;
pub mod recovery;
mod routing;
#[cfg(test)]
mod routing_tests;
#[cfg(any(test, feature = "test-help"))]
pub mod test_help;
#[cfg(test)]
mod tests;
mod ties;
mod tune;
#[cfg(test)]
mod vocal_tests;
mod voice_preset;
#[cfg(test)]
mod voice_preset_tests;
pub use freeze::saved_audio;
