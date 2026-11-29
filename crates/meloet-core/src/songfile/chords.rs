//! Round 14 E7 in the song file (still version 7): `"chords": {"chords": [{"tick": 0, "root":
//! 9, "quality": "minorSeventh"}], "keys": [{"tick": 0, "root": 7, "mode": "major"}],
//! "follow": [3]}`, each list in the order of tick, the field left out when the lane is empty
//! (and each list when it is). Chords and key changes have no ids in the file: they get new
//! ones when the song is read. An entry that is not understood (a kind a newer meloet wrote, a
//! root past 11, a tick past the song's limit) is skipped, and so is a second one at a tick; a
//! track id the song does not have is left out of `follow`. A meloet of version 7 that does
//! not know the field skips it.

use std::collections::BTreeSet;

use meloet_model::chords::{Chord, ChordLane, ChordMark, ChordQuality, KeyChange, SongKey};
use meloet_model::{ChordId, Doc, KeyChangeId, MAX_TICK, TrackId};
use serde::{Deserialize, Serialize};

use super::{ScaleModeFile, scale_mode_file, scale_mode_of};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum QualityFile {
    Major,
    Minor,
    Seventh,
    MajorSeventh,
    MinorSeventh,
    Sus4,
    Sus2,
    Dim,
    Aug,
    HalfDim,
    DimSeventh,
    Add9,
}

fn quality_file(q: ChordQuality) -> QualityFile {
    match q {
        ChordQuality::Major => QualityFile::Major,
        ChordQuality::Minor => QualityFile::Minor,
        ChordQuality::Seventh => QualityFile::Seventh,
        ChordQuality::MajorSeventh => QualityFile::MajorSeventh,
        ChordQuality::MinorSeventh => QualityFile::MinorSeventh,
        ChordQuality::Sus4 => QualityFile::Sus4,
        ChordQuality::Sus2 => QualityFile::Sus2,
        ChordQuality::Dim => QualityFile::Dim,
        ChordQuality::Aug => QualityFile::Aug,
        ChordQuality::HalfDim => QualityFile::HalfDim,
        ChordQuality::DimSeventh => QualityFile::DimSeventh,
        ChordQuality::Add9 => QualityFile::Add9,
    }
}

fn quality_of(q: QualityFile) -> ChordQuality {
    match q {
        QualityFile::Major => ChordQuality::Major,
        QualityFile::Minor => ChordQuality::Minor,
        QualityFile::Seventh => ChordQuality::Seventh,
        QualityFile::MajorSeventh => ChordQuality::MajorSeventh,
        QualityFile::MinorSeventh => ChordQuality::MinorSeventh,
        QualityFile::Sus4 => ChordQuality::Sus4,
        QualityFile::Sus2 => ChordQuality::Sus2,
        QualityFile::Dim => ChordQuality::Dim,
        QualityFile::Aug => ChordQuality::Aug,
        QualityFile::HalfDim => ChordQuality::HalfDim,
        QualityFile::DimSeventh => ChordQuality::DimSeventh,
        QualityFile::Add9 => ChordQuality::Add9,
    }
}

#[derive(Serialize, Deserialize)]
struct ChordFile {
    tick: u64,
    root: u8,
    quality: QualityFile,
}

#[derive(Serialize, Deserialize)]
struct KeyFile {
    tick: u64,
    root: u8,
    mode: ScaleModeFile,
}

#[derive(Serialize, Deserialize, Default)]
struct LaneFile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chords: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    follow: Vec<serde_json::Value>,
}

pub(super) fn chords_file(doc: &Doc) -> Option<serde_json::Value> {
    let lane = &doc.chords;
    if lane.is_empty() {
        return None;
    }
    let file = LaneFile {
        chords: (lane.chords.iter())
            .map(|c| {
                json(ChordFile {
                    tick: c.tick,
                    root: c.chord.root(),
                    quality: quality_file(c.chord.quality),
                })
            })
            .collect(),
        keys: (lane.keys.iter())
            .map(|k| {
                json(KeyFile {
                    tick: k.tick,
                    root: k.key.root(),
                    mode: scale_mode_file(k.key.mode),
                })
            })
            .collect(),
        follow: (lane.followers.iter())
            .filter(|&&t| doc.track(t).is_some())
            .map(|t| serde_json::Value::from(t.0))
            .collect(),
    };
    Some(json(file))
}

fn json(v: impl Serialize) -> serde_json::Value {
    serde_json::to_value(v).expect("plain data always serializes")
}

/// The lane, with ids from `next_id`. `None` only when the ids ran out.
pub(super) fn chords_of(
    value: Option<serde_json::Value>,
    doc: &Doc,
    next_id: &mut u32,
) -> Option<ChordLane> {
    let Some(file) = value.and_then(|v| serde_json::from_value::<LaneFile>(v).ok()) else {
        return Some(ChordLane::default());
    };
    let mut take_id = || -> Option<u32> {
        let id = *next_id;
        *next_id = id.checked_add(1)?;
        Some(id)
    };
    let mut chords: Vec<ChordMark> = Vec::with_capacity(file.chords.len());
    for value in file.chords {
        let Ok(c) = serde_json::from_value::<ChordFile>(value) else {
            continue;
        };
        let Some(chord) = Chord::new(c.root, quality_of(c.quality)) else {
            continue;
        };
        if c.tick > MAX_TICK || chords.iter().any(|x| x.tick == c.tick) {
            continue;
        }
        chords.push(ChordMark {
            id: ChordId(take_id()?),
            tick: c.tick,
            chord,
        });
    }
    let mut keys: Vec<KeyChange> = Vec::with_capacity(file.keys.len());
    for value in file.keys {
        let Ok(k) = serde_json::from_value::<KeyFile>(value) else {
            continue;
        };
        let Some(key) = SongKey::new(k.root, scale_mode_of(&k.mode)) else {
            continue;
        };
        if k.tick > MAX_TICK || keys.iter().any(|x| x.tick == k.tick) {
            continue;
        }
        keys.push(KeyChange {
            id: KeyChangeId(take_id()?),
            tick: k.tick,
            key,
        });
    }
    let followers: BTreeSet<TrackId> = (file.follow.iter())
        .filter_map(|v| v.as_u64().and_then(|id| u32::try_from(id).ok()))
        .map(TrackId)
        .filter(|&t| doc.track(t).is_some())
        .collect();
    chords.sort_by_key(|c| c.tick);
    keys.sort_by_key(|k| k.tick);
    Some(ChordLane {
        chords,
        keys,
        followers,
    })
}

#[cfg(test)]
mod tests;
