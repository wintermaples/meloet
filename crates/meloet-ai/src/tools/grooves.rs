//! Grooves for the AI link: the built-in ones, those taken out of a clip and
//! kept in the song, and 「ノリの親」, the track whose notes others are pulled toward.
//! quantize_notes takes one as `groove`.

use meloet_core::ai::AiSong;
use meloet_model::ClipId;
use meloet_model::groove::{BuiltinGroove, Groove, GrooveChoice, GrooveId};
use meloet_protocol::{Command, NotesCommand};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, done_value, failed, track_of};
use crate::trackref::{TrackRef, id_text};

const STORED: &str = "stored:";

/// What quantize_notes' `groove` names.
pub(super) fn groove_choice(read: &AiSong, text: &str) -> Result<GrooveChoice, CallToolResult> {
    let text = text.trim();
    if text == "grid" {
        return Ok(GrooveChoice::Grid);
    }
    if text == "parent" {
        if read.song.doc.groove_parent().is_none() {
            return Err(failed(
                "no track is 「ノリの親」; mark one with set_groove_parent first",
            ));
        }
        return Ok(GrooveChoice::Parent);
    }
    if let Some(b) = BuiltinGroove::from_id(text) {
        return Ok(GrooveChoice::Builtin(b));
    }
    let stored = (text.strip_prefix(STORED))
        .and_then(|id| id.parse().ok())
        .map(GrooveId)
        .filter(|&id| read.song.doc.grooves.get(id).is_some());
    stored.map(GrooveChoice::Stored).ok_or_else(|| {
        failed(format!(
            "there is no groove \"{text}\"; give \"grid\", \"parent\", a built-in one or \
             \"stored:<id>\" from list_grooves"
        ))
    })
}

fn groove_value(groove: &Groove) -> Value {
    let cells: Vec<Value> = (groove.slots().iter())
        .map(|s| json!({ "shift_ticks": s.shift, "velocity": s.velocity }))
        .collect();
    json!({ "step_ticks": groove.step(), "cells": cells })
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ClipArgs {
    /// A keys clip's id: its notes' timing and velocities become the groove.
    pub clip: u32,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct GrooveIdArgs {
    /// A kept groove's id (list_grooves `stored`).
    pub id: u32,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ParentArgs {
    /// The track (number or id) the notes of others are pulled toward with groove
    /// "parent"; null: none.
    pub track: Option<TrackRef>,
}

#[tool_router(router = grooves_router, vis = "pub(super)")]
impl Tools {
    /// The grooves quantize_notes can pull notes toward (its `groove`): the built-in ones,
    /// those kept in the song (as "stored:<id>"), and "parent", the notes of the track marked
    /// 「ノリの親」. Each with its step and, per cell, the shift in ticks and the velocity.
    #[tool(annotations(title = "List grooves", read_only_hint = true, open_world_hint = false))]
    async fn list_grooves(&self) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let builtin: Vec<Value> = BuiltinGroove::all()
            .map(|b| {
                let mut v = groove_value(&b.groove());
                v["groove"] = json!(b.id());
                v
            })
            .collect();
        let stored: Vec<Value> = (doc.grooves.stored.iter())
            .map(|g| {
                let mut v = groove_value(&g.groove);
                v["groove"] = json!(format!("{STORED}{}", g.id.0));
                v["id"] = json!(g.id.0);
                v["name"] = json!(g.name);
                v
            })
            .collect();
        let parent = doc.groove_parent().and_then(|id| {
            let at = doc.tracks.iter().position(|t| t.id == id)?;
            Some(json!({ "track": at + 1, "track_id": id_text(id) }))
        });
        let value = json!({ "builtin": builtin, "stored": stored, "parent": parent });
        Ok(done(value.to_string(), value))
    }

    /// Takes the groove of a keys clip (where its notes are played against the quantize
    /// grid, and how hard) and keeps it in the song under the clip's name, as one undo step.
    /// Use it with quantize_notes' `groove: "stored:<id>"`.
    #[tool(annotations(
        title = "Extract groove",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn extract_groove(
        &self,
        Parameters(a): Parameters<ClipArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let Some((_, c)) = read.song.doc.clip(ClipId(a.clip)) else {
            return Ok(failed(super::refusal_text(
                &meloet_core::ai::AiRefusal::NoSuchClip(a.clip),
            )));
        };
        if !c.is_keys() {
            return Ok(failed(
                "the AI link takes grooves of keys clips only (a vocal clip's sounds are found \
                 later); the person can take it with 「ノリを取り出す」",
            ));
        }
        let had: Vec<GrooveId> = read.song.doc.grooves.stored.iter().map(|g| g.id).collect();
        let d = check!(
            self.ask_screen(Command::Notes(NotesCommand::ExtractGroove { clip: a.clip }))
                .await
        );
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let made = (after.song.doc.grooves.stored.iter()).find(|g| !had.contains(&g.id));
        value["groove"] = match made {
            Some(g) => {
                let mut v = groove_value(&g.groove);
                v["groove"] = json!(format!("{STORED}{}", g.id.0));
                v["id"] = json!(g.id.0);
                v["name"] = json!(g.name);
                v
            }
            None => Value::Null,
        };
        Ok(done(format!("Done: extract the groove.\n{value}"), value))
    }

    /// Deletes a groove kept in the song, as one undo step.
    #[tool(annotations(
        title = "Delete groove",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn delete_groove(
        &self,
        Parameters(a): Parameters<GrooveIdArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        if read.song.doc.grooves.get(GrooveId(a.id)).is_none() {
            return Ok(failed(format!(
                "the song keeps no groove {}; call list_grooves",
                a.id
            )));
        }
        Ok(self
            .screen(Command::Notes(NotesCommand::DeleteGroove { id: a.id }))
            .await)
    }

    /// Marks the track whose notes others are pulled toward by quantize_notes with groove
    /// "parent" (「ノリの親」), or none, as one undo step.
    #[tool(annotations(
        title = "Set groove parent",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_groove_parent(
        &self,
        Parameters(a): Parameters<ParentArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let track = match a.track {
            Some(r) => Some(check!(track_of(&read, r)).id),
            None => None,
        };
        if read.song.doc.groove_parent() == track {
            return Ok(self.no_change().await);
        }
        let command = Command::Notes(NotesCommand::SetGrooveParent {
            track: track.map(|t| t.0),
        });
        Ok(self.screen(command).await)
    }
}
