//! 「パンチ」 for the AI link: a recording range apart from the loop, inside which
//! alone what is played or sung is recorded. The song keeps it, but it is no undo step.

use meloet_core::ai::AiSong;
use meloet_model::TempoMap;
use meloet_protocol::{Command, TransportCommand};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, failed};
use crate::song::{self, Place};

/// 「パンチ」 as song_overview and set_punch give it.
pub(crate) fn punch_value(read: &AiSong) -> Value {
    let session = &read.song.session;
    let map = TempoMap::new(&read.song.doc.timeline);
    json!({
        "on": session.punch_on,
        "start": session.punch_range.map(|r| song::place(&map, r.start())),
        "end": session.punch_range.map(|r| song::place(&map, r.end())),
    })
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct PunchArgs {
    /// true: a recording keeps only what is played or sung inside the range.
    pub on: bool,
    /// Where the range starts. Give it with `end` to set the range (needed the first time).
    #[serde(default)]
    pub start: Option<Place>,
    /// Where the range ends.
    #[serde(default)]
    pub end: Option<Place>,
}

#[tool_router(router = punch_router, vis = "pub(super)")]
impl Tools {
    /// Turns 「パンチ」 on or off and sets its recording range: while on, only what is played
    /// or sung inside the range is recorded, on keys and vocal tracks. Saved with the song,
    /// but no undo step (as the loop's switch). Not inside a batch.
    #[tool(annotations(
        title = "Set punch",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_punch(
        &self,
        Parameters(a): Parameters<PunchArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let session = &read.song.session;
        let range = match (&a.start, &a.end) {
            (None, None) => None,
            (Some(s), Some(e)) => {
                let (s, e) = (
                    check!(s.tick(&map).map_err(failed)),
                    check!(e.tick(&map).map_err(failed)),
                );
                if e <= s {
                    return Ok(failed("`end` must be after `start`"));
                }
                Some((s, e))
            }
            _ => return Ok(failed("give `start` and `end` together")),
        };
        if a.on && range.is_none() && session.punch_range.is_none() {
            return Ok(failed(
                "the song has no punch range yet; give `start` and `end`",
            ));
        }
        let same_range = range.is_none_or(|(s, e)| {
            session
                .punch_range
                .is_some_and(|r| (r.start(), r.end()) == (s, e))
        });
        if same_range && session.punch_on == a.on {
            return Ok(self.no_change().await);
        }
        if let Some((start, end)) = range.filter(|_| !same_range) {
            // The range turns the punch on.
            check!(
                self.ask_screen(Command::Transport(TransportCommand::SetPunchRange {
                    start,
                    end
                }))
                .await
            );
        }
        let now = check!(self.read().await);
        if now.song.session.punch_on != a.on {
            check!(
                self.ask_screen_when(Command::Transport(TransportCommand::TogglePunch), a.on)
                    .await
            );
        }
        let after = check!(self.read().await);
        let value = json!({
            "changed": true,
            "step": null,
            "undo_steps": after.undo_count,
            "punch": punch_value(&after),
        });
        Ok(done(
            format!("Done: set the punch (no undo step).\n{value}"),
            value,
        ))
    }
}
