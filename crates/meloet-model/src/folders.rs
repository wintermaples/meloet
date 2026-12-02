//! Folders (spec 3, round 13 P1): tracks put together under a folder row in the arrange, and
//! a bus strip in the mixer that their sound goes through on its way to the master.
//!
//! The song keeps one order of tracks. A folder names its tracks in that order, and they sit
//! right after one another there; the folder's row is right above the first of them. A folder
//! holds tracks only (one level), at least one: one that loses its last track goes in the same
//! step.

use std::sync::Arc;

use crate::edit::{Edit, EditError, Ids, track_index};
use crate::history::StepKind;
use crate::mixer::Channel;
use crate::song::Doc;
use crate::{Language, TrackId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FolderId(pub u32);

/// At most this many folders in a song.
pub const MAX_FOLDERS: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    /// In the order of the song's tracks, where they are next to one another. Never empty.
    pub tracks: Vec<TrackId>,
    /// The bus: its fader, pan and inserts. Its tracks go to it in place of the master.
    pub channel: Channel,
    /// Its tracks do not play, and the bus is silent. Saved with the song.
    pub muted: bool,
    /// The folder whose bus this bus goes to (round 14 M1); `None`: the master. Never itself,
    /// and never round in a loop ([`crate::mixer::set_folder_output`]).
    pub output: Option<FolderId>,
}

/// The name a new folder starts with: 「フォルダ」, then 「フォルダ 2」 and on.
pub fn new_folder_name(doc: &Doc, language: Language) -> String {
    let base = language.pick("フォルダ", "Folder");
    let taken = |name: &str| doc.folders.iter().any(|f| f.name == name);
    if !taken(base) {
        return base.to_owned();
    }
    (2u32..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken(name))
        .expect("fewer folders than numbers")
}

impl Doc {
    pub fn folder(&self, id: FolderId) -> Option<&Arc<Folder>> {
        self.folders.iter().find(|f| f.id == id)
    }

    /// The folder `track` is in.
    pub fn folder_of(&self, track: TrackId) -> Option<&Arc<Folder>> {
        self.folders.iter().find(|f| f.tracks.contains(&track))
    }
}

fn folder_index(doc: &Doc, id: FolderId) -> Result<usize, EditError> {
    (doc.folders.iter().position(|f| f.id == id)).ok_or(EditError::NoSuchFolder)
}

/// The folders as the tracks have them: each folder's tracks in the order of the song, a
/// track the song no longer has left out, a folder with none gone, a track between two of a
/// folder's taken into it (out of another one), and the folders in the order of their first
/// tracks. Each step that changes which tracks there are, or their order, ends with it.
pub(crate) fn tidy(doc: &mut Doc) {
    if doc.folders.is_empty() {
        crate::mixer::forget_outputs(doc);
        return;
    }
    let place = |doc: &Doc, id: TrackId| doc.tracks.iter().position(|t| t.id == id);
    for at in 0..doc.folders.len() {
        let f = &doc.folders[at];
        let id = f.id;
        let mut places: Vec<usize> = f.tracks.iter().filter_map(|&t| place(doc, t)).collect();
        places.sort_unstable();
        let tracks: Vec<TrackId> = match (places.first(), places.last()) {
            (Some(&first), Some(&last)) => doc.tracks[first..=last].iter().map(|t| t.id).collect(),
            _ => Vec::new(),
        };
        if tracks != f.tracks {
            for other in doc.folders.iter_mut().filter(|o| o.id != id) {
                if other.tracks.iter().any(|t| tracks.contains(t)) {
                    Arc::make_mut(other).tracks.retain(|t| !tracks.contains(t));
                }
            }
            Arc::make_mut(&mut doc.folders[at]).tracks = tracks;
        }
    }
    doc.folders.retain(|f| !f.tracks.is_empty());
    let first = |f: &Folder| f.tracks.first().and_then(|&t| place(doc, t));
    let mut order: Vec<(Option<usize>, Arc<Folder>)> =
        doc.folders.iter().map(|f| (first(f), f.clone())).collect();
    order.sort_by_key(|(at, _)| *at);
    doc.folders = order.into_iter().map(|(_, f)| f).collect();
    crate::mixer::forget_outputs(doc);
}

/// `track` is gone from the song: it leaves its folder, and a folder left with none goes.
pub(crate) fn forget_track(doc: &mut Doc, track: TrackId) {
    if let Some(at) = doc.folders.iter().position(|f| f.tracks.contains(&track)) {
        Arc::make_mut(&mut doc.folders[at])
            .tracks
            .retain(|&t| t != track);
    }
    tidy(doc);
}

/// A track put right below `below`: it goes into the folder `below` is in.
pub(crate) fn join_below(doc: &mut Doc, below: TrackId, track: TrackId) {
    if let Some(at) = doc.folders.iter().position(|f| f.tracks.contains(&below)) {
        let tracks = &mut Arc::make_mut(&mut doc.folders[at]).tracks;
        let i = tracks
            .iter()
            .position(|&t| t == below)
            .expect("found above");
        tracks.insert(i + 1, track);
    }
    tidy(doc);
}

/// The folder a track moved to `to` is in after the move: the one it was in when it is still
/// next to one of that folder's tracks (or the folder had only it), else the one whose two
/// tracks it is between, else none. For the moves that do not say (「上へ移す」, the AI).
pub(crate) fn landing(doc: &Doc, to: usize, was: Option<FolderId>) -> Option<FolderId> {
    let of = |at: Option<usize>| {
        let t = doc.tracks.get(at?)?;
        doc.folder_of(t.id).map(|f| f.id)
    };
    let (above, below) = (of(to.checked_sub(1)), of(Some(to + 1)));
    let track = doc.tracks[to].id;
    let alone = |id: FolderId| doc.folder(id).is_some_and(|f| f.tracks == [track]);
    match was {
        Some(id) if above == Some(id) || below == Some(id) || alone(id) => Some(id),
        _ if above.is_some() && above == below => above,
        _ => None,
    }
}

/// 「フォルダにまとめる」: a new folder holds `tracks`, right above the first of them; the
/// others come up to right below it, in the order they had. `NoSuchTrack` for a track that
/// is not there or is in a folder already, `Unchanged` for none, `TooManyFolders` at
/// [`MAX_FOLDERS`].
pub fn group_tracks(
    doc: &Doc,
    tracks: &[TrackId],
    language: Language,
) -> Result<(Edit, FolderId), EditError> {
    if tracks.is_empty() {
        return Err(EditError::Unchanged);
    }
    if doc.folders.len() >= MAX_FOLDERS {
        return Err(EditError::TooManyFolders);
    }
    let mut places = Vec::new();
    for &t in tracks {
        let at = track_index(doc, t)?;
        if doc.folder_of(t).is_some() {
            return Err(EditError::NoSuchTrack(t));
        }
        if !places.contains(&at) {
            places.push(at);
        }
    }
    places.sort_unstable();
    let mut new = doc.clone();
    let first = places[0];
    let chosen: Vec<_> = places.iter().map(|&at| doc.tracks[at].clone()).collect();
    for &at in places.iter().rev() {
        new.tracks.remove(at);
    }
    for (k, track) in chosen.iter().enumerate() {
        new.tracks.insert(first + k, track.clone());
    }
    let mut ids = Ids(doc.next_id);
    let id = FolderId(ids.next()?);
    new.next_id = ids.0;
    new.folders.push(Arc::new(Folder {
        id,
        name: new_folder_name(doc, language),
        tracks: chosen.iter().map(|t| t.id).collect(),
        channel: Channel::default(),
        muted: false,
        output: None,
    }));
    tidy(&mut new);
    let count = chosen.len();
    Ok((
        Edit {
            doc: new,
            step: StepKind::GroupTracks { folder: id, count },
        },
        id,
    ))
}

/// 「フォルダをほどく」: the folder goes, with its bus; its tracks stay where they are.
pub fn ungroup(doc: &Doc, folder: FolderId) -> Result<Edit, EditError> {
    let at = folder_index(doc, folder)?;
    let mut new = doc.clone();
    new.folders.remove(at);
    crate::mixer::forget_outputs(&mut new);
    Ok(Edit {
        doc: new,
        step: StepKind::Ungroup { folder },
    })
}

/// A drag of a track's head: the track goes to index `to` of the tracks as they are
/// afterwards (past the end is the end) and is in `folder` there (`None`: in none). It must
/// land next to a track of `folder` (or be its only one), and never between two tracks of
/// another folder: `Unchanged` otherwise, and when nothing changes. The step is
/// 「フォルダに入れる」 when it goes into a folder, 「フォルダから出す」 when it only leaves
/// one, else that of a move. A folder left with no track goes.
pub fn place_track(
    doc: &Doc,
    track: TrackId,
    to: usize,
    folder: Option<FolderId>,
) -> Result<Edit, EditError> {
    let from = track_index(doc, track)?;
    if let Some(id) = folder {
        folder_index(doc, id)?;
    }
    let to = to.min(doc.tracks.len() - 1);
    let was = doc.folder_of(track).map(|f| f.id);
    if to == from && was == folder {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    let t = new.tracks.remove(from);
    new.tracks.insert(to, t);
    let of = |at: Option<usize>| {
        let t = new.tracks.get(at?)?;
        doc.folder_of(t.id).map(|f| f.id)
    };
    let (above, below) = (of(to.checked_sub(1)), of(Some(to + 1)));
    let between = above.is_some() && above == below;
    let fits = match folder {
        Some(id) => {
            let only = doc.folder(id).is_some_and(|f| f.tracks == [track]);
            above == Some(id) || below == Some(id) || only
        }
        None => !between,
    };
    if !fits || between && above != folder {
        return Err(EditError::Unchanged);
    }
    if let Some(at) = was.and_then(|id| new.folders.iter().position(|f| f.id == id)) {
        Arc::make_mut(&mut new.folders[at])
            .tracks
            .retain(|&t| t != track);
    }
    if let Some(at) = folder.and_then(|id| new.folders.iter().position(|f| f.id == id)) {
        Arc::make_mut(&mut new.folders[at]).tracks.push(track);
    }
    tidy(&mut new);
    let step = match (was, folder) {
        (a, b) if a == b => StepKind::MoveTrack { track },
        (_, Some(folder)) => StepKind::IntoFolder { track, folder },
        (Some(folder), None) => StepKind::OutOfFolder { track, folder },
        (None, None) => unreachable!("handled by the first arm"),
    };
    Ok(Edit { doc: new, step })
}

/// 「フォルダの名前を変える」. An empty name keeps the old one, as for a track.
pub fn rename_folder(doc: &Doc, folder: FolderId, name: &str) -> Result<Edit, EditError> {
    let at = folder_index(doc, folder)?;
    let name = name.trim();
    if name.is_empty() || name == doc.folders[at].name {
        return Err(EditError::Unchanged);
    }
    let mut new = doc.clone();
    Arc::make_mut(&mut new.folders[at]).name = name.to_owned();
    Ok(Edit {
        doc: new,
        step: StepKind::RenameFolder { folder },
    })
}

/// The M of a folder's strip.
pub fn toggle_folder_mute(doc: &Doc, folder: FolderId) -> Result<Edit, EditError> {
    let at = folder_index(doc, folder)?;
    let mut new = doc.clone();
    let f = Arc::make_mut(&mut new.folders[at]);
    f.muted = !f.muted;
    let muted = f.muted;
    Ok(Edit {
        doc: new,
        step: StepKind::MuteFolder { folder, muted },
    })
}

/// Whether the folders of `doc` are as [`tidy`] leaves them, and no more than
/// [`MAX_FOLDERS`]: for a song read from a file, and for tests.
pub fn folders_ok(doc: &Doc) -> bool {
    let mut tidied = doc.clone();
    tidy(&mut tidied);
    tidied.folders == doc.folders && doc.folders.len() <= MAX_FOLDERS
}

/// What a song read from a file may not have: a track in two folders, or none of them,
/// tracks of a folder that are not next to one another, more than [`MAX_FOLDERS`], two
/// folders with one id. The song keeps what [`tidy`] makes of them, the first ones.
pub fn mend_folders(doc: &mut Doc) {
    let mut seen = Vec::new();
    doc.folders.retain(|f| {
        let fresh = !seen.contains(&f.id);
        seen.push(f.id);
        fresh
    });
    let mut taken: Vec<TrackId> = Vec::new();
    for f in &mut doc.folders {
        let keep: Vec<TrackId> = (f.tracks.iter())
            .filter(|t| !taken.contains(t))
            .copied()
            .collect();
        taken.extend(&keep);
        if keep != f.tracks {
            Arc::make_mut(f).tracks = keep;
        }
    }
    // Only a folder's tracks from its first to the first one that is not next to them.
    let place = |doc: &Doc, id: TrackId| doc.tracks.iter().position(|t| t.id == id);
    for at in 0..doc.folders.len() {
        let mut places: Vec<usize> = (doc.folders[at].tracks.iter())
            .filter_map(|&t| place(doc, t))
            .collect();
        places.sort_unstable();
        let head = places.first().copied().unwrap_or(0);
        let run = (places.iter().enumerate())
            .take_while(|(k, p)| **p == head + k)
            .count();
        let keep: Vec<TrackId> = places[..run].iter().map(|&p| doc.tracks[p].id).collect();
        if keep != doc.folders[at].tracks {
            Arc::make_mut(&mut doc.folders[at]).tracks = keep;
        }
    }
    tidy(doc);
    doc.folders.truncate(MAX_FOLDERS);
}

#[cfg(test)]
mod tests;
