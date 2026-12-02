//! 「フリーズ」 (round 14 M7, docs/architecture.md 27-11): a keys track marked frozen sounds
//! from its baked sound, the audio it gave through its instrument and its inserts, with
//! its plugins stopped. The mark is in the `Doc` (a step); the baked sounds are kept beside
//! it in the `Session`, each under the key of what it was baked from, and are used only
//! while that key is still the track's.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::audio::{AudioId, AudioShape, AudioSource, AudioTake};
use crate::automation::AutoTarget;
use crate::edit::{Edit, EditError, track_index};
use crate::history::StepKind;
use crate::mixer::{Channel, Return};
use crate::song::{Clip, ClipId, ClipTake, ClipTakes, Doc, TakeId, Track};
use crate::tempo_map::TempoMap;
use crate::{TickRange, TrackColor, TrackId};

/// The key of everything the baked sound of a track was made from: the same key, the same
/// sound. Worked out where the song file is written (`meloet-core`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BakeKey(pub [u8; 16]);

/// The baked sound of a track: the audio it gave from `start` on, through its instrument
/// and its inserts, until it was silent. One for a track at most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baked {
    pub track: TrackId,
    pub key: BakeKey,
    /// Not in the song's audio table: its id is the one [`baked_audio_id`] gives the track.
    pub source: Arc<AudioSource>,
    /// The tick its first frame sounds at.
    pub start: u64,
    // round 14 X7
    /// It came in a pack (「箱詰め」), as the sound of the track for a PC without its
    /// plugins: saves keep it, and it stands for the track at any rate.
    pub insured: bool,
}

/// The id of the audio of a track's baked sound, far from the ids the song gives out.
pub fn baked_audio_id(track: TrackId) -> AudioId {
    AudioId(u32::MAX - track.0)
}

/// Why a track cannot be frozen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreezeNo {
    NoSuchTrack,
    /// A vocal track.
    WrongKind,
    /// It has no clip: there is nothing to bake.
    Nothing,
    /// One of its inserts listens to another track, which the baked sound cannot.
    Keyed,
    Already,
    // round 14 X2
    /// Its sound is an outside device: none of it is in meloet to bake.
    Outside,
}

/// The lanes that stay live on a frozen track: they are played over the baked sound, and
/// are not in it.
fn of_the_strip(target: AutoTarget) -> bool {
    matches!(
        target,
        AutoTarget::Volume | AutoTarget::Pan | AutoTarget::Send(_) | AutoTarget::Mute
    )
}

/// What of `track` its baked sound is made from, and nothing else: the clips, the
/// instrument with its knobs, the inserts, and the lanes that move those. The name, the
/// color, the fader, the pan, the sends, the output, the mute and their lanes are as on a
/// new track.
pub fn sound_track(track: &Track) -> Track {
    Track {
        id: track.id,
        name: String::new(),
        color: TrackColor::for_index(0),
        kind: track.kind,
        instrument: track.instrument.clone(),
        channel: Channel {
            inserts: track.channel.inserts.clone(),
            ..Channel::default()
        },
        sends: crate::NO_SENDS,
        sends_pre: Default::default(),
        output: None,
        muted: false,
        clips: track.clips.clone(),
        automation: (track.automation.iter())
            .filter(|l| !of_the_strip(l.target))
            .cloned()
            .collect(),
        arp: Default::default(),
        knobs: track.knobs,
        voice: None,
    }
}

/// The song as `track` sounds alone through its instrument and its inserts, with nothing
/// in it that the sound does not come from: what a baked sound is rendered from, and what
/// its key is the key of. The tempo and the meter stay (the notes sound where they put
/// them).
pub fn sound_doc(song: &Doc, track: TrackId) -> Option<Doc> {
    let alone = sound_track(song.track(track)?);
    let quiet = || {
        Arc::new(Return {
            channel: Channel::default(),
            muted: true,
        })
    };
    Some(Doc {
        name: String::new(),
        timeline: song.timeline.clone(),
        markers: Arc::default(),
        mute_sets: Arc::default(),
        lyrics: Arc::default(),
        loop_range: None,
        tracks: vec![Arc::new(alone)],
        returns: crate::Returns::new(quiet(), quiet()),
        master: Arc::new(Channel::default()),
        master_lanes: Vec::new(),
        audio: Arc::default(),
        next_id: 0,
        knob_ties: Arc::default(),
        folders: Vec::new(),
        chords: Arc::default(),
        frozen: Arc::default(),
        mix_snapshots: Arc::default(),
        grooves: Arc::default(),
        made: Arc::default(),
    })
}

/// [`sound_track`] of the two is the same, without making either: what is shared between
/// them is not read.
pub fn same_sound_track(a: &Arc<Track>, b: &Arc<Track>) -> bool {
    fn same<T: PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
        Arc::ptr_eq(a, b) || a == b
    }
    fn all_same<'a, T: PartialEq + 'a>(
        a: impl ExactSizeIterator<Item = &'a Arc<T>>,
        b: impl ExactSizeIterator<Item = &'a Arc<T>>,
    ) -> bool {
        a.len() == b.len() && a.zip(b).all(|(a, b)| same(a, b))
    }
    if Arc::ptr_eq(a, b) {
        return true;
    }
    fn lanes(t: &Track) -> std::vec::IntoIter<&Arc<crate::automation::Lane>> {
        let kept: Vec<_> = (t.automation.iter())
            .filter(|l| !of_the_strip(l.target))
            .collect();
        kept.into_iter()
    }
    a.id == b.id
        && a.kind == b.kind
        && a.knobs == b.knobs
        && a.instrument == b.instrument
        && a.channel.inserts == b.channel.inserts
        && all_same(a.clips.iter(), b.clips.iter())
        && all_same(lanes(a), lanes(b))
}

/// The baked sound of `track` in `before` is its baked sound in `after` too, as far as the
/// track itself goes (the tempo is not looked at).
pub fn same_sound(before: &Doc, after: &Doc, track: TrackId) -> bool {
    match (before.track(track), after.track(track)) {
        (Some(a), Some(b)) => same_sound_track(a, b),
        _ => false,
    }
}

/// From the start of the first clip of `track` to the end of its last: what is baked.
pub fn bake_span(doc: &Doc, track: TrackId) -> Option<TickRange> {
    let t = doc.track(track)?;
    TickRange::new(t.clips.first()?.start, t.clips.last()?.end)
}

/// Whether the baked sound of `track` can stand for it: a keys track with a clip, none of
/// whose inserts listens to another track.
pub fn can_bake(doc: &Doc, track: TrackId) -> Result<(), FreezeNo> {
    let t = doc.track(track).ok_or(FreezeNo::NoSuchTrack)?;
    if t.kind.is_vocal() {
        return Err(FreezeNo::WrongKind);
    }
    if matches!(t.instrument, crate::InstrumentRef::Outside(_)) {
        return Err(FreezeNo::Outside);
    }
    if bake_span(doc, track).is_none() {
        return Err(FreezeNo::Nothing);
    }
    if t.channel.inserts.iter().flatten().any(|i| i.key.is_some()) {
        return Err(FreezeNo::Keyed);
    }
    Ok(())
}

/// Whether `track` can be frozen.
pub fn can_freeze(doc: &Doc, track: TrackId) -> Result<(), FreezeNo> {
    if doc.is_frozen(track) {
        return Err(FreezeNo::Already);
    }
    can_bake(doc, track)
}

/// 「フリーズ」: `track` is marked frozen, as one step. Nothing else of the song changes.
pub fn freeze_track(doc: &Doc, track: TrackId) -> Result<Edit, EditError> {
    track_index(doc, track)?;
    if can_freeze(doc, track).is_err() {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    let mut frozen = BTreeSet::clone(&new.frozen);
    frozen.insert(track);
    new.frozen = Arc::new(frozen);
    Ok(Edit {
        doc: new,
        step: StepKind::Freeze { track },
    })
}

/// 「フリーズをとく」, as one step.
pub fn unfreeze_track(doc: &Doc, track: TrackId) -> Result<Edit, EditError> {
    track_index(doc, track)?;
    if !doc.frozen.contains(&track) {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    new.frozen = Arc::new(without(&doc.frozen, |t| t == track));
    Ok(Edit {
        doc: new,
        step: StepKind::Unfreeze { track },
    })
}

fn without(set: &BTreeSet<TrackId>, gone: impl Fn(TrackId) -> bool) -> BTreeSet<TrackId> {
    set.iter().copied().filter(|t| !gone(*t)).collect()
}

/// The marks of tracks the song does not have, or that cannot be frozen, go: for a song
/// read from a file.
pub fn mend_frozen(doc: &mut Doc) {
    let stays = |t: TrackId| doc.track(t).is_some_and(|t| !t.kind.is_vocal());
    if !doc.frozen.iter().all(|t| stays(*t)) {
        doc.frozen = Arc::new(without(&doc.frozen, |t| !stays(t)));
    }
}

/// The baked sound as a clip the engine plays: from `start`, as long as the audio sounds on
/// the song's tempo there, not following the tempo, with no fades. `None` when it could
/// not be one.
pub fn baked_clip(doc: &Doc, baked: &Baked) -> Option<Arc<Clip>> {
    let source = &baked.source;
    if source.frames == 0 || source.sample_rate == 0 {
        return None;
    }
    let map = TempoMap::new(&doc.timeline);
    let seconds = source.frames as f64 / f64::from(source.sample_rate);
    let end = (map.tick_at(map.seconds_at(baked.start as f64) + seconds) - 1e-6).ceil() as u64;
    let id = baked_audio_id(baked.track).0;
    Some(Arc::new(Clip {
        level: crate::ClipLevel::NONE,
        id: ClipId(id),
        name: String::new(),
        start: baked.start,
        end: end.max(baked.start.saturating_add(1)),
        takes: ClipTakes::Vocal {
            takes: vec![ClipTake {
                take: Arc::new(AudioTake {
                    id: TakeId(id),
                    first_frame: 0,
                    frames: source.frames,
                    source: source.clone(),
                    sync: None,
                    fixes: Vec::new(),
                    warp: Vec::new(),
                }),
                offset: 0,
            }],
            shape: AudioShape {
                follow: false,
                ..AudioShape::RECORDED
            },
        },
        active: 0,
        comp: Vec::new(),
    }))
}

#[cfg(test)]
mod tests;
