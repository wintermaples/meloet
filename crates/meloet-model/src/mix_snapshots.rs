//! Round 14 M10: the mix of a song, apart from the song (docs/architecture.md 27-18; the table
//! of what a mix is: docs/spec/7-readings.md, A-33 M10).
//!
//! A [`Mix`] is what the strips were set to: the fader and the pan of every strip, the sends of
//! every track with where each is taken, and of every insert whether it is passed by and, for
//! an effect of meloet, its values. It names tracks, folders and inserts by id and returns by
//! letter. It is read off any `Doc` ([`Mix::of`]): the song's now, the `Doc` of a step of the
//! history, and a song keeps mixes under a name ([`MixSnapshot`]).
//!
//! [`mix_diff`] is the one place that says what a mix means for a song as it is now: the
//! changes that make the song sound with it. Hearing a mix lays those over the song's values
//! for the engine, and [`apply_mix`] writes the same changes into the song as one step, so what
//! is applied is what was heard.

use std::sync::Arc;

use crate::TrackId;
use crate::edit::{Edit, EditError};
use crate::effects::EffectKind;
use crate::folders::FolderId;
use crate::history::StepKind;
use crate::mixer::{Bus, Channel, Gain, Insert, InsertId, Pan, Sends, SendsPre, StripId};
use crate::song::Doc;

/// Snapshots one song holds at most.
pub const MAX_MIX_SNAPSHOTS: usize = 32;
/// A snapshot's name has at most this many characters.
pub const MAX_NAME_CHARS: usize = 64;

/// An insert as a mix has it.
#[derive(Debug, Clone, PartialEq)]
pub struct InsertMix {
    pub id: InsertId,
    /// `None` for a plugin: a mix has only its 「とばす」.
    pub kind: Option<EffectKind>,
    pub bypassed: bool,
    /// In the order of the effect's table; empty for a plugin.
    pub values: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StripMix {
    pub gain: Gain,
    pub pan: Pan,
    /// The inserts the strip had, first slot first.
    pub inserts: Vec<InsertMix>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackMix {
    pub id: TrackId,
    pub strip: StripMix,
    pub sends: Sends,
    pub pre: SendsPre,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mix {
    /// In order of id.
    pub tracks: Vec<TrackMix>,
    /// The returns the song had, A first.
    pub returns: Vec<(Bus, StripMix)>,
    /// In order of id.
    pub folders: Vec<(FolderId, StripMix)>,
    pub master: StripMix,
}

/// A mix kept in the song under a name.
#[derive(Debug, Clone, PartialEq)]
pub struct MixSnapshot {
    /// Not empty, no spaces around it, unique in the song.
    pub name: String,
    pub mix: Arc<Mix>,
}

fn strip_mix(channel: &Channel) -> StripMix {
    StripMix {
        gain: channel.gain,
        pan: channel.pan,
        inserts: (channel.inserts.iter().flatten())
            .map(|i| InsertMix {
                id: i.id,
                kind: i.kind(),
                bypassed: i.bypassed,
                values: i.values().to_vec(),
            })
            .collect(),
    }
}

impl Mix {
    /// The mix `doc` has.
    pub fn of(doc: &Doc) -> Mix {
        let mut tracks: Vec<TrackMix> = (doc.tracks.iter())
            .map(|t| TrackMix {
                id: t.id,
                strip: strip_mix(&t.channel),
                sends: t.sends,
                pre: t.sends_pre,
            })
            .collect();
        tracks.sort_unstable_by_key(|t| t.id);
        let mut folders: Vec<(FolderId, StripMix)> = (doc.folders.iter())
            .map(|f| (f.id, strip_mix(&f.channel)))
            .collect();
        folders.sort_unstable_by_key(|f| f.0);
        Mix {
            tracks,
            returns: (doc.returns.lettered())
                .map(|(bus, r)| (bus, strip_mix(&r.channel)))
                .collect(),
            folders,
            master: strip_mix(&doc.master),
        }
    }
}

/// One value of the song that a mix has otherwise. An insert is named by its id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MixChange {
    Gain(StripId, Gain),
    Pan(StripId, Pan),
    Send(TrackId, Bus, Gain),
    /// Whether the send is taken before the fader.
    SendPre(TrackId, Bus, bool),
    /// 「とばす」.
    Bypass(StripId, InsertId, bool),
    /// A parameter of an effect of meloet, inside its range.
    Param(StripId, InsertId, u32, f32),
}

impl MixChange {
    /// The strip it changes.
    pub fn strip(&self) -> StripId {
        match *self {
            MixChange::Gain(strip, _)
            | MixChange::Pan(strip, _)
            | MixChange::Bypass(strip, ..)
            | MixChange::Param(strip, ..) => strip,
            MixChange::Send(track, ..) | MixChange::SendPre(track, ..) => StripId::Track(track),
        }
    }
}

/// What a mix means for a song as it is now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MixDiff {
    /// What makes the song sound with the mix; none: it does already.
    pub changes: Vec<MixChange>,
    /// How many strips `changes` touch.
    pub strips: usize,
    /// Inserts of the song that the mix does not have: with the mix they are passed by.
    pub passed: usize,
    /// Inserts of the mix that the song does not have: they are not part of what is heard or
    /// applied.
    pub lost: usize,
}

/// The fader, the pan and the inserts of one strip. `baked`: a frozen track, whose inserts
/// stay as they are (their sound is in the baked sound, and changing them is refused).
fn strip_diff(strip: StripId, channel: &Channel, mix: &StripMix, baked: bool, diff: &mut MixDiff) {
    if channel.gain != mix.gain {
        diff.changes.push(MixChange::Gain(strip, mix.gain));
    }
    if channel.pan != mix.pan {
        diff.changes.push(MixChange::Pan(strip, mix.pan));
    }
    if baked {
        return;
    }
    for insert in channel.inserts.iter().flatten() {
        let Some(then) = mix.inserts.iter().find(|m| m.id == insert.id) else {
            diff.passed += 1;
            if !insert.bypassed {
                diff.changes.push(MixChange::Bypass(strip, insert.id, true));
            }
            continue;
        };
        if then.bypassed != insert.bypassed {
            diff.changes
                .push(MixChange::Bypass(strip, insert.id, then.bypassed));
        }
        let Some(kind) = insert.kind().filter(|k| then.kind == Some(*k)) else {
            continue;
        };
        for (param, (now, value)) in insert.values().iter().zip(&then.values).enumerate() {
            let param = param as u32;
            if let Some(value) = kind.clamp(param, *value).filter(|v| v != now) {
                diff.changes
                    .push(MixChange::Param(strip, insert.id, param, value));
            }
        }
    }
    let here = |id: InsertId| channel.inserts.iter().flatten().any(|i| i.id == id);
    diff.lost += mix.inserts.iter().filter(|m| !here(m.id)).count();
}

/// The changes that make `doc` sound with `mix`; with `only`, those of that strip.
///
/// A strip the mix does not name (a track added since) stays as it is, and so does what the
/// song does not have any more (a track, a return, an insert of the mix). On a strip the mix
/// names, an insert the mix does not have is passed by. A send goes to every return the song
/// has, with the level the mix has for that letter (−∞ when the mix had no such return).
pub fn mix_diff(doc: &Doc, mix: &Mix, only: Option<StripId>) -> MixDiff {
    let mut diff = MixDiff::default();
    let wanted = |strip: StripId| only.is_none_or(|o| o == strip);
    for then in &mix.tracks {
        let strip = StripId::Track(then.id);
        let Some(track) = doc.track(then.id).filter(|_| wanted(strip)) else {
            continue;
        };
        let baked = doc.is_frozen(then.id);
        strip_diff(strip, &track.channel, &then.strip, baked, &mut diff);
        for bus in Bus::ALL.into_iter().filter(|b| doc.returns.has(*b)) {
            let at = bus.index();
            if track.sends[at] != then.sends[at] {
                diff.changes
                    .push(MixChange::Send(then.id, bus, then.sends[at]));
            }
            if track.sends_pre[at] != then.pre[at] {
                diff.changes
                    .push(MixChange::SendPre(then.id, bus, then.pre[at]));
            }
        }
    }
    for (id, then) in &mix.folders {
        let strip = StripId::Folder(*id);
        if let Some(folder) = doc.folder(*id).filter(|_| wanted(strip)) {
            strip_diff(strip, &folder.channel, then, false, &mut diff);
        }
    }
    for (bus, then) in &mix.returns {
        let strip = StripId::Return(*bus);
        if let Some(ret) = doc.returns.get(*bus).filter(|_| wanted(strip)) {
            strip_diff(strip, &ret.channel, then, false, &mut diff);
        }
    }
    if wanted(StripId::Master) {
        strip_diff(StripId::Master, &doc.master, &mix.master, false, &mut diff);
    }
    let mut strips: Vec<StripId> = diff.changes.iter().map(MixChange::strip).collect();
    strips.sort_unstable();
    strips.dedup();
    diff.strips = strips.len();
    diff
}

fn channel_mut(doc: &mut Doc, strip: StripId) -> Option<&mut Channel> {
    match strip {
        StripId::Track(id) => {
            let track = doc.tracks.iter_mut().find(|t| t.id == id)?;
            Some(&mut Arc::make_mut(track).channel)
        }
        StripId::Return(bus) => Some(&mut Arc::make_mut(doc.returns.get_mut(bus)?).channel),
        StripId::Master => Some(Arc::make_mut(&mut doc.master)),
        StripId::Folder(id) => {
            let folder = doc.folders.iter_mut().find(|f| f.id == id)?;
            Some(&mut Arc::make_mut(folder).channel)
        }
    }
}

/// Writes `change` into `doc`. What it names is there: it comes from [`mix_diff`] of `doc`.
fn write(doc: &mut Doc, change: MixChange) {
    fn insert_mut(doc: &mut Doc, strip: StripId, id: InsertId) -> Option<&mut Insert> {
        let mut slots = channel_mut(doc, strip)?.inserts.iter_mut().flatten();
        slots.find(|i| i.id == id)
    }
    match change {
        MixChange::Gain(strip, gain) => {
            if let Some(channel) = channel_mut(doc, strip) {
                channel.gain = gain;
            }
        }
        MixChange::Pan(strip, pan) => {
            if let Some(channel) = channel_mut(doc, strip) {
                channel.pan = pan;
            }
        }
        MixChange::Send(track, bus, gain) => {
            if let Some(track) = doc.tracks.iter_mut().find(|t| t.id == track) {
                Arc::make_mut(track).sends[bus.index()] = gain;
            }
        }
        MixChange::SendPre(track, bus, pre) => {
            if let Some(track) = doc.tracks.iter_mut().find(|t| t.id == track) {
                Arc::make_mut(track).sends_pre[bus.index()] = pre;
            }
        }
        MixChange::Bypass(strip, id, bypassed) => {
            if let Some(insert) = insert_mut(doc, strip, id) {
                insert.bypassed = bypassed;
            }
        }
        MixChange::Param(strip, id, param, value) => {
            if let Some(insert) = insert_mut(doc, strip, id) {
                insert.set(param, value);
            }
        }
    }
}

/// 「この時のミックスにする」: the song gets every change of [`mix_diff`], as one step.
/// `snapshot`: the mix is the song's snapshot at that index, for the step's row.
/// `Unchanged` when the song sounds with the mix already.
pub fn apply_mix(
    doc: &Doc,
    mix: &Mix,
    only: Option<StripId>,
    snapshot: Option<usize>,
) -> Result<Edit, EditError> {
    let diff = mix_diff(doc, mix, only);
    if diff.changes.is_empty() {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    for change in diff.changes {
        write(&mut new, change);
    }
    Ok(Edit {
        doc: new,
        step: StepKind::ApplyMix {
            snapshot,
            strip: only,
        },
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixSnapshotError {
    NoSuchSnapshot,
    /// A snapshot of that name is there, and it was not to be written over.
    Taken,
    /// The song has [`MAX_MIX_SNAPSHOTS`] snapshots.
    TooMany,
    /// No name: empty, longer than [`MAX_NAME_CHARS`], or with a control character.
    BadName,
    /// The snapshot would be as it is.
    Unchanged,
}

impl Doc {
    pub fn mix_snapshot(&self, name: &str) -> Option<&MixSnapshot> {
        self.mix_snapshots.iter().find(|s| s.name == name.trim())
    }
}

fn index_of(doc: &Doc, name: &str) -> Option<usize> {
    doc.mix_snapshots.iter().position(|s| s.name == name.trim())
}

/// `name` as a snapshot keeps it: without the spaces at its ends.
fn name_of(name: &str) -> Result<&str, MixSnapshotError> {
    let name = name.trim();
    let count = name.chars().count();
    if count == 0 || count > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(MixSnapshotError::BadName);
    }
    Ok(name)
}

fn with_snapshots(doc: &Doc, snapshots: Vec<MixSnapshot>, step: StepKind) -> Edit {
    Edit {
        doc: Doc {
            mix_snapshots: Arc::new(snapshots),
            ..doc.clone()
        },
        step,
    }
}

/// Keeps the mix of `doc` as the snapshot `name`. A snapshot of that name is written over
/// only with `overwrite`, in its place; a new one goes last.
pub fn save_mix_snapshot(doc: &Doc, name: &str, overwrite: bool) -> Result<Edit, MixSnapshotError> {
    let name = name_of(name)?;
    let snapshot = MixSnapshot {
        name: name.to_owned(),
        mix: Arc::new(Mix::of(doc)),
    };
    let mut all = Vec::clone(&doc.mix_snapshots);
    let index = match index_of(doc, name) {
        Some(_) if !overwrite => return Err(MixSnapshotError::Taken),
        Some(i) if all[i] == snapshot => return Err(MixSnapshotError::Unchanged),
        Some(i) => {
            all[i] = snapshot;
            i
        }
        None if all.len() >= MAX_MIX_SNAPSHOTS => return Err(MixSnapshotError::TooMany),
        None => {
            all.push(snapshot);
            all.len() - 1
        }
    };
    Ok(with_snapshots(
        doc,
        all,
        StepKind::SaveMixSnapshot { index },
    ))
}

pub fn delete_mix_snapshot(doc: &Doc, name: &str) -> Result<Edit, MixSnapshotError> {
    let index = index_of(doc, name).ok_or(MixSnapshotError::NoSuchSnapshot)?;
    let mut all = Vec::clone(&doc.mix_snapshots);
    all.remove(index);
    Ok(with_snapshots(
        doc,
        all,
        StepKind::DeleteMixSnapshot { index },
    ))
}

/// Gives the snapshot `name` the name `to`, in its place. The name of another snapshot is
/// taken.
pub fn rename_mix_snapshot(doc: &Doc, name: &str, to: &str) -> Result<Edit, MixSnapshotError> {
    let index = index_of(doc, name).ok_or(MixSnapshotError::NoSuchSnapshot)?;
    let to = name_of(to)?;
    match index_of(doc, to) {
        Some(i) if i == index => return Err(MixSnapshotError::Unchanged),
        Some(_) => return Err(MixSnapshotError::Taken),
        None => {}
    }
    let mut all = Vec::clone(&doc.mix_snapshots);
    all[index].name = to.to_owned();
    Ok(with_snapshots(
        doc,
        all,
        StepKind::RenameMixSnapshot { index },
    ))
}

#[cfg(test)]
mod tests;
