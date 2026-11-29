//! The keyboard knobs in the song file (round 13 P5, still version 7): `"knobTies"` in the
//! song, left out when there are none, in the order they were tied:
//!
//! `{"channel": 0, "cc": 21, "target": {"kind": "volume", "track": 2}}`
//!
//! `channel` 0..=15, `cc` 0..=119. The target's strip is `"track": <id>`, `"return": "a"`,
//! `"master": true` or `"folder": <id>` (round 13 P1), and its kind `"volume"`, `"pan"`,
//! `"send"` (a track's, with `"bus"`), `"insert"` (with the insert's id as `"insert"` and the
//! `"param"`, as a lane names them) or `"instrument"` (a track's, with `"param"`).
//!
//! A tie that is not understood, that names a knob or a target a tie before it names, or
//! whose target the song does not have, is left out: the song reads without it.

use meloet_model::ties::{KnobTarget, KnobTie};
use meloet_model::{Bus, Doc, FolderId, InsertId, StripId, TrackId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::bus_name;

#[derive(Serialize, Deserialize)]
struct KnobTieFile {
    channel: u8,
    cc: u8,
    target: Value,
}

fn strip_file(strip: StripId, target: &mut Map<String, Value>) {
    let (key, value) = match strip {
        StripId::Track(track) => ("track", json!(track.0)),
        StripId::Return(bus) => ("return", json!(bus_name(bus))),
        StripId::Master => ("master", json!(true)),
        StripId::Folder(folder) => ("folder", json!(folder.0)),
    };
    target.insert(key.into(), value);
}

fn bus_of(value: Option<&Value>) -> Option<Bus> {
    match value?.as_str()? {
        "a" => Some(Bus::A),
        "b" => Some(Bus::B),
        _ => None,
    }
}

fn strip_of(target: &Value) -> Option<StripId> {
    let id = |name: &str| u32::try_from(target.get(name)?.as_u64()?).ok();
    if let Some(track) = id("track") {
        return Some(StripId::Track(TrackId(track)));
    }
    if let Some(bus) = bus_of(target.get("return")) {
        return Some(StripId::Return(bus));
    }
    if let Some(folder) = id("folder") {
        return Some(StripId::Folder(FolderId(folder)));
    }
    (target.get("master")?.as_bool()?).then_some(StripId::Master)
}

fn target_file(target: KnobTarget) -> Value {
    let mut file = Map::new();
    let (kind, strip) = match target {
        KnobTarget::Gain(strip) => ("volume", strip),
        KnobTarget::Pan(strip) => ("pan", strip),
        KnobTarget::Send(track, bus) => {
            file.insert("bus".into(), json!(bus_name(bus)));
            ("send", StripId::Track(track))
        }
        KnobTarget::Insert {
            strip,
            insert,
            param,
        } => {
            file.insert("insert".into(), json!(insert.0));
            file.insert("param".into(), json!(param));
            ("insert", strip)
        }
        KnobTarget::Instrument { track, param } => {
            file.insert("param".into(), json!(param));
            ("instrument", StripId::Track(track))
        }
    };
    file.insert("kind".into(), json!(kind));
    strip_file(strip, &mut file);
    Value::Object(file)
}

fn target_of(target: &Value) -> Option<KnobTarget> {
    let number = |name: &str| u32::try_from(target.get(name)?.as_u64()?).ok();
    let strip = strip_of(target)?;
    let track = || match strip {
        StripId::Track(track) => Some(track),
        _ => None,
    };
    Some(match target.get("kind")?.as_str()? {
        "volume" => KnobTarget::Gain(strip),
        "pan" => KnobTarget::Pan(strip),
        "send" => KnobTarget::Send(track()?, bus_of(target.get("bus"))?),
        "insert" => KnobTarget::Insert {
            strip,
            insert: InsertId(number("insert")?),
            param: number("param")?,
        },
        "instrument" => KnobTarget::Instrument {
            track: track()?,
            param: number("param")?,
        },
        _ => return None,
    })
}

pub(super) fn ties_file(doc: &Doc) -> Vec<Value> {
    (doc.knob_ties.iter())
        .map(|tie| {
            let file = KnobTieFile {
                channel: tie.channel,
                cc: tie.cc,
                target: target_file(tie.target),
            };
            serde_json::to_value(file).expect("a tie always serializes")
        })
        .collect()
}

/// The ties of the file that `doc` can keep (see the module's text).
pub(super) fn ties_of(values: Vec<Value>, doc: &Doc) -> Vec<KnobTie> {
    let mut ties: Vec<KnobTie> = Vec::new();
    for value in values {
        let Ok(file) = serde_json::from_value::<KnobTieFile>(value) else {
            continue;
        };
        let Some(target) = target_of(&file.target) else {
            continue;
        };
        let seen = (ties.iter())
            .any(|t| (t.channel, t.cc) == (file.channel, file.cc) || t.target == target);
        if seen || !KnobTie::is_knob(file.channel, file.cc) || !doc.has_knob_target(target) {
            continue;
        }
        ties.push(KnobTie {
            channel: file.channel,
            cc: file.cc,
            target,
        });
    }
    ties
}

#[cfg(test)]
mod tests;
