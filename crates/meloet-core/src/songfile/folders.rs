//! Round 13 P1 in the song file: the folders, and which of them are folded. Both are left out
//! when there are none, so a song without folders is written as before; a meloet of version 7
//! that does not know them skips them, and the song opens with its tracks unfolded.
//!
//! `"folders": [{"id": 40, "name": "ドラム", "tracks": [3, 4], "gainDb": -3.0, "pan": 0,
//! "muted": true, "inserts": [...]}]` in the order of their rows, and in the session
//! `"foldedFolders": [40]`. A folder that is not understood is skipped; a track id the song
//! does not have, a track in two folders, tracks that are not next to one another, and folders
//! past the 16th are mended as `meloet_model::folders::mend_folders` does.

use std::collections::BTreeSet;
use std::sync::Arc;

use meloet_model::folders::{Folder, FolderId, mend_folders};
use meloet_model::{Channel, Doc, TrackId};
use serde::{Deserialize, Serialize};

use super::{SlotFile, gain_of, inserts_of, is_false, pan_of, pan_or_middle, slots_file, unity};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderFile {
    id: u32,
    name: String,
    tracks: Vec<u32>,
    #[serde(default = "unity")]
    gain_db: Option<f64>,
    #[serde(default, deserialize_with = "pan_or_middle")]
    pan: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    muted: bool,
    #[serde(default)]
    inserts: Vec<SlotFile>,
    /// Round 14 M1: the folder whose bus this one goes to; left out for the master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output: Option<u32>,
}

pub(super) fn folders_file(doc: &Doc) -> Vec<serde_json::Value> {
    (doc.folders.iter())
        .map(|f| {
            let file = FolderFile {
                id: f.id.0,
                name: f.name.clone(),
                tracks: f.tracks.iter().map(|t| t.0).collect(),
                gain_db: f.channel.gain.db(),
                pan: i64::from(f.channel.pan.get()),
                muted: f.muted,
                inserts: slots_file(&f.channel.inserts),
                output: f.output.map(|id| id.0),
            };
            serde_json::to_value(file).expect("a folder always serializes")
        })
        .collect()
}

pub(super) fn folded_file(doc: &Doc, folded: &BTreeSet<FolderId>) -> Vec<u32> {
    (folded.iter())
        .filter(|id| doc.folder(**id).is_some())
        .map(|id| id.0)
        .collect()
}

/// The folders as read, before their ids are checked: their inserts get ids with the others'.
pub(super) fn folders_of(values: Vec<serde_json::Value>) -> Vec<Arc<Folder>> {
    (values.into_iter())
        .filter_map(|v| serde_json::from_value::<FolderFile>(v).ok())
        .filter_map(|f| {
            let name = f.name.trim();
            (!name.is_empty()).then(|| {
                Arc::new(Folder {
                    id: FolderId(f.id),
                    name: name.to_owned(),
                    tracks: f.tracks.into_iter().map(TrackId).collect(),
                    channel: Channel {
                        gain: gain_of(f.gain_db),
                        pan: pan_of(f.pan),
                        inserts: inserts_of(f.inserts),
                    },
                    muted: f.muted,
                    output: f.output.map(FolderId),
                })
            })
        })
        .collect()
}

/// After the inserts have their ids: a folder whose id is `taken` by something else of the
/// song, or not below `next_id`, or another folder's, gets one from `next_id` (and its fold is
/// forgotten); then the folders are mended. Returns the folded ones.
pub(super) fn settle_folders(
    doc: &mut Doc,
    folded: Vec<u32>,
    taken: impl Fn(u32) -> bool,
) -> Option<BTreeSet<FolderId>> {
    let inserts: BTreeSet<u32> = (doc.tracks.iter().map(|t| &t.channel))
        .chain(doc.returns.iter().map(|r| &r.channel))
        .chain([&*doc.master])
        .chain(doc.folders.iter().map(|f| &f.channel))
        .flat_map(|c| c.inserts.iter().flatten().map(|i| i.id.0))
        .collect();
    let mut kept = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for f in &mut doc.folders {
        let id = f.id.0;
        if id < doc.next_id && !taken(id) && !inserts.contains(&id) && seen.insert(id) {
            if folded.contains(&id) {
                kept.insert(f.id);
            }
            continue;
        }
        let fresh = doc.next_id;
        doc.next_id = fresh.checked_add(1)?;
        Arc::make_mut(f).id = FolderId(fresh);
    }
    mend_folders(doc);
    kept.retain(|id| doc.folder(*id).is_some());
    Some(kept)
}
