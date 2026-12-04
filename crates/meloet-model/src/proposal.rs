//! (docs/architecture.md 27-38): a proposal is another `Doc` made from the song
//! (`to`, made from `base`), and the person takes parts of it. This module says what the
//! parts are ([`parts`]), and what the song is with some of them taken ([`take`]); taking is
//! one step ([`accept`]).
//!
//! A part is one kind of thing of one strip or of the song. Each field of a `Doc` and of a
//! `Track` belongs to exactly one part, so the song with every part taken is `to` and with
//! none is `base`; a field this module does not name is in the part `Rest` of its track or
//! `Other` of the song, which so hold whatever is added to the shapes later.
//!
//! Who made what (`crate::made`) is no part: a mark goes with the part that holds what it
//! marks ([`marks`]), and two songs that differ in marks alone are the same song here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::automation::{AutoTarget, LaneHome};
use crate::edit::{Edit, EditError};
use crate::history::StepKind;
use crate::instrument::InstrumentRef;
use crate::made::{Made, MadeBook, Thing};
use crate::mixer::{Bus, InsertId, Inserts, StripId};
use crate::song::{Clip, Doc, Track};
use crate::{AudioSource, ClipId, Lane, TrackId};

/// What a part belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartOf {
    Track(TrackId),
    Return(Bus),
    Master,
    Song,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartKind {
    /// The clips of a keys track, with their notes and takes.
    Notes,
    /// The clips of a vocal track.
    Clips,
    /// The fader and the pan; of a track also the sends, where they are taken, the mute and
    /// where its sound goes; of a return also the mute.
    Mix,
    /// The inserts; of a track also 「声の音」, whose effects they hold.
    Effects,
    /// The automation lanes.
    Automation,
    /// The instrument of a track, with its knobs and its arpeggio.
    Sound,
    /// The name and the color of a track.
    Name,
    /// What else a track has.
    Rest,
    /// A track only the proposal has.
    NewTrack,
    /// A track the proposal does not have.
    RemovedTrack,
    /// The tempo and the meter.
    Tempo,
    Markers,
    /// What else the song has: the order of the tracks, the folders, the loop's range, and so on.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartKey {
    pub of: PartOf,
    pub kind: PartKind,
}

impl PartKey {
    pub fn new(of: PartOf, kind: PartKind) -> PartKey {
        PartKey { of, kind }
    }
}

/// One part two `Doc`s differ in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub key: PartKey,
    /// The track's name as the proposal has it (as the song has it for a track taken out);
    /// empty for what is not a track.
    pub name: String,
    /// How many things the proposal has more, has not, and has in another form: notes of a
    /// keys track (never `changed`), clips of a vocal track, inserts, lanes, markers; for
    /// `Mix`, `changed` counts the values. 0 where nothing is counted.
    pub added: u32,
    pub removed: u32,
    pub changed: u32,
    /// The parts that are taken with this one: a clip moved between two tracks is in both.
    pub needs: Vec<PartKey>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The fields of a track by part: `from`'s go into `into`.
fn put_track_part(into: &mut Track, from: &Track, kind: PartKind) {
    match kind {
        PartKind::Notes | PartKind::Clips => into.clips.clone_from(&from.clips),
        PartKind::Mix => {
            into.channel.gain = from.channel.gain;
            into.channel.pan = from.channel.pan;
            into.sends = from.sends;
            into.sends_pre = from.sends_pre;
            into.muted = from.muted;
            into.output = from.output;
        }
        PartKind::Effects => {
            into.channel.inserts.clone_from(&from.channel.inserts);
            into.voice.clone_from(&from.voice);
        }
        PartKind::Automation => into.automation.clone_from(&from.automation),
        PartKind::Sound => {
            into.instrument.clone_from(&from.instrument);
            into.knobs.clone_from(&from.knobs);
            into.arp.clone_from(&from.arp);
        }
        PartKind::Name => {
            into.name.clone_from(&from.name);
            into.color = from.color;
        }
        _ => {}
    }
}

fn clips_kind(track: &Track) -> PartKind {
    if track.kind.is_vocal() {
        PartKind::Clips
    } else {
        PartKind::Notes
    }
}

fn track_kinds(track: &Track) -> [PartKind; 6] {
    [
        clips_kind(track),
        PartKind::Mix,
        PartKind::Effects,
        PartKind::Automation,
        PartKind::Sound,
        PartKind::Name,
    ]
}

/// A track both have, with the parts `picked` says from `to` and the others from `base`.
fn merged_track(
    base: &Arc<Track>,
    to: &Arc<Track>,
    picked: &dyn Fn(PartKind) -> bool,
) -> Arc<Track> {
    if Arc::ptr_eq(base, to) {
        return base.clone();
    }
    let kinds = track_kinds(base);
    let rest = picked(PartKind::Rest);
    let (from, other) = if rest { (to, base) } else { (base, to) };
    // What `from` has stays; the named parts that are to be the other's are written over it.
    let writes: Vec<PartKind> = (kinds.into_iter()).filter(|&k| picked(k) != rest).collect();
    let mut track = Track::clone(from);
    for &kind in &writes {
        put_track_part(&mut track, other, kind);
    }
    // The same `Arc` where nothing differs: what tells the engine compares by pointer.
    if track == **base {
        base.clone()
    } else if track == **to {
        to.clone()
    } else {
        Arc::new(track)
    }
}

fn put_channel_mix(into: &mut crate::mixer::Channel, from: &crate::mixer::Channel) {
    into.gain = from.gain;
    into.pan = from.pan;
}

/// Sources of both, in the order of id; one both have is `to`'s.
fn audio_of_both(base: &Doc, to: &Doc) -> Arc<Vec<Arc<AudioSource>>> {
    if base.audio == to.audio {
        return base.audio.clone();
    }
    let mut all: BTreeMap<u32, Arc<AudioSource>> = BTreeMap::new();
    for source in base.audio.iter().chain(to.audio.iter()) {
        all.insert(source.id.0, source.clone());
    }
    if all.len() == to.audio.len() {
        return to.audio.clone();
    }
    Arc::new(all.into_values().collect())
}

/// The marks of `doc`, a mix of the two: the mark of a thing is that of the side the part
/// holding the thing in `doc` came from. The notes carry theirs in the clips.
fn marks(base: &Doc, to: &Doc, doc: &Doc, picked: &dyn Fn(PartKey) -> bool) -> Arc<MadeBook> {
    if base.made == to.made {
        return base.made.clone();
    }
    let mut clip_home: BTreeMap<ClipId, TrackId> = BTreeMap::new();
    let mut insert_home: BTreeMap<InsertId, StripId> = BTreeMap::new();
    let mut inserts = |strip: StripId, inserts: &Inserts| {
        insert_home.extend(inserts.iter().flatten().map(|i| (i.id, strip)));
    };
    for t in &doc.tracks {
        clip_home.extend(t.clips.iter().map(|c| (c.id, t.id)));
        inserts(StripId::Track(t.id), &t.channel.inserts);
    }
    inserts(StripId::Master, &doc.master.inserts);
    for (bus, ret) in doc.returns.lettered() {
        inserts(StripId::Return(bus), &ret.channel.inserts);
    }
    for f in &doc.folders {
        inserts(StripId::Folder(f.id), &f.channel.inserts);
    }

    let other = picked(PartKey::new(PartOf::Song, PartKind::Other));
    // Whether a thing of a track in `doc` is the proposal's.
    let of_track = |id: TrackId, kind: Option<PartKind>| match (base.track(id), to.track(id)) {
        (Some(b), Some(_)) => picked(PartKey::new(
            PartOf::Track(id),
            kind.unwrap_or_else(|| clips_kind(b)),
        )),
        (None, Some(_)) => true,
        _ => false,
    };
    let of_strip = |strip: StripId, kind: PartKind| match strip {
        StripId::Track(id) => of_track(id, Some(kind)),
        StripId::Master => picked(PartKey::new(PartOf::Master, kind)),
        StripId::Return(bus) if base.returns.has(bus) && to.returns.has(bus) => {
            picked(PartKey::new(PartOf::Return(bus), kind))
        }
        StripId::Return(_) | StripId::Folder(_) => other,
    };
    // `None`: `doc` does not have the thing.
    let of_to = |thing: Thing| -> Option<bool> {
        Some(match thing {
            Thing::Clip(clip) => of_track(*clip_home.get(&clip)?, None),
            Thing::Lyric(_) => other,
            Thing::Lane(LaneHome::Track(id), _) => of_track(id, Some(PartKind::Automation)),
            Thing::Lane(LaneHome::Master, _) => {
                picked(PartKey::new(PartOf::Master, PartKind::Automation))
            }
            Thing::Volume(strip) | Thing::Pan(strip) => of_strip(strip, PartKind::Mix),
            Thing::Send(id, _) => of_track(id, Some(PartKind::Mix)),
            Thing::Instrument(id) => of_track(id, Some(PartKind::Sound)),
            Thing::Effect(insert) | Thing::Param(insert, _) => {
                of_strip(*insert_home.get(&insert)?, PartKind::Effects)
            }
            Thing::Tempo(_) | Thing::Meter(_) => {
                picked(PartKey::new(PartOf::Song, PartKind::Tempo))
            }
        })
    };
    let from = |side: &Doc, is_to: bool| -> Vec<(Thing, Made)> {
        (side.made.iter())
            .filter(|(thing, _)| of_to(*thing) == Some(is_to))
            .collect()
    };
    let all = from(base, false).into_iter().chain(from(to, true));
    let book = MadeBook::for_doc(doc, all);
    if book == *base.made {
        base.made.clone()
    } else if book == *to.made {
        to.made.clone()
    } else {
        Arc::new(book)
    }
}

/// Whether lanes of the parameters of one are lanes of the other's, as
/// `edit::with_instrument` has it: the same plugin, or the same sound of meloet.
fn same_sound(a: &InstrumentRef, b: &InstrumentRef) -> bool {
    match (a, b) {
        (InstrumentRef::Plugin(a), InstrumentRef::Plugin(b)) => a.key == b.key,
        _ => a == b,
    }
}

fn of_sound(lane: &Arc<Lane>) -> bool {
    matches!(lane.target, AutoTarget::Instrument { .. })
}

/// What depends on a thing this mix of the two does not have goes with it, as in the step
/// of the person that takes the thing away: the lanes of a sound's parameters when the
/// track's sound is another one than the sound its lanes came with, the lanes of an insert
/// the track does not hold, and the sends (with their lanes) to a return the song does not
/// have, which are −∞. A track with none of these keeps its `Arc`.
fn mend(doc: &mut Doc, base: &Doc, to: &Doc, picked: &dyn Fn(PartKey) -> bool) {
    let gone: Vec<Bus> = (Bus::ALL.into_iter())
        .filter(|bus| !doc.returns.has(*bus))
        .collect();
    for slot in &mut doc.tracks {
        let id = slot.id;
        let sides = (base.track(id), to.track(id));
        let other_sound = match sides {
            (Some(b), Some(p)) => {
                let of_to = |kind| picked(PartKey::new(PartOf::Track(id), kind));
                of_to(PartKind::Sound) != of_to(PartKind::Automation)
                    && !same_sound(&b.instrument, &p.instrument)
            }
            _ => false,
        };
        let was = slot.clone();
        let lost = |l: &Arc<Lane>| (other_sound && of_sound(l)) || !was.has_target(l.target);
        if was.automation.iter().any(lost) {
            Arc::make_mut(slot).automation.retain(|l| !lost(l));
        }
        for &bus in &gone {
            crate::mixer::forget_send(slot, bus);
        }
        if !Arc::ptr_eq(&was, slot)
            && let Some(same) = [sides.0, sides.1]
                .into_iter()
                .flatten()
                .find(|t| ***t == **slot)
        {
            *slot = same.clone();
        }
    }
}

/// The song with the parts `picked` says from `to` and the others from `base`, and without
/// what such a mix leaves that names a thing it does not have ([`mend`], `folders::tidy`,
/// `mixer::drop_bad_keys`). `picked` is asked for every part there could be; the answer for
/// a part the two do not differ in changes nothing.
fn merged(base: &Doc, to: &Doc, picked: &dyn Fn(PartKey) -> bool) -> Doc {
    let song = |kind| picked(PartKey::new(PartOf::Song, kind));
    let other = song(PartKind::Other);
    let (from, across) = if other { (to, base) } else { (base, to) };
    let mut doc = from.clone();
    doc.name.clone_from(&base.name);
    doc.next_id = base.next_id.max(to.next_id);
    doc.audio = audio_of_both(base, to);
    let side = |to_side: bool| if to_side { to } else { base };
    doc.timeline = side(song(PartKind::Tempo)).timeline.clone();
    doc.markers = side(song(PartKind::Markers)).markers.clone();

    // The tracks: those of `from` in its order, without those not wanted; then those only
    // `across` has, each behind the nearest track before it there that is in the song.
    let wanted = |t: &Arc<Track>| -> Option<Arc<Track>> {
        let of = PartOf::Track(t.id);
        match (base.track(t.id), to.track(t.id)) {
            (Some(b), Some(p)) => Some(merged_track(b, p, &|kind| picked(PartKey::new(of, kind)))),
            (Some(b), None) => {
                (!picked(PartKey::new(of, PartKind::RemovedTrack))).then(|| b.clone())
            }
            (None, Some(p)) => picked(PartKey::new(of, PartKind::NewTrack)).then(|| p.clone()),
            (None, None) => None,
        }
    };
    let mut tracks: Vec<Arc<Track>> = from.tracks.iter().filter_map(wanted).collect();
    for (at, t) in across.tracks.iter().enumerate() {
        if from.track(t.id).is_some() {
            continue;
        }
        let Some(track) = wanted(t) else {
            continue;
        };
        let after = (across.tracks[..at].iter().rev())
            .find_map(|b| tracks.iter().position(|have| have.id == b.id));
        tracks.insert(after.map_or(0, |i| i + 1), track);
    }
    doc.tracks = tracks;

    let master = PartOf::Master;
    let mut channel = crate::mixer::Channel::clone(&from.master);
    put_channel_mix(
        &mut channel,
        &side(picked(PartKey::new(master, PartKind::Mix))).master,
    );
    channel.inserts.clone_from(
        &side(picked(PartKey::new(master, PartKind::Effects)))
            .master
            .inserts,
    );
    if channel != *doc.master {
        doc.master = Arc::new(channel);
    }
    doc.master_lanes
        .clone_from(&side(picked(PartKey::new(master, PartKind::Automation))).master_lanes);

    for bus in Bus::ALL {
        let (Some(b), Some(p)) = (base.returns.get(bus), to.returns.get(bus)) else {
            continue;
        };
        let of = PartOf::Return(bus);
        let pick = |to_side: bool| if to_side { p } else { b };
        let mix = pick(picked(PartKey::new(of, PartKind::Mix)));
        let effects = pick(picked(PartKey::new(of, PartKind::Effects)));
        let mut ret = crate::mixer::Return::clone(pick(other));
        put_channel_mix(&mut ret.channel, &mix.channel);
        ret.muted = mix.muted;
        ret.channel.inserts.clone_from(&effects.channel.inserts);
        if doc.returns.get(bus).is_some_and(|have| **have != ret) {
            doc.returns.put(bus, Arc::new(ret));
        }
    }

    // What names a track or a folder that is not in this mix of the two.
    crate::folders::tidy(&mut doc);
    // And the keys that name a track that is not there, or that go round between tracks
    // whose effects came from different sides.
    let listens = |doc: &Doc, t: &Arc<Track>| {
        (t.channel.inserts.iter().flatten())
            .filter_map(|i| i.key)
            .all(|k| crate::mixer::can_listen(doc, t.id, k))
    };
    if !doc.tracks.iter().all(|t| listens(&doc, t)) {
        crate::mixer::drop_bad_keys(&mut doc);
    }
    mend(&mut doc, base, to, picked);
    doc.made = marks(base, to, &doc, picked);
    doc
}

/// Whether the two are the same song, whoever made what in it. Tracks both share are not
/// read through.
fn same(a: &Doc, b: &Doc) -> bool {
    let tracks = a.tracks.len() == b.tracks.len()
        && (a.tracks.iter().zip(&b.tracks)).all(|(x, y)| Arc::ptr_eq(x, y) || x == y);
    if !tracks {
        return false;
    }
    let without = |doc: &Doc| Doc {
        tracks: Vec::new(),
        made: Arc::default(),
        ..doc.clone()
    };
    without(a) == without(b)
}

/// Every part there could be between the two.
fn every_key(base: &Doc, to: &Doc) -> Vec<PartKey> {
    let mut keys = Vec::new();
    // In the order of the proposal's tracks, then the tracks it took out.
    for t in &to.tracks {
        let of = PartOf::Track(t.id);
        match base.track(t.id) {
            Some(b) => {
                keys.extend(track_kinds(b).map(|kind| PartKey::new(of, kind)));
                keys.push(PartKey::new(of, PartKind::Rest));
            }
            None => keys.push(PartKey::new(of, PartKind::NewTrack)),
        }
    }
    for t in base.tracks.iter().filter(|t| to.track(t.id).is_none()) {
        keys.push(PartKey::new(PartOf::Track(t.id), PartKind::RemovedTrack));
    }
    for bus in Bus::ALL {
        if base.returns.has(bus) && to.returns.has(bus) {
            let of = PartOf::Return(bus);
            keys.push(PartKey::new(of, PartKind::Mix));
            keys.push(PartKey::new(of, PartKind::Effects));
        }
    }
    for kind in [PartKind::Mix, PartKind::Effects, PartKind::Automation] {
        keys.push(PartKey::new(PartOf::Master, kind));
    }
    for kind in [PartKind::Tempo, PartKind::Markers, PartKind::Other] {
        keys.push(PartKey::new(PartOf::Song, kind));
    }
    keys
}

type NoteKey = (u64, u8, u64, u8);

/// The notes that sound of a keys track, by where they are in the song.
fn notes_of(track: &Track) -> Vec<NoteKey> {
    let mut notes: Vec<NoteKey> = Vec::new();
    for clip in track.clips.iter().filter(|c| c.is_keys()) {
        let shown = clip.active_take();
        let at = clip.start as i64 + shown.offset;
        for n in shown.take.notes.iter() {
            let start = at.saturating_add(n.start as i64).max(0) as u64;
            notes.push((start, n.key, n.length, n.velocity));
        }
    }
    notes.sort_unstable();
    notes
}

/// How many of `b` are not in `a` (`added`) and of `a` not in `b` (`removed`), both sorted.
fn sorted_diff<T: Ord>(a: &[T], b: &[T]) -> (usize, usize) {
    let (mut i, mut j, mut added, mut removed) = (0, 0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => {
                removed += 1;
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                added += 1;
                j += 1;
            }
        }
    }
    (added + b.len() - j, removed + a.len() - i)
}

/// Things with an id of two lists: how many only `b` has, only `a` has, and both have in
/// another form.
fn by_id<T: PartialEq, K: Ord + Copy>(
    a: impl Iterator<Item = T>,
    b: impl Iterator<Item = T>,
    id: impl Fn(&T) -> K,
) -> (usize, usize, usize) {
    let a: BTreeMap<K, T> = a.map(|x| (id(&x), x)).collect();
    let b: BTreeMap<K, T> = b.map(|x| (id(&x), x)).collect();
    let added = b.keys().filter(|k| !a.contains_key(k)).count();
    let removed = a.keys().filter(|k| !b.contains_key(k)).count();
    let changed = (a.iter())
        .filter(|(k, x)| b.get(k).is_some_and(|y| y != *x))
        .count();
    (added, removed, changed)
}

fn inserts_diff(a: &Inserts, b: &Inserts) -> (usize, usize, usize) {
    // Another slot is another form too.
    let listed = |inserts: &Inserts| {
        (inserts.iter().enumerate())
            .filter_map(|(slot, i)| Some((slot, i.clone()?)))
            .collect::<Vec<_>>()
            .into_iter()
    };
    by_id(listed(a), listed(b), |(_, i)| i.id.0)
}

fn lanes_diff(a: &[Arc<Lane>], b: &[Arc<Lane>]) -> (usize, usize, usize) {
    // A track has one lane for a target at most.
    let target = |l: &&Arc<Lane>| match l.target {
        AutoTarget::Volume => (0, 0, 0),
        AutoTarget::Pan => (1, 0, 0),
        AutoTarget::Send(bus) => (2, bus.index() as u32, 0),
        AutoTarget::Mute => (3, 0, 0),
        AutoTarget::Instrument { param } => (4, param, 0),
        AutoTarget::Insert { insert, param } => (5, insert.0, param),
    };
    by_id(a.iter(), b.iter(), target)
}

fn counts(base: &Doc, to: &Doc, key: PartKey) -> (usize, usize, usize) {
    let differs = |same: bool| usize::from(!same);
    match (key.of, key.kind) {
        (PartOf::Track(id), kind) => {
            let (Some(b), Some(p)) = (base.track(id), to.track(id)) else {
                return (0, 0, 0);
            };
            match kind {
                PartKind::Notes => {
                    let (added, removed) = sorted_diff(&notes_of(b), &notes_of(p));
                    (added, removed, 0)
                }
                PartKind::Clips => by_id(b.clips.iter(), p.clips.iter(), |c| c.id),
                PartKind::Mix => {
                    let sends = (b.sends.iter().zip(&p.sends)).filter(|(x, y)| x != y);
                    let pre = (b.sends_pre.iter().zip(&p.sends_pre)).filter(|(x, y)| x != y);
                    let changed = differs(b.channel.gain == p.channel.gain)
                        + differs(b.channel.pan == p.channel.pan)
                        + differs(b.muted == p.muted)
                        + differs(b.output == p.output)
                        + sends.count()
                        + pre.count();
                    (0, 0, changed)
                }
                PartKind::Effects => inserts_diff(&b.channel.inserts, &p.channel.inserts),
                PartKind::Automation => lanes_diff(&b.automation, &p.automation),
                _ => (0, 0, 0),
            }
        }
        (PartOf::Return(bus), kind) => {
            let (Some(b), Some(p)) = (base.returns.get(bus), to.returns.get(bus)) else {
                return (0, 0, 0);
            };
            match kind {
                PartKind::Mix => {
                    let changed = differs(b.channel.gain == p.channel.gain)
                        + differs(b.channel.pan == p.channel.pan)
                        + differs(b.muted == p.muted);
                    (0, 0, changed)
                }
                PartKind::Effects => inserts_diff(&b.channel.inserts, &p.channel.inserts),
                _ => (0, 0, 0),
            }
        }
        (PartOf::Master, PartKind::Mix) => {
            let changed = differs(base.master.gain == to.master.gain)
                + differs(base.master.pan == to.master.pan);
            (0, 0, changed)
        }
        (PartOf::Master, PartKind::Effects) => {
            inserts_diff(&base.master.inserts, &to.master.inserts)
        }
        (PartOf::Master, PartKind::Automation) => lanes_diff(&base.master_lanes, &to.master_lanes),
        (PartOf::Song, PartKind::Markers) => {
            by_id(base.markers.iter(), to.markers.iter(), |m| m.id)
        }
        _ => (0, 0, 0),
    }
}

/// The clips a part holds in each of the two.
fn clip_homes(doc: &Doc, other: &Doc, gone: PartKind) -> BTreeMap<ClipId, PartKey> {
    let mut homes = BTreeMap::new();
    for t in &doc.tracks {
        let kind = match other.track(t.id) {
            Some(_) => clips_kind(t),
            None => gone,
        };
        let key = PartKey::new(PartOf::Track(t.id), kind);
        homes.extend(t.clips.iter().map(|c: &Arc<Clip>| (c.id, key)));
    }
    homes
}

/// The parts the two differ in, in the order of the proposal's tracks, then the tracks it
/// took out, the returns, the master and the song. None when they are the same.
pub fn parts(base: &Doc, to: &Doc) -> Vec<Part> {
    // A part is one the two differ in when taking it alone is not `base`.
    let differing: Vec<PartKey> = (every_key(base, to).into_iter())
        .filter(|&key| match (key.of, key.kind) {
            (_, PartKind::NewTrack | PartKind::RemovedTrack) => true,
            (PartOf::Track(id), kind) => {
                let (Some(b), Some(p)) = (base.track(id), to.track(id)) else {
                    return false;
                };
                !Arc::ptr_eq(b, p) && !Arc::ptr_eq(&merged_track(b, p, &|k| k == kind), b)
            }
            (PartOf::Return(bus), kind) => {
                let (Some(b), Some(p)) = (base.returns.get(bus), to.returns.get(bus)) else {
                    return false;
                };
                match kind {
                    PartKind::Mix => {
                        (b.channel.gain, b.channel.pan, b.muted)
                            != (p.channel.gain, p.channel.pan, p.muted)
                    }
                    _ => b.channel.inserts != p.channel.inserts,
                }
            }
            (PartOf::Master, PartKind::Mix) => {
                (base.master.gain, base.master.pan) != (to.master.gain, to.master.pan)
            }
            (PartOf::Master, PartKind::Effects) => base.master.inserts != to.master.inserts,
            (PartOf::Master, _) => base.master_lanes != to.master_lanes,
            (PartOf::Song, PartKind::Tempo) => base.timeline != to.timeline,
            (PartOf::Song, PartKind::Markers) => base.markers != to.markers,
            // Told apart below.
            (PartOf::Song, _) => false,
        })
        .collect();
    // `Other`: what is left when every other part is taken.
    let other = PartKey::new(PartOf::Song, PartKind::Other);
    let without_other = merged(base, to, &|k| k != other);
    let mut as_to = to.clone();
    as_to.name.clone_from(&base.name);
    as_to.next_id = without_other.next_id;
    as_to.audio = without_other.audio.clone();
    let mut differing = differing;
    if !same(&without_other, &as_to) {
        differing.push(other);
    }

    // A clip that is in one part in the song and in another in the proposal: with one of the
    // two parts taken alone it would be twice in the song, or nowhere.
    let was = clip_homes(base, to, PartKind::RemovedTrack);
    let is = clip_homes(to, base, PartKind::NewTrack);
    let mut needs: BTreeMap<PartKey, BTreeSet<PartKey>> = BTreeMap::new();
    for (clip, &a) in &was {
        if let Some(&b) = is.get(clip).filter(|&&b| b != a) {
            needs.entry(a).or_default().insert(b);
            needs.entry(b).or_default().insert(a);
        }
    }
    // A lane of an effect only the proposal has moves nothing without the effect, and a
    // lane of a parameter of the proposal's sound nothing of another sound.
    for p in &to.tracks {
        let Some(b) = base.track(p.id) else {
            continue;
        };
        if p.automation.iter().any(of_sound) && !same_sound(&b.instrument, &p.instrument) {
            let of = PartOf::Track(p.id);
            (needs
                .entry(PartKey::new(of, PartKind::Automation))
                .or_default())
            .insert(PartKey::new(of, PartKind::Sound));
        }
        let has = |t: &Track, id| t.channel.inserts.iter().flatten().any(|i| i.id == id);
        let new_effect = p.automation.iter().any(|lane| match lane.target {
            AutoTarget::Insert { insert, .. } => has(p, insert) && !has(b, insert),
            _ => false,
        });
        if new_effect {
            let of = PartOf::Track(p.id);
            (needs
                .entry(PartKey::new(of, PartKind::Automation))
                .or_default())
            .insert(PartKey::new(of, PartKind::Effects));
        }
    }

    (differing.iter())
        .map(|&key| {
            let name = match key.of {
                PartOf::Track(id) => (to.track(id).or_else(|| base.track(id)))
                    .map_or_else(String::new, |t| t.name.clone()),
                _ => String::new(),
            };
            let (added, removed, changed) = counts(base, to, key);
            let needs = (needs.get(&key).into_iter().flatten().copied())
                .filter(|n| differing.contains(n))
                .collect();
            Part {
                key,
                name,
                added: count(added),
                removed: count(removed),
                changed: count(changed),
                needs,
            }
        })
        .collect()
}

/// `picked` with the parts they need, and without what is not in `parts`; in the order of
/// `parts`.
pub fn closed(parts: &[Part], picked: &[PartKey]) -> Vec<PartKey> {
    let mut all: BTreeSet<PartKey> = BTreeSet::new();
    let mut next: Vec<PartKey> = picked.to_vec();
    while let Some(key) = next.pop() {
        let Some(part) = parts.iter().find(|p| p.key == key) else {
            continue;
        };
        if all.insert(key) {
            next.extend(part.needs.iter().copied());
        }
    }
    (parts.iter().map(|p| p.key))
        .filter(|k| all.contains(k))
        .collect()
}

impl PartKind {
    /// Whether the engine can be told of the part for listening: what plays (clips, lanes,
    /// the tempo) and what the mixer is set to. The rest needs something made or taken
    /// away (a track, an instrument) or is not a sound.
    pub fn audible(self) -> bool {
        self.in_mix()
            || matches!(
                self,
                PartKind::Notes | PartKind::Clips | PartKind::Automation | PartKind::Tempo
            )
    }

    fn in_mix(self) -> bool {
        matches!(self, PartKind::Mix | PartKind::Effects)
    }
}

/// Of `picked` and the parts they need, those that can be heard: an audible part all of
/// whose needed parts can be heard too (a clip moved into a new track is heard nowhere).
pub fn audible(parts: &[Part], picked: &[PartKey]) -> Vec<PartKey> {
    let mut keys: Vec<PartKey> = closed(parts, picked);
    keys.retain(|k| k.kind.audible());
    loop {
        let before = keys.len();
        let complete = |key: &PartKey| {
            (parts.iter().find(|p| p.key == *key))
                .is_some_and(|p| p.needs.iter().all(|n| keys.contains(n)))
        };
        let kept: Vec<PartKey> = keys.iter().copied().filter(complete).collect();
        keys = kept;
        if keys.len() == before {
            return keys;
        }
    }
}

/// The song as it is heard with parts of a proposal.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// The parts heard ([`audible`]).
    pub parts: Vec<PartKey>,
    /// The song with what plays of those parts; its mixer is the song's.
    pub plays: Doc,
    /// The song with the mixer of those parts; what plays is the song's.
    pub mixed: Doc,
}

/// What is heard of `picked`: [`take`] of the parts that can be heard, in two halves, as
/// the engine is told of what plays and of the mixer in two ways.
pub fn heard(base: &Doc, to: &Doc, picked: &[PartKey]) -> Heard {
    let parts = audible(&parts(base, to), picked);
    let half = |mix: bool| {
        let of_half = |key: &PartKey| key.kind.in_mix() == mix;
        if !parts.iter().any(of_half) {
            return base.clone();
        }
        merged(base, to, &|key| of_half(&key) && parts.contains(&key))
    };
    Heard {
        plays: half(false),
        mixed: half(true),
        parts,
    }
}

/// The song `base` with the parts `picked` (and the parts they need) of `to`: `base` with
/// none, `to` with all of them (under the name `base` has: a song's name is no part of a
/// step).
pub fn take(base: &Doc, to: &Doc, picked: &[PartKey]) -> Doc {
    let parts = parts(base, to);
    let picked = closed(&parts, picked);
    if picked.is_empty() {
        return base.clone();
    }
    merged(base, to, &|key| picked.contains(&key))
}

/// Whether the song with `picked` (and the parts they need) taken is the song as it is: no
/// part picked, or parts all of whose changes name a thing that does not come with them
/// ([`mend`]). So it is exactly when each of the picked parts brings nothing taken alone:
/// what a part holds is let go of only for a thing of the song itself (which tracks,
/// returns, folders, effects and sounds there are, and the keys of the tracks before it),
/// and a part that brings nothing leaves all of those as they are for the others.
pub fn brings_nothing(base: &Doc, to: &Doc, picked: &[PartKey]) -> bool {
    parts(base, &take(base, to, picked)).is_empty()
}

/// 「えらんだ分を曲に入れる」: one step. `Unchanged` with no part of the proposal picked, and
/// with parts that bring nothing ([`brings_nothing`]; the ids the proposal gave out and the
/// files it lists are no change of the song).
pub fn accept(base: &Doc, to: &Doc, picked: &[PartKey]) -> Result<Edit, EditError> {
    let all = parts(base, to);
    let picked = closed(&all, picked);
    if picked.is_empty() {
        return Err(EditError::Unchanged);
    }
    let doc = merged(base, to, &|key| picked.contains(&key));
    if parts(base, &doc).is_empty() {
        return Err(EditError::Unchanged);
    }
    Ok(Edit {
        doc,
        step: StepKind::AcceptProposal {
            parts: picked.len(),
            of: all.len(),
        },
    })
}

#[cfg(test)]
mod tests;
