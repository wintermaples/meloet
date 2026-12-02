//! Round 14 N7 in the song file (still version 7): who made what (`meloet_model::made`).
//!
//! - A take: `"made": [[4, 12, 1], [20, 1, 2]]`, runs of notes that are not the person's
//!   alone: the index of the first, how many, and the mark (1 the AI link wrote it, 2 the AI
//!   link wrote it and the person changed it, 3 the person made it and the AI link changed
//!   it). Left out when every note is the person's.
//! - `"song": {"made": [{"what": "clip", "id": 12, "by": 1}, {"what": "volume", "strip":
//!   {"track": 2}, "by": 1}, {"what": "param", "insert": 31, "param": "threshold", "by": 2},
//!   {"what": "lane", "track": 2, "target": "volume", "by": 3}, …]}`, the marks of the other
//!   things. Left out when there are none.
//!
//! A run or an entry that is not understood, or names what the song does not have, is
//! skipped: what it marked reads as the person's.

use meloet_model::made::{Made, MadeBook, Thing};
use meloet_model::mixer::{Bus, Insert, InsertId, StripId};
use meloet_model::{AutoTarget, ClipId, Doc, FolderId, LaneHome, Note, Take, TrackId};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Strip {
    Track(u32),
    Return(u8),
    Master,
    Folder(u32),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Target {
    Volume,
    Pan,
    Send(u8),
    Mute,
    Instrument(u32),
    /// The insert's id and the parameter's number.
    Insert(u32, u32),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "camelCase")]
enum Entry {
    Clip {
        id: u32,
        by: u8,
    },
    /// The line at `tick`: the file keeps no ids of lines.
    Lyric {
        tick: u64,
        by: u8,
    },
    /// Without `track`: a lane of the master.
    Lane {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track: Option<u32>,
        target: Target,
        by: u8,
    },
    Volume {
        strip: Strip,
        by: u8,
    },
    Pan {
        strip: Strip,
        by: u8,
    },
    Send {
        track: u32,
        bus: u8,
        by: u8,
    },
    Instrument {
        track: u32,
        by: u8,
    },
    Effect {
        insert: u32,
        by: u8,
    },
    /// `param`: the parameter's name in the effect's table.
    Param {
        insert: u32,
        param: String,
        by: u8,
    },
    Tempo {
        tick: u64,
        by: u8,
    },
    Meter {
        bar: u32,
        by: u8,
    },
}

/// The runs of the notes of `take` that are not the person's alone.
pub(super) fn note_marks_file(take: &Take) -> Vec<serde_json::Value> {
    let mut runs: Vec<(u32, u32, u8)> = Vec::new();
    for (i, n) in take.notes.iter().enumerate() {
        let by = n.made.number();
        if by == 0 {
            continue;
        }
        match runs.last_mut() {
            Some((first, count, mark)) if *mark == by && (*first + *count) as usize == i => {
                *count += 1
            }
            _ => runs.push((i as u32, 1, by)),
        }
    }
    runs.into_iter().map(|run| serde_json::json!(run)).collect()
}

/// Puts the marks of `runs` on `notes`.
pub(super) fn put_note_marks(notes: &mut [Note], runs: Vec<serde_json::Value>) {
    for run in runs {
        let Ok((first, count, by)) = serde_json::from_value::<(u32, u32, u8)>(run) else {
            continue;
        };
        let (Some(made), Some(end)) = (Made::from_number(by), first.checked_add(count)) else {
            continue;
        };
        let Some(run) = notes.get_mut(first as usize..end as usize) else {
            continue;
        };
        run.iter_mut().for_each(|n| n.made = made);
    }
}

fn strip_file(strip: StripId) -> Strip {
    match strip {
        StripId::Track(t) => Strip::Track(t.0),
        StripId::Return(bus) => Strip::Return(bus.index() as u8),
        StripId::Master => Strip::Master,
        StripId::Folder(f) => Strip::Folder(f.0),
    }
}

fn strip_of(strip: Strip) -> Option<StripId> {
    Some(match strip {
        Strip::Track(t) => StripId::Track(TrackId(t)),
        Strip::Return(bus) => StripId::Return(Bus::from_index(bus as usize)?),
        Strip::Master => StripId::Master,
        Strip::Folder(f) => StripId::Folder(FolderId(f)),
    })
}

fn inserts(doc: &Doc) -> impl Iterator<Item = &Insert> {
    (doc.tracks.iter().map(|t| &t.channel))
        .chain(doc.returns.iter().map(|r| &r.channel))
        .chain(doc.folders.iter().map(|f| &f.channel))
        .chain([&*doc.master])
        .flat_map(|c| c.inserts.iter().flatten())
}

fn param_name(doc: &Doc, insert: InsertId, param: u32) -> Option<&'static str> {
    let kind = inserts(doc).find(|i| i.id == insert)?.kind()?;
    kind.params().get(param as usize).map(|p| p.name)
}

pub(super) fn made_file(doc: &Doc) -> Vec<serde_json::Value> {
    (doc.made.iter())
        .filter_map(|(thing, made)| {
            let by = made.number();
            let entry = match thing {
                Thing::Clip(id) => Entry::Clip { id: id.0, by },
                Thing::Lyric(id) => Entry::Lyric {
                    tick: doc.lyrics.iter().find(|l| l.id == id)?.tick,
                    by,
                },
                Thing::Lane(home, target) => Entry::Lane {
                    track: home.track().map(|t| t.0),
                    target: match target {
                        AutoTarget::Volume => Target::Volume,
                        AutoTarget::Pan => Target::Pan,
                        AutoTarget::Send(bus) => Target::Send(bus.index() as u8),
                        AutoTarget::Mute => Target::Mute,
                        AutoTarget::Instrument { param } => Target::Instrument(param),
                        AutoTarget::Insert { insert, param } => Target::Insert(insert.0, param),
                    },
                    by,
                },
                Thing::Volume(strip) => Entry::Volume {
                    strip: strip_file(strip),
                    by,
                },
                Thing::Pan(strip) => Entry::Pan {
                    strip: strip_file(strip),
                    by,
                },
                Thing::Send(track, bus) => Entry::Send {
                    track: track.0,
                    bus: bus.index() as u8,
                    by,
                },
                Thing::Instrument(track) => Entry::Instrument { track: track.0, by },
                Thing::Effect(insert) => Entry::Effect {
                    insert: insert.0,
                    by,
                },
                Thing::Param(insert, param) => Entry::Param {
                    insert: insert.0,
                    param: param_name(doc, insert, param)?.to_owned(),
                    by,
                },
                Thing::Tempo(tick) => Entry::Tempo { tick, by },
                Thing::Meter(bar) => Entry::Meter { bar, by },
            };
            serde_json::to_value(entry).ok()
        })
        .collect()
}

/// The book of `doc`, which has everything else of the file already.
pub(super) fn made_of(entries: Vec<serde_json::Value>, doc: &Doc) -> MadeBook {
    let marks = entries.into_iter().filter_map(|v| {
        let (thing, by) = match serde_json::from_value::<Entry>(v).ok()? {
            Entry::Clip { id, by } => (Thing::Clip(ClipId(id)), by),
            Entry::Lyric { tick, by } => {
                let line = doc.lyrics.iter().find(|l| l.tick == tick)?;
                (Thing::Lyric(line.id), by)
            }
            Entry::Lane { track, target, by } => {
                let home = match track {
                    Some(t) => LaneHome::Track(TrackId(t)),
                    None => LaneHome::Master,
                };
                let target = match target {
                    Target::Volume => AutoTarget::Volume,
                    Target::Pan => AutoTarget::Pan,
                    Target::Send(bus) => AutoTarget::Send(Bus::from_index(bus as usize)?),
                    Target::Mute => AutoTarget::Mute,
                    Target::Instrument(param) => AutoTarget::Instrument { param },
                    Target::Insert(insert, param) => AutoTarget::Insert {
                        insert: InsertId(insert),
                        param,
                    },
                };
                (Thing::Lane(home, target), by)
            }
            Entry::Volume { strip, by } => (Thing::Volume(strip_of(strip)?), by),
            Entry::Pan { strip, by } => (Thing::Pan(strip_of(strip)?), by),
            Entry::Send { track, bus, by } => (
                Thing::Send(TrackId(track), Bus::from_index(bus as usize)?),
                by,
            ),
            Entry::Instrument { track, by } => (Thing::Instrument(TrackId(track)), by),
            Entry::Effect { insert, by } => (Thing::Effect(InsertId(insert)), by),
            Entry::Param { insert, param, by } => {
                let id = InsertId(insert);
                let kind = inserts(doc).find(|i| i.id == id)?.kind()?;
                (Thing::Param(id, kind.param_index(&param)?), by)
            }
            Entry::Tempo { tick, by } => (Thing::Tempo(tick), by),
            Entry::Meter { bar, by } => (Thing::Meter(bar), by),
        };
        Some((thing, Made::from_number(by)?))
    });
    MadeBook::for_doc(doc, marks)
}
