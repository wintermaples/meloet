//! 「ノートを加工する」 (round 13 W5) for the AI link: strum, timing shake, transpose, upside down
//! and backwards on notes of a take.

use meloet_model::TakeId;
use meloet_protocol::{JITTER_MS_MAX, NoteShape, STRUM_MS_MAX, STRUM_MS_MIN, StrumFrom};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::json;

use super::{MAX_NOTES, Tools, done, done_value, failed, refusal_text};
use meloet_core::ai::{AiAsk, AiNoteEdit, AiRefusal};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrumFromArg {
    /// The highest note first (a down strum).
    Top,
    /// The lowest note first.
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShapeArg {
    /// In each chord (starts within a 64th note) the notes start `ms` apart; ends stay.
    Strum {
        #[schemars(range(min = 5, max = 200))]
        ms: u16,
        from: StrumFromArg,
    },
    /// Each start moves by a whole number of ms from -ms to +ms; lengths stay. The same
    /// `seed` shakes the same way.
    Jitter {
        #[schemars(range(min = 1, max = 50))]
        ms: u8,
        #[serde(default)]
        seed: u32,
    },
    /// The keys move together, stopping where the first would leave 0 to 127.
    Transpose {
        #[schemars(range(min = -127, max = 127))]
        semitones: i8,
    },
    /// Each key mirrored around the middle of the lowest and the highest.
    Mirror,
    /// Each start mirrored around the middle of the earliest and the latest; lengths stay.
    Reverse,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ShapeArgs {
    /// The take's id, as get_notes gives it; when no clip shows it now, nothing is done.
    pub take: u32,
    /// The notes' indexes in that take; leave out for every note of it.
    #[serde(default)]
    #[schemars(length(min = 1, max = 2000))]
    pub notes: Option<Vec<u32>>,
    pub shape: ShapeArg,
}

#[tool_router(router = shape_router, vis = "pub(super)")]
impl Tools {
    /// 「ノートを加工する」 on notes of a take (from get_notes), as one undo step: strum a
    /// chord, shake the timing, transpose, turn upside down or backwards. Starts stay inside
    /// the clip. Answers the clip's new take id.
    #[tool(annotations(
        title = "Shape notes",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn shape_notes(
        &self,
        Parameters(a): Parameters<ShapeArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let shape = match a.shape {
            ShapeArg::Strum { ms, from } => {
                if !(STRUM_MS_MIN..=STRUM_MS_MAX).contains(&ms) {
                    return Ok(failed(format!(
                        "a strum is {STRUM_MS_MIN} to {STRUM_MS_MAX} ms"
                    )));
                }
                let from = match from {
                    StrumFromArg::Top => StrumFrom::Top,
                    StrumFromArg::Bottom => StrumFrom::Bottom,
                };
                NoteShape::Strum { ms, from }
            }
            ShapeArg::Jitter { ms, seed } => {
                if !(1..=JITTER_MS_MAX).contains(&ms) {
                    return Ok(failed(format!("a shake is 1 to {JITTER_MS_MAX} ms")));
                }
                NoteShape::Jitter { ms, seed }
            }
            ShapeArg::Transpose { semitones } => NoteShape::Transpose { semitones },
            ShapeArg::Mirror => NoteShape::Mirror,
            ShapeArg::Reverse => NoteShape::Reverse,
        };
        let read = check!(self.read().await);
        let found = (read.song.doc.tracks.iter())
            .flat_map(|t| t.clips.iter())
            .find(|c| c.is_keys() && c.active_take().take.id == TakeId(a.take));
        let Some(clip) = found else {
            return Ok(failed(refusal_text(&AiRefusal::NoSuchTake(a.take))));
        };
        let count = clip.active_take().take.notes.len() as u32;
        let notes = match a.notes {
            Some(notes) if notes.is_empty() || notes.len() > MAX_NOTES => {
                return Ok(failed(format!("give 1 to {MAX_NOTES} note indexes")));
            }
            Some(notes) => {
                if let Some(&bad) = notes.iter().find(|&&i| i >= count) {
                    return Ok(failed(refusal_text(&AiRefusal::NoSuchNote(bad))));
                }
                notes
            }
            None if count == 0 => return Ok(failed("the take has no notes")),
            None => (0..count).collect(),
        };
        let clip_id = clip.id;
        let ask = AiAsk::EditNotes {
            take: a.take,
            notes,
            edit: AiNoteEdit::Shape(shape),
        };
        let d = check!(self.ask(ask).await);
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let now = after
            .song
            .doc
            .clip(clip_id)
            .map(|(_, c)| c.active_take().take.id.0);
        value["clip"] = json!(clip_id.0);
        value["take"] = json!(now);
        Ok(done(format!("Done: shape the notes.\n{value}"), value))
    }
}
