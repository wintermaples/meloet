//! Sends and buses (spec 3): returns added and taken away, sends taken before
//! or after the fader, and where the sound of a track or of a folder's bus goes.
//!
//! What goes where never makes a loop: a track goes to a folder's bus or to the master, a
//! folder's bus to another folder's bus or to the master, a send to a return, and a return to
//! the master. Only the buses can go round, so only [`set_folder_output`] has to refuse.

use std::sync::Arc;

use super::{Bus, Channel, NO_SENDS, OutTo, Return, unless_same};
use crate::automation::AutoTarget;
use crate::edit::{Edit, EditError, track_index};
use crate::folders::FolderId;
use crate::history::StepKind;
use crate::song::Doc;
use crate::{Track, TrackId};

/// 「リターンを足す」: a new return on the first free letter, at unity, in the middle, with no
/// effects. `TooManyReturns` when the song has [`super::MAX_RETURNS`].
pub fn add_return(doc: &Doc) -> Result<(Edit, Bus), EditError> {
    let bus = doc.returns.first_free().ok_or(EditError::TooManyReturns)?;
    let mut new = doc.clone();
    new.returns.put(
        bus,
        Arc::new(Return {
            channel: Channel::default(),
            muted: false,
        }),
    );
    let step = StepKind::AddReturn { bus };
    Ok((Edit { doc: new, step }, bus))
}

/// 「リターンを消す」: the return goes, with its effects; every track's send to it is −∞ and
/// taken after the fader again, and the lanes of those sends go, all in the one step.
/// `NoSuchReturn` for a return the song does not have, `Unchanged` for A and B, which stay.
pub fn remove_return(doc: &Doc, bus: Bus) -> Result<Edit, EditError> {
    if !doc.returns.has(bus) {
        return Err(EditError::NoSuchReturn);
    }
    if bus.fixed() {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    new.returns.take(bus);
    for slot in &mut new.tracks {
        forget_send(slot, bus);
    }
    Ok(Edit {
        doc: new,
        step: StepKind::RemoveReturn { bus },
    })
}

/// The send of the track to `bus` is −∞ and taken after the fader, and its lane goes: for
/// every step that leaves the song without that return. A track with none of these is not
/// touched.
pub(crate) fn forget_send(slot: &mut Arc<Track>, bus: Bus) {
    let at = bus.index();
    let target = AutoTarget::Send(bus);
    let laned = slot.automation.iter().any(|l| l.target == target);
    if slot.sends[at] == NO_SENDS[at] && !slot.sends_pre[at] && !laned {
        return;
    }
    let track = Arc::make_mut(slot);
    track.sends[at] = NO_SENDS[at];
    track.sends_pre[at] = false;
    track.automation.retain(|l| l.target != target);
}

/// 「フェーダーの前から送る」「フェーダーの後から送る」: whether the send of `track` to `bus`
/// is taken before its fader and pan (after its inserts), or after them.
pub fn set_send_pre(doc: &Doc, track: TrackId, bus: Bus, pre: bool) -> Result<Edit, EditError> {
    if !doc.returns.has(bus) {
        return Err(EditError::NoSuchReturn);
    }
    let ti = track_index(doc, track)?;
    let mut t = Track::clone(&doc.tracks[ti]);
    unless_same(&mut t.sends_pre[bus.index()], pre)?;
    let mut new = doc.clone();
    new.tracks[ti] = Arc::new(t);
    Ok(Edit {
        doc: new,
        step: StepKind::SetSendPre { track, bus, pre },
    })
}

/// Where the sound of `track` goes after its fader: where the person put it, else the bus
/// of the folder it is in, else the master. `None` for a track the song does not have.
pub fn track_output(doc: &Doc, track: TrackId) -> Option<OutTo> {
    let t = doc.track(track)?;
    Some(chosen(doc, t.output).unwrap_or_else(|| sits(doc, track)))
}

/// A choice that still names something the song has.
fn chosen(doc: &Doc, output: Option<OutTo>) -> Option<OutTo> {
    output.filter(|to| match to {
        OutTo::Master => true,
        OutTo::Folder(id) => doc.folder(*id).is_some(),
    })
}

/// Where a track goes by itself: the bus of its folder, or the master.
fn sits(doc: &Doc, track: TrackId) -> OutTo {
    doc.folder_of(track)
        .map_or(OutTo::Master, |f| OutTo::Folder(f.id))
}

/// Where the bus of `folder` goes: another folder's bus, or the master.
pub fn folder_output(doc: &Doc, folder: FolderId) -> Option<OutTo> {
    let f = doc.folder(folder)?;
    let to = f.output.filter(|id| doc.folder(*id).is_some());
    Some(to.map_or(OutTo::Master, OutTo::Folder))
}

/// 「出し先を変える」 of a track: its sound goes to `to` after its fader, pan and sends. A
/// choice of where it would go by itself is not kept as a choice, so the track follows its
/// folder again. `NoSuchFolder` for a folder the song does not have, `Unchanged` when it goes
/// there already.
pub fn set_track_output(doc: &Doc, track: TrackId, to: OutTo) -> Result<Edit, EditError> {
    let ti = track_index(doc, track)?;
    if let OutTo::Folder(id) = to
        && doc.folder(id).is_none()
    {
        return Err(EditError::NoSuchFolder);
    }
    if track_output(doc, track) == Some(to) {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    Arc::make_mut(&mut new.tracks[ti]).output = (to != sits(doc, track)).then_some(to);
    Ok(Edit {
        doc: new,
        step: StepKind::SetTrackOutput { track, to },
    })
}

/// Whether the bus of `folder` may go to `to`: never to itself, and never to a bus whose
/// sound comes back to it.
pub fn folder_can_go_to(doc: &Doc, folder: FolderId, to: OutTo) -> bool {
    let OutTo::Folder(mut at) = to else {
        return doc.folder(folder).is_some();
    };
    if doc.folder(folder).is_none() || doc.folder(at).is_none() {
        return false;
    }
    // No more steps than folders: a loop that is there already (never in a `Doc` of the
    // song) cannot keep this going.
    for _ in 0..=doc.folders.len() {
        if at == folder {
            return false;
        }
        match folder_output(doc, at) {
            Some(OutTo::Folder(next)) => at = next,
            _ => return true,
        }
    }
    false
}

/// 「出し先を変える」 of a folder: its bus goes to `to`. `NoSuchFolder` for a folder the song
/// does not have, `OutputLoop` when the sound would come back to the bus
/// ([`folder_can_go_to`]), `Unchanged` when it goes there already.
pub fn set_folder_output(doc: &Doc, folder: FolderId, to: OutTo) -> Result<Edit, EditError> {
    let at = (doc.folders.iter().position(|f| f.id == folder)).ok_or(EditError::NoSuchFolder)?;
    if let OutTo::Folder(id) = to
        && doc.folder(id).is_none()
    {
        return Err(EditError::NoSuchFolder);
    }
    if !folder_can_go_to(doc, folder, to) {
        return Err(EditError::OutputLoop);
    }
    if folder_output(doc, folder) == Some(to) {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    Arc::make_mut(&mut new.folders[at]).output = match to {
        OutTo::Master => None,
        OutTo::Folder(id) => Some(id),
    };
    Ok(Edit {
        doc: new,
        step: StepKind::SetFolderOutput { folder, to },
    })
}

/// The choices that name a folder the song no longer has are let go of: those tracks and
/// buses go where they would by themselves. For every step that may take a folder away.
pub(crate) fn forget_outputs(doc: &mut Doc) {
    let there = |doc: &Doc, id: FolderId| doc.folders.iter().any(|f| f.id == id);
    for at in 0..doc.tracks.len() {
        if let Some(OutTo::Folder(id)) = doc.tracks[at].output
            && !there(doc, id)
        {
            Arc::make_mut(&mut doc.tracks[at]).output = None;
        }
    }
    for at in 0..doc.folders.len() {
        if let Some(id) = doc.folders[at].output
            && !there(doc, id)
        {
            Arc::make_mut(&mut doc.folders[at]).output = None;
        }
    }
}

/// What a song read from a file may not have: a send, a send taken before the fader or a
/// lane of a send to a return that is not there, an output to a folder that is not there, a
/// bus that goes to itself or round in a loop. Such a send is −∞, such a lane goes, such a
/// track or bus goes where it would by itself; of the buses of a loop, the last in the
/// song's order goes to the master.
pub fn mend_routing(doc: &mut Doc) {
    let gone: Vec<Bus> = Bus::ALL
        .into_iter()
        .filter(|b| !doc.returns.has(*b))
        .collect();
    for slot in &mut doc.tracks {
        for &bus in &gone {
            forget_send(slot, bus);
        }
    }
    forget_outputs(doc);
    // One choice at a time, in the order of the song, each only if it may be made with the
    // ones kept before it.
    let wanted: Vec<(FolderId, FolderId)> = (doc.folders.iter())
        .filter_map(|f| Some((f.id, f.output?)))
        .collect();
    for f in &mut doc.folders {
        if f.output.is_some() {
            Arc::make_mut(f).output = None;
        }
    }
    for (id, to) in wanted {
        if folder_can_go_to(doc, id, OutTo::Folder(to))
            && let Some(f) = doc.folders.iter_mut().find(|f| f.id == id)
        {
            Arc::make_mut(f).output = Some(to);
        }
    }
}

#[cfg(test)]
mod tests;
