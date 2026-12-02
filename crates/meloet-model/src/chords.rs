//! The 「コード」 lane (round 14, E7): chord names at ticks, the key changes of the song, and
//! the tracks that follow the chords (「コードについて行く」). A chord lasts until the next one;
//! the last one until the song's end, at least to the end of its own bar ([`last_chord_end`]).
//! A key lasts from its change until the next one. A tick has one chord and one key change at
//! most. Each change is one step.
//!
//! What other parts read the song's chords by: [`chord_at`], [`chords_in`], [`chord_spans`]
//! and [`key_at`].

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::TrackId;
use crate::edit::{Edit, EditError, Ids, MAX_TICK, track_index};
use crate::history::StepKind;
use crate::instrument::InstrumentGroup;
use crate::roll::ScaleMode;
use crate::sections::song_end;
use crate::song::Doc;
use crate::tempo_map::TempoMap;

mod follow;
pub(crate) mod read;

pub use follow::{FOLLOW_EARLY, followed_key};
pub use read::read_chords;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordQuality {
    Major,
    Minor,
    Dim,
    Aug,
    Sus2,
    Sus4,
    Seventh,
    MajorSeventh,
    MinorSeventh,
    /// m7(♭5).
    HalfDim,
    DimSeventh,
    Add9,
}

impl ChordQuality {
    /// In the order of the lists; also the order that wins a tie when chords are read.
    pub const ALL: [ChordQuality; 12] = [
        ChordQuality::Major,
        ChordQuality::Minor,
        ChordQuality::Seventh,
        ChordQuality::MajorSeventh,
        ChordQuality::MinorSeventh,
        ChordQuality::Sus4,
        ChordQuality::Sus2,
        ChordQuality::Dim,
        ChordQuality::Aug,
        ChordQuality::HalfDim,
        ChordQuality::DimSeventh,
        ChordQuality::Add9,
    ];

    /// Semitones above the root, by role: the root, the third (the 2nd or the 4th of a sus
    /// chord), the fifth, the seventh. Add9's ninth (14) comes last and has no role.
    pub fn tones(self) -> &'static [u8] {
        match self {
            ChordQuality::Major => &[0, 4, 7],
            ChordQuality::Minor => &[0, 3, 7],
            ChordQuality::Dim => &[0, 3, 6],
            ChordQuality::Aug => &[0, 4, 8],
            ChordQuality::Sus2 => &[0, 2, 7],
            ChordQuality::Sus4 => &[0, 5, 7],
            ChordQuality::Seventh => &[0, 4, 7, 10],
            ChordQuality::MajorSeventh => &[0, 4, 7, 11],
            ChordQuality::MinorSeventh => &[0, 3, 7, 10],
            ChordQuality::HalfDim => &[0, 3, 6, 10],
            ChordQuality::DimSeventh => &[0, 3, 6, 9],
            ChordQuality::Add9 => &[0, 4, 7, 14],
        }
    }

    /// The tones that have a role: [`ChordQuality::tones`] without add9's ninth.
    pub fn roles(self) -> &'static [u8] {
        match self {
            ChordQuality::Add9 => &[0, 4, 7],
            q => q.tones(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    /// 0..=11 is C..B.
    root: u8,
    pub quality: ChordQuality,
}

impl Chord {
    pub fn new(root: u8, quality: ChordQuality) -> Option<Chord> {
        (root < 12).then_some(Chord { root, quality })
    }

    pub fn root(self) -> u8 {
        self.root
    }

    /// The pitch classes (0 is C), in the order of [`ChordQuality::tones`].
    pub fn pitch_classes(self) -> impl Iterator<Item = u8> {
        (self.quality.tones().iter()).map(move |t| (self.root + t) % 12)
    }

    /// The pitch class of `key` is one of the chord's.
    pub fn has(self, key: u8) -> bool {
        self.pitch_classes().any(|pc| pc == key % 12)
    }

    /// The role of the pitch class of `key` (0 the root, 1 the third, …), when it has one.
    pub fn role_of(self, key: u8) -> Option<usize> {
        (self.quality.roles().iter()).position(|t| (self.root + t) % 12 == key % 12)
    }
}

/// The key of the song from a key change on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SongKey {
    /// 0..=11 is C..B.
    root: u8,
    pub mode: ScaleMode,
}

impl SongKey {
    pub fn new(root: u8, mode: ScaleMode) -> Option<SongKey> {
        (root < 12).then_some(SongKey { root, mode })
    }

    pub fn root(self) -> u8 {
        self.root
    }

    pub fn contains(self, key: u8) -> bool {
        let step = (key % 12 + 12 - self.root) % 12;
        self.mode.steps().contains(&step)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChordId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyChangeId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordMark {
    pub id: ChordId,
    pub tick: u64,
    pub chord: Chord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyChange {
    pub id: KeyChangeId,
    pub tick: u64,
    pub key: SongKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChordLane {
    /// In the order of tick, one at a tick at most.
    pub chords: Vec<ChordMark>,
    /// In the order of tick, one at a tick at most.
    pub keys: Vec<KeyChange>,
    /// The tracks set to 「コードについて行く」. A track deleted stays here, so that undo
    /// brings the track back with it; an id the song does not have does nothing.
    pub followers: BTreeSet<TrackId>,
}

impl ChordLane {
    pub fn is_empty(&self) -> bool {
        self.chords.is_empty() && self.keys.is_empty() && self.followers.is_empty()
    }
}

/// A chord and where it sounds: from `tick` up to `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordSpan {
    pub id: ChordId,
    pub tick: u64,
    pub end: u64,
    pub chord: Chord,
}

impl Doc {
    pub fn chord_mark(&self, id: ChordId) -> Option<&ChordMark> {
        self.chords.chords.iter().find(|c| c.id == id)
    }

    pub fn key_change(&self, id: KeyChangeId) -> Option<&KeyChange> {
        self.chords.keys.iter().find(|k| k.id == id)
    }
}

/// Where the last chord, at `tick`, stops: the song's end (the head of the bar where the last
/// clip ends), at least the end of the bar it is in.
pub fn last_chord_end(doc: &Doc, map: &TempoMap, tick: u64) -> u64 {
    let own = map.bar_at_or_after(tick.saturating_add(1).min(MAX_TICK));
    song_end(doc, map).max(own)
}

fn span_of(doc: &Doc, map: &TempoMap, i: usize) -> ChordSpan {
    let chords = &doc.chords.chords;
    let c = chords[i];
    let end = match chords.get(i + 1) {
        Some(next) => next.tick,
        None => last_chord_end(doc, map, c.tick),
    };
    ChordSpan {
        id: c.id,
        tick: c.tick,
        end,
        chord: c.chord,
    }
}

/// Every chord with where it sounds, in the order of tick.
pub fn chord_spans(doc: &Doc, map: &TempoMap) -> Vec<ChordSpan> {
    (0..doc.chords.chords.len())
        .map(|i| span_of(doc, map, i))
        .collect()
}

/// The chord sounding at `tick`; `None` before the first chord and after the last one ends.
pub fn chord_at(doc: &Doc, map: &TempoMap, tick: u64) -> Option<ChordSpan> {
    let n = (doc.chords.chords).partition_point(|c| c.tick <= tick);
    let span = span_of(doc, map, n.checked_sub(1)?);
    (tick < span.end).then_some(span)
}

/// The chords that sound somewhere in `from..to`, in the order of tick.
pub fn chords_in(doc: &Doc, map: &TempoMap, from: u64, to: u64) -> Vec<ChordSpan> {
    let chords = &doc.chords.chords;
    let first = chords.partition_point(|c| c.tick <= from).saturating_sub(1);
    (first..chords.len())
        .take_while(|&i| chords[i].tick < to)
        .map(|i| span_of(doc, map, i))
        .filter(|s| s.end > from && s.tick < to)
        .collect()
}

/// The key at `tick`: that of the last key change at `tick` or before it.
pub fn key_at(doc: &Doc, tick: u64) -> Option<SongKey> {
    let keys = &doc.chords.keys;
    let n = keys.partition_point(|k| k.tick <= tick);
    n.checked_sub(1).map(|i| keys[i].key)
}

fn lane_doc(doc: &Doc, mut lane: ChordLane) -> Doc {
    lane.chords.sort_by_key(|c| c.tick);
    lane.keys.sort_by_key(|k| k.tick);
    debug_assert!(lane.chords.windows(2).all(|w| w[0].tick < w[1].tick));
    debug_assert!(lane.keys.windows(2).all(|w| w[0].tick < w[1].tick));
    Doc {
        chords: Arc::new(lane),
        ..doc.clone()
    }
}

fn with_lane(doc: &Doc, lane: ChordLane, step: StepKind) -> Edit {
    Edit {
        doc: lane_doc(doc, lane),
        step,
    }
}

fn chord_index(doc: &Doc, id: ChordId) -> Result<usize, EditError> {
    (doc.chords.chords.iter())
        .position(|c| c.id == id)
        .ok_or(EditError::NoSuchPoint)
}

fn key_index(doc: &Doc, id: KeyChangeId) -> Result<usize, EditError> {
    (doc.chords.keys.iter())
        .position(|k| k.id == id)
        .ok_or(EditError::NoSuchPoint)
}

/// The edit of the lane, with the following tracks' notes moved to the new chords
/// ([`follow::follow`]). `key`: the key where the lane has no key change before a note.
fn followed(
    doc: &Doc,
    lane: ChordLane,
    step: StepKind,
    key: Option<SongKey>,
) -> Result<Edit, EditError> {
    let edit = with_lane(doc, lane, step);
    let moved = follow::follow(doc, edit.doc, key, edit.step)?;
    Ok(Edit {
        doc: moved,
        step: edit.step,
    })
}

/// A new chord at `tick`. `Unchanged` for a tick that has one. The following tracks stay as
/// they are: writing a chord names what is there. Returns the edit and the chord's id.
pub fn add_chord(doc: &Doc, tick: u64, chord: Chord) -> Result<(Edit, ChordId), EditError> {
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    if doc.chords.chords.iter().any(|c| c.tick == tick) {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = ChordId(ids.next()?);
    let mut lane = ChordLane::clone(&doc.chords);
    lane.chords.push(ChordMark { id, tick, chord });
    let mut edit = with_lane(doc, lane, StepKind::WriteChord { chord: id });
    edit.doc.next_id = ids.0;
    Ok((edit, id))
}

/// Another chord in place of the chord `id`; the following tracks' notes under it move.
/// `key`: as [`followed`].
pub fn set_chord(
    doc: &Doc,
    id: ChordId,
    chord: Chord,
    key: Option<SongKey>,
) -> Result<Edit, EditError> {
    let i = chord_index(doc, id)?;
    if doc.chords.chords[i].chord == chord {
        return Err(EditError::Unchanged);
    }
    let mut lane = ChordLane::clone(&doc.chords);
    lane.chords[i].chord = chord;
    followed(doc, lane, StepKind::ChangeChord { chord: id }, key)
}

/// A chord that was at `tick` is gone; the `Doc` before the step has it. The following
/// tracks' notes whose chord changed move.
pub fn move_chord(
    doc: &Doc,
    id: ChordId,
    tick: u64,
    key: Option<SongKey>,
) -> Result<Edit, EditError> {
    let i = chord_index(doc, id)?;
    if doc.chords.chords[i].tick == tick {
        return Err(EditError::Unchanged);
    }
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    let mut lane = ChordLane::clone(&doc.chords);
    lane.chords[i].tick = tick;
    lane.chords.retain(|c| c.id == id || c.tick != tick);
    followed(doc, lane, StepKind::MoveChord { chord: id }, key)
}

/// The following tracks' notes under it move to the chord before (none move where no chord
/// is left).
pub fn delete_chord(doc: &Doc, id: ChordId, key: Option<SongKey>) -> Result<Edit, EditError> {
    let i = chord_index(doc, id)?;
    let mut lane = ChordLane::clone(&doc.chords);
    lane.chords.remove(i);
    followed(doc, lane, StepKind::DeleteChord { chord: id }, key)
}

/// The chords from `from` up to `to` replaced by `chords` (ticks in that range, one at a
/// tick); a chord the same as the one sounding before it is left out. Only the lane changes;
/// ids from `next_id`. Returns the new `Doc` and how many chords went in.
pub fn place_chords(
    doc: &Doc,
    from: u64,
    to: u64,
    chords: &[(u64, Chord)],
) -> Result<(Doc, usize), EditError> {
    let map = TempoMap::new(&doc.timeline);
    let mut given: Vec<(u64, Chord)> = (chords.iter().copied())
        .filter(|&(tick, _)| tick >= from && tick < to && tick <= MAX_TICK)
        .collect();
    given.sort_by_key(|&(tick, _)| tick);
    given.dedup_by_key(|&mut (tick, _)| tick);
    let mut before = from
        .checked_sub(1)
        .and_then(|t| chord_at(doc, &map, t))
        .map(|s| s.chord);
    let mut ids = Ids(doc.next_id);
    let mut lane = ChordLane::clone(&doc.chords);
    lane.chords.retain(|c| c.tick < from || c.tick >= to);
    let mut count = 0;
    for (tick, chord) in given {
        if before == Some(chord) {
            continue;
        }
        before = Some(chord);
        lane.chords.push(ChordMark {
            id: ChordId(ids.next()?),
            tick,
            chord,
        });
        count += 1;
    }
    let mut new = lane_doc(doc, lane);
    new.next_id = ids.0;
    Ok((new, count))
}

/// A key change at `tick`. `Unchanged` for a tick that has one. Returns the edit and its id.
pub fn add_key_change(
    doc: &Doc,
    tick: u64,
    key: SongKey,
) -> Result<(Edit, KeyChangeId), EditError> {
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    if doc.chords.keys.iter().any(|k| k.tick == tick) {
        return Err(EditError::Unchanged);
    }
    let mut ids = Ids(doc.next_id);
    let id = KeyChangeId(ids.next()?);
    let mut lane = ChordLane::clone(&doc.chords);
    lane.keys.push(KeyChange { id, tick, key });
    let mut edit = with_lane(doc, lane, StepKind::WriteKeyChange { key: id });
    edit.doc.next_id = ids.0;
    Ok((edit, id))
}

pub fn set_key_change(doc: &Doc, id: KeyChangeId, key: SongKey) -> Result<Edit, EditError> {
    let i = key_index(doc, id)?;
    if doc.chords.keys[i].key == key {
        return Err(EditError::Unchanged);
    }
    let mut lane = ChordLane::clone(&doc.chords);
    lane.keys[i].key = key;
    Ok(with_lane(doc, lane, StepKind::ChangeKeyChange { key: id }))
}

/// A key change that was at `tick` is gone; the `Doc` before the step has it.
pub fn move_key_change(doc: &Doc, id: KeyChangeId, tick: u64) -> Result<Edit, EditError> {
    let i = key_index(doc, id)?;
    if doc.chords.keys[i].tick == tick {
        return Err(EditError::Unchanged);
    }
    if tick > MAX_TICK {
        return Err(EditError::OffTheSong);
    }
    let mut lane = ChordLane::clone(&doc.chords);
    lane.keys[i].tick = tick;
    lane.keys.retain(|k| k.id == id || k.tick != tick);
    Ok(with_lane(doc, lane, StepKind::MoveKeyChange { key: id }))
}

pub fn delete_key_change(doc: &Doc, id: KeyChangeId) -> Result<Edit, EditError> {
    let i = key_index(doc, id)?;
    let mut lane = ChordLane::clone(&doc.chords);
    lane.keys.remove(i);
    Ok(with_lane(doc, lane, StepKind::DeleteKeyChange { key: id }))
}

/// A track can follow the chords: a keys track whose sound is not drums.
pub fn can_follow(doc: &Doc, track: TrackId) -> bool {
    doc.track(track)
        .is_some_and(|t| !t.kind.is_vocal() && t.instrument.group() != InstrumentGroup::Drums)
}

/// 「コードについて行く」 on or off for `track`. `NotKeys` for a track that can not follow
/// ([`can_follow`]); turning it off is always possible.
pub fn set_follow(doc: &Doc, track: TrackId, on: bool) -> Result<Edit, EditError> {
    track_index(doc, track)?;
    if doc.chords.followers.contains(&track) == on {
        return Err(EditError::Unchanged);
    }
    if on && !can_follow(doc, track) {
        return Err(EditError::NotKeys);
    }
    let mut lane = ChordLane::clone(&doc.chords);
    if on {
        lane.followers.insert(track);
    } else {
        lane.followers.remove(&track);
    }
    Ok(with_lane(doc, lane, StepKind::FollowChords { track, on }))
}

#[cfg(test)]
mod tests;
