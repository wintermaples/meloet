//! Where sound goes, for the AI link: the returns C to H and where a send is
//! taken, where a track or a folder's bus goes, and what a compressor or
//! a gate listens to (「何の音で下げるか」).

use meloet_core::ai::AiSong;
use meloet_model::mixer::{can_listen, track_output};
use meloet_model::{Bus, OutTo, StripId, Track};
use meloet_protocol::{Command, EffectsCommand, InsertRef, MixerCommand, OutputRef};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::folders::{FolderRef, folder_of};
use super::mixer::{SendArg, return_name, send_bus, slot_of, strip_ref};
use super::{Tools, done, done_value, failed, track_of};
use crate::trackref::{TrackRef, id_text};

fn bus_of(send: SendArg) -> Bus {
    Bus::from_index(send as usize).expect("a to h are returns")
}

/// The key of each compressor and gate of a track, in its entry of get_mixer's `inserts`.
pub(super) fn add_track_routing(read: &AiSong, t: &Track, v: &mut Value) {
    let Some(inserts) = v["inserts"].as_array_mut() else {
        return;
    };
    for entry in inserts {
        let Some(slot) = entry["slot"].as_u64().and_then(|s| s.checked_sub(1)) else {
            continue;
        };
        let Some(insert) = t
            .channel
            .inserts
            .get(slot as usize)
            .and_then(|i| i.as_ref())
        else {
            continue;
        };
        if !insert.kind().is_some_and(|k| k.takes_key()) {
            continue;
        }
        let key = insert.key.and_then(|k| {
            let at = read.song.doc.tracks.iter().position(|t| t.id == k)?;
            Some(json!({ "track": at + 1, "track_id": id_text(k) }))
        });
        entry["listens_to"] = key.unwrap_or_else(|| json!("this track"));
    }
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct RemoveReturnArgs {
    /// "c" to "h": a return the song has beside A and B, which always stay.
    pub send: SendArg,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct SendPreArgs {
    pub track: TrackRef,
    /// The return the send goes to: "a" to "h".
    pub send: SendArg,
    /// true: taken before the track's fader and pan (after its effects), so the fader does
    /// not change it; false: after them (the default of a new send).
    pub before_fader: bool,
}

/// Where a strip's sound goes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum OutputArg {
    /// "master".
    Master(MasterArg),
    /// A folder's bus: `{"folder": <id or name>}`.
    Folder { folder: FolderRef },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MasterArg {
    Master,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct OutputArgs {
    /// The track whose sound goes elsewhere (number or id). Give this or `folder`.
    #[serde(default)]
    pub track: Option<TrackRef>,
    /// The folder whose bus goes elsewhere. Give this or `track`.
    #[serde(default)]
    pub folder: Option<FolderRef>,
    /// "master", or `{"folder": <id or name>}`.
    pub to: OutputArg,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct KeyArgs {
    pub track: TrackRef,
    /// The insert slot (1 to 4) that holds the compressor, the gate, the multiband
    /// compressor or the dynamic EQ.
    #[schemars(range(min = 1, max = 4))]
    pub slot: u32,
    /// The track (number or id) whose sound, after its fader, pushes this track's sound down
    /// (like a kick ducking a bass); null: the track's own sound.
    pub listen_to: Option<TrackRef>,
}

#[tool_router(router = routing_router, vis = "pub(super)")]
impl Tools {
    /// Adds a return on the first free letter (C to H), at 0 dB with no effects, as one undo
    /// step; send to it with set_send. Answers the return's `bus` ("return_c" …).
    #[tool(annotations(
        title = "Add return",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn add_return(&self) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let had: Vec<Bus> = read.song.doc.returns.lettered().map(|(b, _)| b).collect();
        if had.len() >= meloet_model::MAX_RETURNS {
            return Ok(failed(format!(
                "the song has {} returns, as many as it can",
                meloet_model::MAX_RETURNS
            )));
        }
        let d = check!(
            self.ask_screen(Command::Mixer(MixerCommand::AddReturn))
                .await
        );
        let after = check!(self.read().await);
        let added = (after.song.doc.returns.lettered())
            .map(|(b, _)| b)
            .find(|b| !had.contains(b));
        let mut value = done_value(&d);
        value["bus"] = json!(added.map(return_name));
        value["send"] = json!(added.map(|b| b.letter().to_ascii_lowercase().to_string()));
        Ok(done(format!("Done: add a return.\n{value}"), value))
    }

    /// Deletes a return (C to H) with its effects, every send to it and the lanes of those
    /// sends, as one undo step. Returns A and B always stay.
    #[tool(annotations(
        title = "Remove return",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn remove_return(
        &self,
        Parameters(a): Parameters<RemoveReturnArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let bus = bus_of(a.send);
        if matches!(bus, Bus::A | Bus::B) {
            return Ok(failed("returns A and B always stay; only C to H can go"));
        }
        let read = check!(self.read().await);
        if !read.song.doc.returns.has(bus) {
            return Ok(failed(format!(
                "the song has no return {}; get_mixer lists its returns",
                bus.letter()
            )));
        }
        let bus = send_bus(bus);
        Ok(self
            .screen(Command::Mixer(MixerCommand::RemoveReturn { bus }))
            .await)
    }

    /// Takes a track's send to a return before its fader and pan (after its effects) or
    /// after them, as one undo step. get_mixer lists them in `sends_before_fader`.
    #[tool(annotations(
        title = "Set send before fader",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_send_pre(
        &self,
        Parameters(a): Parameters<SendPreArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let t = check!(track_of(&read, a.track));
        let bus = bus_of(a.send);
        if !read.song.doc.returns.has(bus) {
            return Ok(failed(format!(
                "the song has no return {}; get_mixer lists its returns",
                bus.letter()
            )));
        }
        if t.sends_pre[bus.index()] == a.before_fader {
            return Ok(self.no_change().await);
        }
        let command = Command::Mixer(MixerCommand::SetSendPre {
            track: t.id.0,
            bus: send_bus(bus),
            pre: a.before_fader,
        });
        Ok(self.screen(command).await)
    }

    /// Chooses where a track's sound (after its fader, pan and sends) or a folder's bus goes:
    /// the master or a folder's bus, as one undo step. The track stays in its folder row.
    /// A way that would bring a bus its own sound back is refused.
    #[tool(annotations(
        title = "Set output",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_output(
        &self,
        Parameters(a): Parameters<OutputArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let (to, model_to) = match &a.to {
            OutputArg::Master(_) => (OutputRef::Master, OutTo::Master),
            OutputArg::Folder { folder } => {
                let f = check!(folder_of(&read, folder));
                (OutputRef::Folder { id: f.id.0 }, OutTo::Folder(f.id))
            }
        };
        let (now, command) = match (a.track, &a.folder) {
            (Some(track), None) => {
                let t = check!(track_of(&read, track));
                let now = track_output(doc, t.id);
                (
                    now,
                    Command::Mixer(MixerCommand::SetTrackOutput { track: t.id.0, to }),
                )
            }
            (None, Some(folder)) => {
                let f = check!(folder_of(&read, folder));
                if model_to == OutTo::Folder(f.id) {
                    return Ok(failed("a folder's bus cannot go to itself"));
                }
                let now = Some(f.output.map_or(OutTo::Master, OutTo::Folder));
                (
                    now,
                    Command::Mixer(MixerCommand::SetFolderOutput { folder: f.id.0, to }),
                )
            }
            _ => return Ok(failed("give `track` or `folder`, one of them")),
        };
        if now == Some(model_to) {
            return Ok(self.no_change().await);
        }
        Ok(self.screen(command).await)
    }

    /// Chooses what a compressor, gate, multiband compressor or dynamic EQ of a track listens
    /// to (sidechain): another track's sound after its fader, or its own (null). One undo
    /// step. get_mixer shows it as `listens_to` on the insert.
    #[tool(annotations(
        title = "Set effect key (sidechain)",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_effect_key(
        &self,
        Parameters(a): Parameters<KeyArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let slot = check!(slot_of(a.slot));
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let t = check!(track_of(&read, a.track));
        let strip = StripId::Track(t.id);
        let Some(insert) = doc.insert(strip, slot) else {
            return Ok(failed("that insert slot is empty"));
        };
        if !insert.kind().is_some_and(|k| k.takes_key()) {
            return Ok(failed(
                "only a built-in compressor, gate, multiband compressor or dynamic EQ can \
                 listen to another track",
            ));
        }
        let source = match a.listen_to {
            Some(r) => {
                let s = check!(track_of(&read, r));
                if !can_listen(doc, t.id, s.id) {
                    return Ok(failed(format!(
                        "track {r} cannot be listened to here: it is this track, or its sound \
                         comes through this track"
                    )));
                }
                Some(s.id)
            }
            None => None,
        };
        if insert.key == source {
            return Ok(self.no_change().await);
        }
        let insert = InsertRef {
            strip: strip_ref(strip),
            slot: slot as u8,
        };
        let command = Command::Effects(EffectsCommand::SetKey {
            insert,
            source: source.map(|s| s.0),
        });
        Ok(self.screen(command).await)
    }
}
