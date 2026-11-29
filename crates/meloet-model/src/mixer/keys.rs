//! 「何の音で下げるか」 (spec 3, round 13 P2): the compressor or the gate of a track may listen
//! to another track's sound after its fader, in place of its own, to know how far to bring
//! its own sound down. A track can never listen to a track whose sound depends on its own:
//! the engine renders the track it listens to first, in the same block.

use std::sync::Arc;

use super::{Inserts, StripId, unless_same, with_channel};
use crate::TrackId;
use crate::edit::{Edit, EditError};
use crate::history::StepKind;
use crate::song::{Doc, Track};

/// The tracks the sound of `track` depends on directly: those its inserts listen to.
fn listened(track: &Track) -> impl Iterator<Item = TrackId> + '_ {
    (track.channel.inserts.iter().flatten()).filter_map(|i| i.key)
}

/// Whether the sound of `track` depends on the sound of `of`: it is `of`, or one of its
/// inserts listens to a track whose sound does.
pub fn depends_on(doc: &Doc, track: TrackId, of: TrackId) -> bool {
    let mut seen = Vec::new();
    let mut next = vec![track];
    while let Some(at) = next.pop() {
        if at == of {
            return true;
        }
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        if let Some(t) = doc.track(at) {
            next.extend(listened(t));
        }
    }
    false
}

/// Whether an insert of `track` may listen to `source`: another track of the song whose sound
/// does not depend on the sound of `track`.
pub fn can_listen(doc: &Doc, track: TrackId, source: TrackId) -> bool {
    source != track
        && doc.track(track).is_some()
        && doc.track(source).is_some()
        && !depends_on(doc, source, track)
}

/// 「下げる音を変える」: the compressor or the gate in `slot` of `track` listens to `key`
/// (`None`: its own sound). `NoSuchInsert` when the slot holds no such effect, `NoSuchTrack`
/// for a `key` it may not listen to ([`can_listen`]), `Unchanged` when it listens to it
/// already.
pub fn set_key(
    doc: &Doc,
    track: TrackId,
    slot: usize,
    key: Option<TrackId>,
) -> Result<Edit, EditError> {
    if let Some(source) = key.filter(|&source| !can_listen(doc, track, source)) {
        return Err(EditError::NoSuchTrack(source));
    }
    let new = with_channel(doc, StripId::Track(track), |c| {
        let insert = (c.inserts.get_mut(slot).and_then(Option::as_mut))
            .filter(|i| i.kind().is_some_and(|k| k.takes_key()))
            .ok_or(EditError::NoSuchInsert)?;
        unless_same(&mut insert.key, key)
    })?;
    Ok(Edit {
        doc: new,
        step: StepKind::SetKey { track, slot },
    })
}

/// The inserts that listened to `gone` listen to their own track's sound again: for the step
/// that takes `gone` out of the song.
pub(crate) fn forget_key(doc: &mut Doc, gone: TrackId) {
    for slot in &mut doc.tracks {
        if listened(slot).any(|k| k == gone) {
            let track = Arc::make_mut(slot);
            for insert in track.channel.inserts.iter_mut().flatten() {
                if insert.key == Some(gone) {
                    insert.key = None;
                }
            }
        }
    }
}

/// What a song read from a file may not have: a key on an insert of a return, the master or a
/// folder,
/// on an effect that cannot listen, to its own track, to a track that is not there, or one
/// that would make a track depend on itself. Each such insert listens to its own sound.
pub fn drop_bad_keys(doc: &mut Doc) {
    let strip_inserts = |inserts: &mut Inserts| {
        for insert in inserts.iter_mut().flatten() {
            insert.key = None;
        }
    };
    for r in &mut doc.returns {
        if r.channel.inserts.iter().flatten().any(|i| i.key.is_some()) {
            strip_inserts(&mut Arc::make_mut(r).channel.inserts);
        }
    }
    if doc.master.inserts.iter().flatten().any(|i| i.key.is_some()) {
        strip_inserts(&mut Arc::make_mut(&mut doc.master).inserts);
    }
    for f in &mut doc.folders {
        if f.channel.inserts.iter().flatten().any(|i| i.key.is_some()) {
            strip_inserts(&mut Arc::make_mut(f).channel.inserts);
        }
    }
    // One key at a time, in the order of the song, each only if it may be there with the ones
    // kept before it.
    let keyed: Vec<(TrackId, usize, TrackId)> = (doc.tracks.iter())
        .flat_map(|t| {
            (t.channel.inserts.iter().enumerate())
                .filter_map(move |(slot, i)| Some((t.id, slot, i.as_ref()?.key?)))
        })
        .collect();
    for &(track, slot, _) in &keyed {
        set_slot_key(doc, track, slot, None);
    }
    for (track, slot, key) in keyed {
        let takes = (doc.track(track))
            .and_then(|t| t.channel.inserts[slot].as_ref())
            .is_some_and(|i| i.kind().is_some_and(|k| k.takes_key()));
        if takes && can_listen(doc, track, key) {
            set_slot_key(doc, track, slot, Some(key));
        }
    }
}

fn set_slot_key(doc: &mut Doc, track: TrackId, slot: usize, key: Option<TrackId>) {
    if let Some(t) = doc.tracks.iter_mut().find(|t| t.id == track)
        && let Some(insert) = Arc::make_mut(t).channel.inserts[slot].as_mut()
    {
        insert.key = key;
    }
}

#[cfg(test)]
mod tests;
