//! 「AI に見せる」 (round 14 AI4; docs/architecture.md 27-39): what the person pointed at in
//! meloet, for "this part" in what they write to the AI.

use meloet_core::ai::{AiAnswer, AiAsk, AiSong};
use meloet_core::ai_point::AiPointed;
use meloet_model::{TempoMap, TrackId};
use meloet_protocol::{PluginSlotRef, StripRef};
use rmcp::model::CallToolResult;
use rmcp::{ErrorData as McpError, tool, tool_router};
use serde_json::{Value, json};

use super::{Tools, closing, done, failed, refusal_text};
use crate::song::{key_name, place};
use crate::trackref::id_text;

/// The track of `id` as the tools name it: its number now (null when it was deleted since)
/// and its id.
fn track_value(read: &AiSong, id: TrackId) -> Value {
    let at = read.song.doc.tracks.iter().position(|t| t.id == id);
    json!({
        "track": at.map(|i| i + 1),
        "track_id": id_text(id),
        "name": at.map(|i| read.song.doc.tracks[i].name.clone()),
    })
}

fn strip_value(read: &AiSong, strip: StripRef) -> Value {
    match strip {
        StripRef::Track { id } => track_value(read, TrackId(id)),
        StripRef::Master => json!({ "bus": "master" }),
        StripRef::Return { bus } => {
            let letter = serde_json::to_value(bus).unwrap_or_default();
            json!({ "bus": format!("return_{}", letter.as_str().unwrap_or("?")) })
        }
        StripRef::Folder { id } => json!({ "folder": id }),
    }
}

fn params_value(read: &AiSong, p: &meloet_core::ai_point::AiPointedParams) -> Value {
    let mut value = match p.slot {
        PluginSlotRef::Insert { insert } => {
            let mut v = strip_value(read, insert.strip);
            v["slot"] = json!(insert.slot + 1);
            v
        }
        PluginSlotRef::Instrument { track } => {
            let mut v = track_value(read, TrackId(track));
            v["instrument"] = json!(true);
            v
        }
    };
    if let Some(kind) = p.effect {
        value["effect"] = json!(kind.name());
    }
    match (p.effect, p.row, &p.param) {
        (Some(_), Some(row), Some(name)) => value["param"] = json!({ "index": row, "name": name }),
        (None, Some(row), _) => value["param"] = json!({ "id": row }),
        _ => {}
    }
    value
}

/// The answer of `get_pointed`, with places as the song's tempo map says them now.
pub(super) fn pointed_value(read: &AiSong, p: &AiPointed) -> Value {
    let map = TempoMap::new(&read.song.doc.timeline);
    let span = |start: i64| -> Value {
        match u64::try_from(start) {
            Ok(tick) => place(&map, tick),
            Err(_) => json!({ "tick": start }),
        }
    };
    let clips: Vec<Value> = (p.clips.iter())
        .map(|c| {
            let mut v = track_value(read, c.track);
            v["clip"] = json!(c.clip.0);
            v["start"] = place(&map, c.start);
            v["end"] = place(&map, c.end);
            v["still_there"] = json!(read.song.doc.clip(c.clip).is_some());
            v
        })
        .collect();
    let notes = p.notes.as_ref().map(|n| {
        let list: Vec<Value> = (n.notes.iter())
            .map(|x| {
                json!({
                    "index": x.index,
                    "start": x.start,
                    "at": span(x.start)["at"],
                    "length": x.length,
                    "key": x.key,
                    "name": key_name(x.key),
                    "velocity": x.velocity,
                })
            })
            .collect();
        let shown_now =
            (read.song.doc.clip(n.clip)).map(|(_, c)| c.active_take().take.id == n.take);
        json!({
            "clip": n.clip.0,
            "take": n.take.0,
            "take_shown_now": shown_now.unwrap_or(false),
            "total": n.total,
            "cut": n.total > n.notes.len(),
            "notes": list,
        })
    });
    let range = match &p.notes {
        Some(n) if !n.notes.is_empty() => {
            let from = n.notes.iter().map(|x| x.start).min().unwrap_or(0);
            let to = (n.notes.iter())
                .map(|x| x.start + x.length as i64)
                .max()
                .unwrap_or(0);
            Some(json!({ "from": span(from), "to": span(to) }))
        }
        _ if !p.clips.is_empty() => {
            let from = p.clips.iter().map(|c| c.start).min().unwrap_or(0);
            let to = p.clips.iter().map(|c| c.end).max().unwrap_or(0);
            Some(json!({ "from": place(&map, from), "to": place(&map, to) }))
        }
        _ => None,
    };
    json!({
        "pointed": true,
        "note": p.note,
        "seconds_ago": p.seconds_ago,
        "song_changed_since": p.changed_since,
        "range": range,
        "track": p.track.map(|t| track_value(read, t)),
        "clips": clips,
        "notes": notes,
        "params": p.params.as_ref().map(|x| params_value(read, x)),
        "position": place(&map, p.position),
        "loop": p.loop_range.map(|r| json!({
            "on": p.loop_on,
            "from": place(&map, r.start()),
            "to": place(&map, r.end()),
        })),
        "recent_steps": p.steps,
    })
}

#[tool_router(router = pointed_router, vis = "pub(super)")]
impl Tools {
    /// What the person pointed at with 「AI に見せる」 in meloet, for "this" or "here":
    /// their note, the range, the selected track, clips and notes, the effect or plugin of
    /// the parameters panel, the play line, the loop, their newest steps. Kept as when
    /// pointed: when `song_changed_since`, read again before writing. `pointed: false`:
    /// nothing pointed at.
    #[tool(annotations(
        title = "Get what the person points at",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn get_pointed(&self) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let pointed = match check!(self.answer(AiAsk::Pointed).await) {
            AiAnswer::Pointed(p) => p,
            AiAnswer::Refused(r) => return Ok(failed(refusal_text(&r))),
            _ => return Ok(closing()),
        };
        let Some(pointed) = pointed else {
            let value = json!({ "pointed": false });
            return Ok(done(
                format!(
                    "The person has pointed at nothing: in meloet they select something and \
                     choose 「AI に見せる」.\n{value}"
                ),
                value,
            ));
        };
        let read = check!(self.read().await);
        let value = pointed_value(&read, &pointed);
        let note = match pointed.note.as_str() {
            "" => String::new(),
            n => format!(" Their note: \"{n}\"."),
        };
        Ok(done(
            format!(
                "What the person pointed at {} s ago.{note}\n{value}",
                pointed.seconds_ago
            ),
            value,
        ))
    }
}
