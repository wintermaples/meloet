//! The AI help record (round 14 N7): who made what in the song, as meloet's own box shows it.

use meloet_core::aihelp::record_view;
use meloet_model::Language;
use meloet_protocol::{AiCounts, AiValueKind};
use rmcp::model::CallToolResult;
use rmcp::{ErrorData as McpError, tool, tool_router};
use serde_json::{Value, json};

use super::{Tools, done};
use crate::trackref::id_text;

fn counts(c: &AiCounts) -> Value {
    json!({
        "person": c.person,
        "ai": c.ai,
        "ai_then_person": c.ai_edited,
        "person_then_ai": c.person_ai_edited,
    })
}

#[tool_router(router = aihelp_router, vis = "pub(super)")]
impl Tools {
    /// Who made what in the song. meloet marks what these tools change as made by AI, and
    /// what the person then changes as made by both. Counts of notes (per track), clips,
    /// lyric lines, automation lanes, effects and values set by AI, and the note on the
    /// use of AI an export can write. The marks cannot be set.
    #[tool(annotations(
        title = "Get AI help record",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn get_ai_record(&self) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let doc = &read.song.doc;
        let view = record_view(doc, Language::En);
        let tracks: Vec<Value> = (view.tracks.iter().zip(&doc.tracks).enumerate())
            .map(|(i, (t, track))| {
                json!({
                    "track": i + 1,
                    "track_id": id_text(track.id),
                    "name": track.name,
                    "vocal": t.vocal,
                    "notes": counts(&t.notes),
                    "clips": counts(&t.clips),
                    "automation_lanes": counts(&t.lanes),
                })
            })
            .collect();
        let values: Vec<Value> = (view.values.iter())
            .map(|g| {
                let (kind, effect) = match g.kind {
                    AiValueKind::Volume => ("volume", None),
                    AiValueKind::Pan => ("pan", None),
                    AiValueKind::Send => ("send", None),
                    AiValueKind::Effect { effect } => ("effect_value", Some(effect)),
                    AiValueKind::Instrument => ("sound", None),
                    AiValueKind::Tempo => ("tempo", None),
                    AiValueKind::Meter => ("meter", None),
                };
                json!({
                    "kind": kind,
                    "effect": effect,
                    "ai": g.ai,
                    "ai_then_person": g.ai_edited,
                })
            })
            .collect();
        let value = json!({
            "notes": counts(&view.notes),
            "vocal_clips": counts(&view.vocal_clips),
            "lyric_lines": counts(&view.lyrics),
            "automation_lanes": counts(&view.lanes),
            "effects": counts(&view.effects),
            "values_set_by_ai": values,
            "tracks": tracks,
            "note_en": view.text,
            "note_ja": record_view(doc, Language::Ja).text,
        });
        let n = &view.notes;
        let summary = format!(
            "Notes: {} by the person, {} by AI, {} by AI then changed by the person, {} by the \
             person then changed by AI.\n{value}",
            n.person, n.ai, n.ai_edited, n.person_ai_edited
        );
        Ok(done(summary, value))
    }
}
