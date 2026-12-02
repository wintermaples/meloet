//! The 「歌詞」 lane for the AI link: lyric lines at places of the song, one at a
//! tick, each up to 80 characters.

use meloet_model::lyrics::{LAST_LINE_BARS, lyric_text};
use meloet_model::{LyricId, TempoMap};
use meloet_protocol::{Command, TimelineCommand, TimelineRef};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, done_value, failed};
use crate::song::{self, Place};
use meloet_core::ai::AiSong;

/// Characters `paste_lyrics` takes.
const MAX_PASTE: usize = 20_000;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct LyricsArgs {
    /// Only the lines that start from here on.
    #[serde(default)]
    pub from: Option<Place>,
    /// Only the lines that start before here.
    #[serde(default)]
    pub to: Option<Place>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AddLyricArgs {
    /// A place in the bar; the line goes to the head of that bar.
    pub at: Place,
    /// 1 to 80 characters (more are cut).
    #[schemars(length(min = 1, max = 400))]
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct SetLyricArgs {
    /// The line's id, as get_lyrics gives it.
    pub id: u32,
    #[schemars(length(min = 1, max = 400))]
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct MoveLyricArgs {
    pub id: u32,
    /// Where it goes, exactly (not snapped). A line that was there goes.
    pub to: Place,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DeleteLyricArgs {
    pub id: u32,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct PasteLyricsArgs {
    /// A place in the first bar: the first line goes to the head of that bar.
    pub at: Place,
    /// The lines, one a line of text ("\n" between them); empty lines are passed over. Each
    /// goes one bar after the one before; lines there already go.
    #[schemars(length(min = 1, max = 20000))]
    pub text: String,
}

fn place_of(map: &TempoMap, place: &Place) -> Result<u64, CallToolResult> {
    place.tick(map).map_err(failed)
}

/// The lines of the song, as the tools give them: where each starts and where the next one
/// does (or 4 bars after the last).
pub(super) fn lyrics_value(read: &AiSong, from: u64, to: u64) -> Vec<Value> {
    let doc = &read.song.doc;
    let map = TempoMap::new(&doc.timeline);
    let lines = &doc.lyrics;
    (lines.iter().enumerate())
        .filter(|(_, l)| l.tick >= from && l.tick < to)
        .map(|(i, l)| {
            let end = match lines.get(i + 1) {
                Some(next) => next.tick,
                None => map.tick_of_bar(map.meter_at(l.tick).bar + LAST_LINE_BARS),
            };
            json!({
                "id": l.id.0,
                "text": l.text,
                "start": song::place(&map, l.tick),
                "until": song::place(&map, end),
            })
        })
        .collect()
}

#[tool_router(router = lyrics_router, vis = "pub(super)")]
impl Tools {
    /// The song's lyric lines (the 「歌詞」 lane) in order: id, text, where each starts, and
    /// where the next starts (`until`; 4 bars for the last). Use the ids with set_lyric,
    /// move_lyric and delete_lyric.
    #[tool(annotations(title = "Get lyrics", read_only_hint = true, open_world_hint = false))]
    async fn get_lyrics(
        &self,
        Parameters(a): Parameters<LyricsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let from = match &a.from {
            Some(p) => check!(place_of(&map, p)),
            None => 0,
        };
        let to = match &a.to {
            Some(p) => check!(place_of(&map, p)),
            None => u64::MAX,
        };
        let lines = lyrics_value(&read, from, to);
        let value = json!({ "total": read.song.doc.lyrics.len(), "lines": lines });
        Ok(done(
            format!("{} lyric line(s).\n{value}", lines.len()),
            value,
        ))
    }

    /// Writes a new lyric line at the head of a bar, as one undo step. A bar whose head has
    /// a line already is refused: change that line with set_lyric.
    #[tool(annotations(
        title = "Add lyric",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn add_lyric(
        &self,
        Parameters(a): Parameters<AddLyricArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let Some(text) = lyric_text(&a.text) else {
            return Ok(failed("the text is empty"));
        };
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let tick = check!(place_of(&map, &a.at));
        let head = map.meter_at(tick).bar_tick;
        if let Some(l) = read.song.doc.lyrics.iter().find(|l| l.tick == head) {
            return Ok(failed(format!(
                "bar {} has the line {} (\"{}\") already; change it with set_lyric",
                map.meter_at(head).bar + 1,
                l.id.0,
                l.text
            )));
        }
        let d = check!(
            self.ask_screen(Command::Timeline(TimelineCommand::AddLyric { tick, text }))
                .await
        );
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        let made = after.song.doc.lyrics.iter().find(|l| l.tick == head);
        value["id"] = json!(made.map(|l| l.id.0));
        value["start"] = song::place(&map, head);
        Ok(done(format!("Done: add a lyric line.\n{value}"), value))
    }

    /// Changes the text of a lyric line, as one undo step.
    #[tool(annotations(
        title = "Set lyric",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn set_lyric(
        &self,
        Parameters(a): Parameters<SetLyricArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let Some(text) = lyric_text(&a.text) else {
            return Ok(failed(
                "the text is empty; delete the line with delete_lyric",
            ));
        };
        let read = check!(self.read().await);
        let Some(line) = read.song.doc.lyric(LyricId(a.id)) else {
            return Ok(no_line(a.id));
        };
        if line.text == text {
            return Ok(self.no_change().await);
        }
        Ok(self
            .screen(Command::Timeline(TimelineCommand::SetLyric {
                id: a.id,
                text,
            }))
            .await)
    }

    /// Moves a lyric line to another place, as one undo step. A line that was there goes.
    #[tool(annotations(
        title = "Move lyric",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn move_lyric(
        &self,
        Parameters(a): Parameters<MoveLyricArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let tick = check!(place_of(&map, &a.to));
        let Some(line) = read.song.doc.lyric(LyricId(a.id)) else {
            return Ok(no_line(a.id));
        };
        if line.tick == tick {
            return Ok(self.no_change().await);
        }
        Ok(self
            .screen(Command::Timeline(TimelineCommand::MoveLyric {
                id: a.id,
                tick,
            }))
            .await)
    }

    /// Deletes a lyric line, as one undo step.
    #[tool(annotations(
        title = "Delete lyric",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn delete_lyric(
        &self,
        Parameters(a): Parameters<DeleteLyricArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        if read.song.doc.lyric(LyricId(a.id)).is_none() {
            return Ok(no_line(a.id));
        }
        let target = TimelineRef::Lyric { id: a.id };
        Ok(self
            .screen(Command::Timeline(TimelineCommand::DeleteTimeline {
                target,
            }))
            .await)
    }

    /// Writes many lyric lines as one undo step: each line of `text` that is not empty goes
    /// to the head of a bar, one bar after the other, from the bar of `at`; lines at those
    /// places go. Answers the lines written.
    #[tool(annotations(
        title = "Paste lyrics",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn paste_lyrics(
        &self,
        Parameters(a): Parameters<PasteLyricsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if a.text.chars().count() > MAX_PASTE {
            return Ok(failed(format!("give at most {MAX_PASTE} characters")));
        }
        let lines = a.text.lines().filter(|l| lyric_text(l).is_some()).count();
        if lines == 0 {
            return Ok(failed("the text has no line that is not empty"));
        }
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let tick = check!(place_of(&map, &a.at));
        let head = map.meter_at(tick).bar_tick;
        let end = map.tick_of_bar(map.meter_at(head).bar + lines as u64);
        let text = a.text;
        let d = check!(
            self.ask_screen(Command::Timeline(TimelineCommand::PasteLyrics {
                tick,
                text
            }))
            .await
        );
        let after = check!(self.read().await);
        let mut value = done_value(&d);
        value["lines"] = json!(lyrics_value(&after, head, end));
        Ok(done(
            format!("Done: paste {lines} lyric line(s).\n{value}"),
            value,
        ))
    }
}

fn no_line(id: u32) -> CallToolResult {
    failed(format!(
        "there is no lyric line {id}; call get_lyrics to see the lines"
    ))
}
