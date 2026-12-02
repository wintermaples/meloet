//! Round 14 M10 in the song file (still version 7): `"song": {"mixSnapshots": [...]}`, the
//! mixes kept under a name, left out when there are none. A meloet of version 7 that does not
//! know the field skips it (and drops the snapshots when it saves).
//!
//! ```json
//! {"name": "サビ前",
//!  "tracks": [{"id": 1, "gainDb": -3.0, "pan": 0, "sends": {"a": -15.0}, "sendsPre": ["a"],
//!              "inserts": [{"id": 12, "effect": "compressor", "params": {"ratio": 4.0, …},
//!                           "bypassed": true},
//!                          {"id": 14}]}],
//!  "returns": [{"bus": "a", "gainDb": 0.0, "pan": 0, "inserts": []}],
//!  "folders": [{"id": 40, "gainDb": 0.0, "pan": 0, "inserts": []}],
//!  "master": {"gainDb": 0.0, "pan": 0, "inserts": []}}
//! ```
//!
//! `gainDb` and a send are a number or `null` (−∞); a send that is −∞ is left out. An insert
//! with no `effect` is a plugin: a mix has only its 「とばす」. The parameters go by the names of
//! their tables, as the song's own inserts do.
//!
//! A snapshot that is not understood is skipped, and so is one whose name is taken or is no
//! name, and those past what a song holds. A strip or an insert of a snapshot whose id the song
//! has not given out is left out: the id could be given to something new, which the snapshot
//! would then change. An effect this meloet does not know is left out.

use std::collections::BTreeMap;
use std::sync::Arc;

use meloet_model::folders::FolderId;
use meloet_model::mix_snapshots::{
    InsertMix, MAX_MIX_SNAPSHOTS, MAX_NAME_CHARS, Mix, MixSnapshot, StripMix, TrackMix,
};
use meloet_model::{Bus, Doc, InsertId, NO_SENDS, SendsPre, TrackId};
use serde::{Deserialize, Serialize};

use super::routing::bus_named;
use super::{
    InsertFile, ParamFile, SlotFile, bool_or_false, bus_name, db, gain_of, inserts_of, is_false,
    pan_of, param_file,
};

#[derive(Serialize, Deserialize)]
struct InsertMixFile {
    id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    effect: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    params: BTreeMap<String, ParamFile>,
    #[serde(
        default,
        deserialize_with = "bool_or_false",
        skip_serializing_if = "is_false"
    )]
    bypassed: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StripMixFile {
    #[serde(deserialize_with = "db")]
    gain_db: Option<f64>,
    pan: i64,
    #[serde(default)]
    inserts: Vec<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackMixFile {
    id: u32,
    #[serde(flatten)]
    strip: StripMixFile,
    /// By the letter; a send that is −∞ is left out.
    #[serde(default)]
    sends: BTreeMap<String, Option<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sends_pre: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ReturnMixFile {
    bus: String,
    #[serde(flatten)]
    strip: StripMixFile,
}

#[derive(Serialize, Deserialize)]
struct FolderMixFile {
    id: u32,
    #[serde(flatten)]
    strip: StripMixFile,
}

#[derive(Serialize, Deserialize)]
struct MixSnapshotFile {
    name: String,
    #[serde(default)]
    tracks: Vec<serde_json::Value>,
    #[serde(default)]
    returns: Vec<serde_json::Value>,
    #[serde(default)]
    folders: Vec<serde_json::Value>,
    master: StripMixFile,
}

fn json<T: Serialize>(file: T) -> serde_json::Value {
    serde_json::to_value(file).expect("a mix always serializes")
}

fn strip_file(strip: &StripMix) -> StripMixFile {
    let insert = |i: &InsertMix| {
        let specs = i.kind.map_or(&[][..], |k| k.params());
        json(InsertMixFile {
            id: i.id.0,
            effect: i.kind.map(|k| k.name().to_owned()),
            params: (specs.iter().zip(&i.values))
                .map(|(spec, &v)| (spec.name.to_owned(), param_file(spec, spec.clamp(v))))
                .collect(),
            bypassed: i.bypassed,
        })
    };
    StripMixFile {
        gain_db: strip.gain.db(),
        pan: i64::from(strip.pan.get()),
        inserts: strip.inserts.iter().map(insert).collect(),
    }
}

pub(super) fn snapshots_file(doc: &Doc) -> Vec<serde_json::Value> {
    (doc.mix_snapshots.iter())
        .map(|s| {
            let track = |t: &TrackMix| {
                json(TrackMixFile {
                    id: t.id.0,
                    strip: strip_file(&t.strip),
                    sends: (Bus::ALL.into_iter())
                        .map(|b| (bus_name(b).to_owned(), t.sends[b.index()].db()))
                        .filter(|(_, db)| db.is_some())
                        .collect(),
                    sends_pre: (Bus::ALL.into_iter())
                        .filter(|b| t.pre[b.index()])
                        .map(|b| bus_name(b).to_owned())
                        .collect(),
                })
            };
            json(MixSnapshotFile {
                name: s.name.clone(),
                tracks: s.mix.tracks.iter().map(track).collect(),
                returns: (s.mix.returns.iter())
                    .map(|(bus, strip)| {
                        json(ReturnMixFile {
                            bus: bus_name(*bus).to_owned(),
                            strip: strip_file(strip),
                        })
                    })
                    .collect(),
                folders: (s.mix.folders.iter())
                    .map(|(id, strip)| {
                        json(FolderMixFile {
                            id: id.0,
                            strip: strip_file(strip),
                        })
                    })
                    .collect(),
                master: strip_file(&s.mix.master),
            })
        })
        .collect()
}

/// `given`: the id is one the song has given out.
fn strip_of(file: StripMixFile, given: &impl Fn(u32) -> bool) -> StripMix {
    let mut inserts: Vec<InsertMix> = Vec::new();
    for value in file.inserts {
        let Ok(i) = serde_json::from_value::<InsertMixFile>(value) else {
            continue;
        };
        let id = InsertId(i.id);
        if !given(i.id) || inserts.iter().any(|m| m.id == id) {
            continue;
        }
        let Some(effect) = i.effect else {
            inserts.push(InsertMix {
                id,
                kind: None,
                bypassed: i.bypassed,
                values: Vec::new(),
            });
            continue;
        };
        // Read as an insert of the song is: every value there and inside its range.
        let slot = SlotFile::Insert(InsertFile {
            id: Some(i.id),
            effect,
            params: i.params,
            bypassed: i.bypassed,
            key: None,
            voice: false,
        });
        let [read, ..] = inserts_of(vec![slot]);
        if let Some(read) = read {
            inserts.push(InsertMix {
                id,
                kind: read.kind(),
                bypassed: read.bypassed,
                values: read.values().to_vec(),
            });
        }
    }
    StripMix {
        gain: gain_of(file.gain_db),
        pan: pan_of(file.pan),
        inserts,
    }
}

fn mix_of(file: MixSnapshotFile, given: &impl Fn(u32) -> bool) -> Mix {
    let mut tracks: Vec<TrackMix> = Vec::new();
    for value in file.tracks {
        let Ok(t) = serde_json::from_value::<TrackMixFile>(value) else {
            continue;
        };
        if !given(t.id) || tracks.iter().any(|m| m.id.0 == t.id) {
            continue;
        }
        let mut sends = NO_SENDS;
        for (name, db) in t.sends {
            if let Some(bus) = bus_named(&name) {
                sends[bus.index()] = gain_of(db);
            }
        }
        let mut pre = SendsPre::default();
        for bus in t.sends_pre.iter().filter_map(|n| bus_named(n)) {
            pre[bus.index()] = true;
        }
        tracks.push(TrackMix {
            id: TrackId(t.id),
            strip: strip_of(t.strip, given),
            sends,
            pre,
        });
    }
    tracks.sort_unstable_by_key(|t| t.id);
    let mut returns: Vec<(Bus, StripMix)> = Vec::new();
    for value in file.returns {
        let Ok(r) = serde_json::from_value::<ReturnMixFile>(value) else {
            continue;
        };
        if let Some(bus) = bus_named(&r.bus).filter(|b| returns.iter().all(|(have, _)| have != b)) {
            returns.push((bus, strip_of(r.strip, given)));
        }
    }
    returns.sort_unstable_by_key(|r| r.0);
    let mut folders: Vec<(FolderId, StripMix)> = Vec::new();
    for value in file.folders {
        let Ok(f) = serde_json::from_value::<FolderMixFile>(value) else {
            continue;
        };
        if given(f.id) && folders.iter().all(|(have, _)| have.0 != f.id) {
            folders.push((FolderId(f.id), strip_of(f.strip, given)));
        }
    }
    folders.sort_unstable_by_key(|f| f.0);
    Mix {
        tracks,
        returns,
        folders,
        master: strip_of(file.master, given),
    }
}

/// The snapshots of the file for `doc`, the song read so far with every id it has given out
/// below its `next_id`.
pub(super) fn snapshots_of(values: Vec<serde_json::Value>, doc: &Doc) -> Vec<MixSnapshot> {
    let strips = (doc.tracks.iter().map(|t| (t.id.0, &t.channel)))
        .chain(doc.folders.iter().map(|f| (f.id.0, &f.channel)));
    let mut here: Vec<u32> = Vec::new();
    for (id, channel) in strips {
        here.push(id);
        here.extend(channel.inserts.iter().flatten().map(|i| i.id.0));
    }
    let on_buses = (doc.returns.iter().map(|r| &r.channel)).chain([&*doc.master]);
    here.extend(on_buses.flat_map(|c| c.inserts.iter().flatten().map(|i| i.id.0)));
    let given = |id: u32| id < doc.next_id || here.contains(&id);
    let mut all: Vec<MixSnapshot> = Vec::new();
    for value in values {
        let Ok(file) = serde_json::from_value::<MixSnapshotFile>(value) else {
            continue;
        };
        let name = file.name.trim().to_owned();
        let count = name.chars().count();
        if count == 0
            || count > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
            || all.iter().any(|s| s.name == name)
            || all.len() >= MAX_MIX_SNAPSHOTS
        {
            continue;
        }
        all.push(MixSnapshot {
            name,
            mix: Arc::new(mix_of(file, &given)),
        });
    }
    all
}
