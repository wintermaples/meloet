//! Folders for the AI link: tracks put together under a folder row, whose bus
//! strip sits between them and the master. The mixer's tools name a folder's strip by
//! `bus: {"folder": …}`; these make, undo, rename and fill folders.

use std::borrow::Cow;
use std::sync::Arc;

use meloet_core::ai::AiSong;
use meloet_model::{Folder, FolderId, TrackId};
use meloet_protocol::{Command, TracksCommand};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, done_value, failed, name_ok, track_of};
use crate::trackref::{TrackRef, id_text};

/// A folder, by its id (`3`) or its name (`"Drums"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderRef {
    Id(u32),
    Name(String),
}

const FORMS: &str = "a folder is its id (like 3) or its name (like \"Drums\"), as get_mixer \
    lists the folders";

impl<'de> Deserialize<'de> for FolderRef {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<FolderRef, D::Error> {
        match Value::deserialize(d)? {
            Value::Number(n) => (n.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .map(FolderRef::Id)
                .ok_or_else(|| serde::de::Error::custom(FORMS)),
            Value::String(name) if !name.trim().is_empty() && name.len() <= 256 => {
                Ok(FolderRef::Name(name.trim().to_owned()))
            }
            _ => Err(serde::de::Error::custom(FORMS)),
        }
    }
}

impl schemars::JsonSchema for FolderRef {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "FolderRef".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A folder: its id (like 3) or its name (like \"Drums\"), as get_mixer \
                lists them under `folders`.",
            "anyOf": [
                { "type": "integer", "minimum": 1 },
                { "type": "string", "minLength": 1, "maxLength": 256 }
            ]
        })
    }
}

/// The folder `folder` names in what was read: by id, else by its name (as written, then
/// in any case when only one folder has it so). A name several folders have, as written or
/// in any case, names none.
pub(super) fn folder_of<'a>(
    read: &'a AiSong,
    folder: &FolderRef,
) -> Result<&'a Arc<Folder>, CallToolResult> {
    let folders = &read.song.doc.folders;
    let found = match folder {
        FolderRef::Id(id) => read.song.doc.folder(FolderId(*id)),
        FolderRef::Name(name) => {
            let mut same = folders.iter().filter(|f| f.name == *name);
            match (same.next(), same.next()) {
                (Some(f), None) => Some(f),
                (Some(_), Some(_)) => {
                    return Err(failed(format!(
                        "several folders are called \"{name}\"; give the id of one (get_mixer)"
                    )));
                }
                (None, _) => {
                    let lower = name.to_lowercase();
                    let mut same = folders.iter().filter(|f| f.name.to_lowercase() == lower);
                    match (same.next(), same.next()) {
                        (Some(_), Some(_)) => {
                            return Err(failed(format!(
                                "several folders are called \"{name}\" in some case; give the \
                                 id of one (get_mixer)"
                            )));
                        }
                        (one, _) => one,
                    }
                }
            }
        }
    };
    found.ok_or_else(|| {
        let shown = match folder {
            FolderRef::Id(id) => format!("{id}"),
            FolderRef::Name(name) => format!("\"{name}\""),
        };
        failed(format!(
            "the song has no folder {shown}; get_mixer lists the folders"
        ))
    })
}

/// The folder a track is in, as the answers name it, or null.
pub(super) fn track_folder(read: &AiSong, track: TrackId) -> Value {
    match read.song.doc.folder_of(track) {
        Some(f) => json!({ "id": f.id.0, "name": f.name }),
        None => Value::Null,
    }
}

/// The numbers (from 1) and ids of the tracks of `ids`, in the order of the song.
fn numbers_and_ids(read: &AiSong, ids: &[TrackId]) -> (Vec<u32>, Vec<String>) {
    (read.song.doc.tracks.iter().enumerate())
        .filter(|(_, t)| ids.contains(&t.id))
        .map(|(i, t)| (i as u32 + 1, id_text(t.id)))
        .unzip()
}

/// A folder's strip in get_mixer: `v` has its channel already.
pub(super) fn add_folder(read: &AiSong, f: &Folder, v: &mut Value) {
    let doc = &read.song.doc;
    let session = &read.song.session;
    let (numbers, ids) = numbers_and_ids(read, &f.tracks);
    v["bus"] = json!({ "folder": f.id.0 });
    v["id"] = json!(f.id.0);
    v["name"] = json!(f.name);
    v["muted"] = json!(f.muted);
    v["soloed"] = json!(f.tracks.iter().all(|t| session.soloed.contains(t)));
    v["folded"] = json!(session.folded_folders.contains(&f.id));
    v["tracks"] = json!(numbers);
    v["track_ids"] = json!(ids);
    v["output"] = match f.output.and_then(|id| doc.folder(id)) {
        Some(to) => json!({ "folder": to.name, "folder_id": to.id.0 }),
        None => json!("master"),
    };
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct GroupArgs {
    /// The tracks (numbers or ids), none in a folder yet. The folder's row goes right above
    /// the first; the others come up right below it, in their order.
    #[schemars(length(min = 1, max = 1024))]
    pub tracks: Vec<TrackRef>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct FolderArgs {
    pub folder: FolderRef,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct RenameFolderArgs {
    pub folder: FolderRef,
    /// 1 to 64 characters.
    #[schemars(length(min = 1, max = 64))]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct TrackFolderArgs {
    pub track: TrackRef,
    /// The folder the track goes into (right below its last track), or null to take the
    /// track out of its folder (it goes right below the folder's last track).
    pub folder: Option<FolderRef>,
}

#[tool_router(router = folders_router, vis = "pub(super)")]
impl Tools {
    /// Puts tracks into a new folder, as one undo step: its row goes right above the first
    /// track and the others come right below it. The folder's bus strip (get_mixer
    /// `folders`) then takes their sound to the master; name it in mixer tools as
    /// `bus: {"folder": id}`.
    #[tool(annotations(
        title = "Group tracks into a folder",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn group_tracks(
        &self,
        Parameters(a): Parameters<GroupArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if a.tracks.is_empty() {
            return Ok(failed("give 1 or more tracks"));
        }
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let mut ids: Vec<u32> = Vec::with_capacity(a.tracks.len());
        for r in &a.tracks {
            let t = check!(track_of(&read, *r));
            if let Some(f) = doc.folder_of(t.id) {
                return Ok(failed(format!(
                    "track {r} \"{}\" is in the folder \"{}\" already; take it out with \
                     set_track_folder first",
                    t.name, f.name
                )));
            }
            if !ids.contains(&t.id.0) {
                ids.push(t.id.0);
            }
        }
        if doc.folders.len() >= meloet_model::folders::MAX_FOLDERS {
            return Ok(failed(format!(
                "the song has {} folders, as many as it can",
                meloet_model::folders::MAX_FOLDERS
            )));
        }
        let first = TrackId(ids[0]);
        let d = check!(
            self.ask_screen(Command::Tracks(TracksCommand::GroupTracks { tracks: ids }))
                .await
        );
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        value["folder"] = match after.song.doc.folder_of(first) {
            Some(f) => {
                let mut v = json!({});
                add_folder(&after, f, &mut v);
                v
            }
            None => Value::Null,
        };
        Ok(done(format!("Done: group the tracks.\n{value}"), value))
    }

    /// Takes a folder away, as one undo step: its tracks stay where they are and go to the
    /// master again. Its bus strip goes, with its effects.
    #[tool(annotations(
        title = "Ungroup folder",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn ungroup_folder(
        &self,
        Parameters(a): Parameters<FolderArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let folder = check!(folder_of(&read, &a.folder)).id.0;
        Ok(self
            .screen(Command::Tracks(TracksCommand::UngroupFolder { folder }))
            .await)
    }

    /// Gives a folder another name, as one undo step.
    #[tool(annotations(
        title = "Rename folder",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn rename_folder(
        &self,
        Parameters(a): Parameters<RenameFolderArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let name = check!(name_ok(&a.name));
        let read = check!(self.read().await);
        let f = check!(folder_of(&read, &a.folder));
        if f.name == name {
            return Ok(self.no_change().await);
        }
        let folder = f.id.0;
        Ok(self
            .screen(Command::Tracks(TracksCommand::RenameFolder {
                folder,
                name,
            }))
            .await)
    }

    /// Puts a track into a folder (right below the folder's last track) or, with `folder`
    /// null, takes it out of its folder (right below that folder's last track), as one undo
    /// step. A folder left with no track goes.
    #[tool(annotations(
        title = "Set track folder",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_track_folder(
        &self,
        Parameters(a): Parameters<TrackFolderArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let track = check!(track_of(&read, a.track)).id;
        let was = doc.folder_of(track).map(|f| f.id);
        let into = match &a.folder {
            Some(f) => Some(check!(folder_of(&read, f)).id),
            None => None,
        };
        if was == into {
            return Ok(self.no_change().await);
        }
        // Right below the last track of the folder it goes into, or of the one it leaves,
        // counted in the tracks without it.
        let near = into.or(was).and_then(|id| doc.folder(id));
        let others: Vec<TrackId> = (doc.tracks.iter().map(|t| t.id))
            .filter(|&t| t != track)
            .collect();
        let last = near.and_then(|f| others.iter().rposition(|t| f.tracks.contains(t)));
        let to = match last {
            Some(at) => at + 1,
            // It was the folder's only track: it stays where it is.
            None => (doc.tracks.iter()).position(|t| t.id == track).unwrap_or(0),
        };
        let command = Command::Tracks(TracksCommand::PlaceTrack {
            track: track.0,
            to: to as u32,
            folder: into.map(|f| f.0),
        });
        let d = check!(self.ask_screen(command).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        value["folder"] = track_folder(&after, track);
        value["track"] = json!(
            after
                .song
                .doc
                .tracks
                .iter()
                .position(|t| t.id == track)
                .map(|i| i + 1)
        );
        value["track_id"] = json!(id_text(track));
        Ok(done(
            format!("Done: set the track's folder.\n{value}"),
            value,
        ))
    }
}
