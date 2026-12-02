//! Sections for the AI link: the song cut at its markers, each section from a
//! marker to the next (the section lane), moved, copied, put in another order,
//! copied right after itself, taken out, or given empty bars before it.

use std::borrow::Cow;

use meloet_core::ai::AiSong;
use meloet_model::edit::EditError;
use meloet_model::sections::{
    ORDER_MAX, Section, section_boxes, section_move, section_of, song_end,
};
use meloet_model::{MarkerId, TempoMap};
use meloet_protocol::{Command, INSERT_SPACE_BARS_MAX, TimelineCommand};
use rmcp::model::CallToolResult;
use rmcp::{
    ErrorData as McpError, handler::server::wrapper::Parameters, schemars, tool, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Tools, done, done_value, failed};
use crate::song;

/// A section, by its marker's id (`4`) or name (`"サビ"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionRef {
    Id(u32),
    Name(String),
}

const FORMS: &str = "a section is its marker's id (like 4) or name (like \"Chorus\"), as \
    get_sections lists them";

impl<'de> Deserialize<'de> for SectionRef {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<SectionRef, D::Error> {
        match Value::deserialize(d)? {
            Value::Number(n) => (n.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .map(SectionRef::Id)
                .ok_or_else(|| serde::de::Error::custom(FORMS)),
            Value::String(name) if !name.trim().is_empty() && name.len() <= 256 => {
                Ok(SectionRef::Name(name.trim().to_owned()))
            }
            _ => Err(serde::de::Error::custom(FORMS)),
        }
    }
}

impl schemars::JsonSchema for SectionRef {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "SectionRef".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A section: the id (like 4) or the name (like \"Chorus\") of the \
                marker it starts at, as get_sections lists them.",
            "anyOf": [
                { "type": "integer", "minimum": 1 },
                { "type": "string", "minLength": 1, "maxLength": 256 }
            ]
        })
    }
}

/// The marker a section starts at.
fn marker_of(read: &AiSong, section: &SectionRef) -> Result<MarkerId, CallToolResult> {
    let markers = &read.song.doc.markers;
    match section {
        SectionRef::Id(id) => (markers.iter())
            .find(|m| m.id.0 == *id)
            .map(|m| m.id)
            .ok_or_else(|| failed(format!("there is no marker {id}; call get_sections"))),
        SectionRef::Name(name) => {
            let mut same = markers.iter().filter(|m| m.name == *name);
            match (same.next(), same.next()) {
                (Some(m), None) => Ok(m.id),
                (Some(_), Some(_)) => Err(failed(format!(
                    "several markers are called \"{name}\"; give the id of one (get_sections)"
                ))),
                (None, _) => Err(failed(format!(
                    "no marker is called \"{name}\"; call get_sections"
                ))),
            }
        }
    }
}

/// The section of `marker` when both its ends are heads of bars.
fn usable(read: &AiSong, marker: MarkerId) -> Result<(), CallToolResult> {
    match section_of(&read.song.doc, marker) {
        Some(Section::Usable { .. }) => Ok(()),
        Some(Section::NotOnBars) => Err(failed(
            "that section does not start and end at heads of bars; move its markers there \
             first (move_marker)",
        )),
        Some(Section::Empty) => Err(failed(
            "that section has nothing in it: its marker is at the song's end or later",
        )),
        None => Err(failed("there is no such marker; call get_sections")),
    }
}

fn sections_value(read: &AiSong) -> Value {
    let doc = &read.song.doc;
    let map = TempoMap::new(&doc.timeline);
    let boxes: Vec<Value> = (section_boxes(doc, &map).iter())
        .map(|b| {
            let name = doc.marker(b.marker).map(|m| m.name.clone());
            json!({
                "marker": b.marker.0,
                "name": name,
                "start": song::place(&map, b.from),
                "end": song::place(&map, b.to),
                "bars": b.bars,
                "usable": b.bars.is_some(),
            })
        })
        .collect();
    json!({
        "song_end": song::place(&map, song_end(doc, &map)),
        "sections": boxes,
        "how_to_read": "A section runs from its marker to the next marker (the last to the song's \
            end, the end of the bar where the last clip ends). Only a section whose both ends \
            are heads of bars (usable) can be moved, copied or taken out; what is before the \
            first marker stays first.",
    })
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct SectionArgs {
    pub section: SectionRef,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct MoveSectionArgs {
    pub section: SectionRef,
    /// The section it goes in front of; null: after the last section.
    pub before: Option<SectionRef>,
    /// true: a copy goes there, and the section stays where it is.
    #[serde(default)]
    pub copy: bool,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ReorderArgs {
    /// The sections in the new order; one may come more than once, and one left out goes.
    #[schemars(length(min = 1, max = 256))]
    pub order: Vec<SectionRef>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct InsertBarsArgs {
    /// The section the empty bars go in front of (at its marker).
    pub section: SectionRef,
    /// 1 to 64 bars, of the meter there.
    #[schemars(range(min = 1, max = 64))]
    pub bars: u32,
}

impl Tools {
    /// A change of the song's sections as one step, with the sections afterwards.
    async fn sections_step(&self, command: impl Into<Command>) -> CallToolResult {
        let d = match self.ask_screen(command).await {
            Ok(d) => d,
            Err(result) => return result,
        };
        let mut value = done_value(&d);
        if let Ok(after) = self.read().await {
            value["sections"] = sections_value(&after)["sections"].take();
        }
        done(format!("Done: change the sections.\n{value}"), value)
    }
}

#[tool_router(router = sections_router, vis = "pub(super)")]
impl Tools {
    /// The song's sections: from each marker to the next (the last to the song's end), with
    /// the marker's id and name, places, bars, and whether it can be moved (both ends at
    /// heads of bars).
    #[tool(annotations(title = "Get sections", read_only_hint = true, open_world_hint = false))]
    async fn get_sections(&self) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let value = sections_value(&read);
        let count = value["sections"].as_array().map_or(0, Vec::len);
        Ok(done(format!("{count} section(s).\n{value}"), value))
    }

    /// Moves a section, with everything it holds on every track (clips, lanes, markers,
    /// lyrics, chords, tempo and meter), in front of another section or after the last; with
    /// `copy` a copy goes there. One undo step.
    #[tool(annotations(
        title = "Move section",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn move_section(
        &self,
        Parameters(a): Parameters<MoveSectionArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let marker = check!(marker_of(&read, &a.section));
        check!(usable(&read, marker));
        let before = match &a.before {
            Some(b) => {
                let m = check!(marker_of(&read, b));
                check!(usable(&read, m));
                Some(m)
            }
            None => None,
        };
        match section_move(&read.song.doc, marker, before, a.copy) {
            Ok(_) => {}
            Err(EditError::Unchanged) => return Ok(self.no_change().await),
            Err(_) => {
                return Ok(failed(
                    "a marker that shares its place with another starts no section of its own;                      call get_sections",
                ));
            }
        }
        let command = Command::Timeline(TimelineCommand::MoveSection {
            marker: marker.0,
            before: before.map(|m| m.0),
            copy: a.copy,
        });
        Ok(self.sections_step(command).await)
    }

    /// Puts the song's sections in a new order, as one undo step: what is before the first
    /// section, then the sections named (one may come twice; one left out goes), then what
    /// is after the last. Every section must start and end at heads of bars.
    #[tool(annotations(
        title = "Reorder sections",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn reorder_sections(
        &self,
        Parameters(a): Parameters<ReorderArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if a.order.is_empty() || a.order.len() > ORDER_MAX {
            return Ok(failed(format!("give 1 to {ORDER_MAX} sections")));
        }
        let read = check!(self.read().await);
        let map = TempoMap::new(&read.song.doc.timeline);
        let boxes = section_boxes(&read.song.doc, &map);
        if let Some(b) = boxes.iter().find(|b| b.bars.is_none()) {
            let name = read.song.doc.marker(b.marker).map(|m| m.name.clone());
            return Ok(failed(format!(
                "the section of marker {} ({name:?}) does not start and end at heads of bars; \
                 every section must, to reorder",
                b.marker.0
            )));
        }
        let mut order = Vec::with_capacity(a.order.len());
        for s in &a.order {
            let m = check!(marker_of(&read, s));
            if !boxes.iter().any(|b| b.marker == m) {
                return Ok(failed(format!(
                    "marker {} starts no section of its own (another marker shares its place, \
                     or it is at the song's end); call get_sections",
                    m.0
                )));
            }
            order.push(m.0);
        }
        if order == boxes.iter().map(|b| b.marker.0).collect::<Vec<_>>() {
            return Ok(self.no_change().await);
        }
        Ok(self
            .sections_step(Command::Timeline(TimelineCommand::ReorderSections {
                order,
            }))
            .await)
    }

    /// Copies a section right after itself (what was after it moves back), as one undo step.
    #[tool(annotations(
        title = "Duplicate section",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn duplicate_section(
        &self,
        Parameters(a): Parameters<SectionArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let marker = check!(marker_of(&read, &a.section));
        check!(usable(&read, marker));
        Ok(self
            .sections_step(Command::Timeline(TimelineCommand::DuplicateSection {
                marker: marker.0,
            }))
            .await)
    }

    /// Takes a section out with everything in it (its marker too); what was after it comes
    /// forward. One undo step.
    #[tool(annotations(
        title = "Delete section",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn delete_section(
        &self,
        Parameters(a): Parameters<SectionArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let marker = check!(marker_of(&read, &a.section));
        check!(usable(&read, marker));
        Ok(self
            .sections_step(Command::Timeline(TimelineCommand::DeleteSection {
                marker: marker.0,
            }))
            .await)
    }

    /// Puts empty bars in front of a section: everything from its marker on moves back by
    /// that many bars. One undo step.
    #[tool(annotations(
        title = "Insert bars",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn insert_bars(
        &self,
        Parameters(a): Parameters<InsertBarsArgs>,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        if !(1..=INSERT_SPACE_BARS_MAX).contains(&a.bars) {
            return Ok(failed(format!("give 1 to {INSERT_SPACE_BARS_MAX} bars")));
        }
        let read = check!(self.read().await);
        let marker = check!(marker_of(&read, &a.section));
        check!(usable(&read, marker));
        let command = Command::Timeline(TimelineCommand::InsertSpace {
            marker: marker.0,
            bars: a.bars,
        });
        Ok(self.sections_step(command).await)
    }
}
