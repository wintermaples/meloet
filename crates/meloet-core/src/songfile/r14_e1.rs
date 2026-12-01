//! Round 14 E1 in the song file (still version 7): the grooves kept in the song and the
//! track marked 「ノリの親」, and the 「型」 of a quantize. All left out when there are none.
//! A meloet of version 7 that does not know the fields skips them (and drops them when it
//! saves).
//!
//! ```json
//! "song": {"grooves": {"kept": [{"id": 31, "name": "ドラム", "step": 480,
//!                                "cells": [[0, 104], [77, null]]}],
//!                      "parent": 2}}
//! "session": {"quantize": {…, "groove": {"kind": "kept", "id": 31, "velocity": true}}}
//! "takes": [{…, "origin": {…, "groove": {"kind": "builtin", "id": "swing16"}}}]
//! ```
//!
//! A cell is `[shift in ticks, velocity or null]`. `kind` is `"builtin"` (`id` a name),
//! `"kept"` (`id` a number) or `"parent"`; no `groove` is the grid.
//!
//! A kept groove that is not understood or cannot be is skipped, and so is one whose id the
//! song has not given out or another groove has, and those past what a song holds. A parent
//! that is no track of the song is none. A `groove` that is not understood is the grid.

use meloet_model::groove::{
    Groove, GrooveBook, GrooveSlot, MAX_GROOVE_NAME_CHARS, MAX_GROOVES, StoredGroove,
};
use meloet_model::{BuiltinGroove, Doc, GrooveChoice, GrooveId, QuantizeSettings, TrackId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

#[derive(Serialize, Deserialize)]
struct GrooveFile {
    id: u32,
    name: String,
    step: u64,
    cells: Vec<(i32, Option<u8>)>,
}

#[derive(Serialize, Deserialize)]
struct GroovesFile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<Value>,
}

#[derive(Serialize, Deserialize)]
struct ChoiceFile {
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    velocity: bool,
}

/// `song.grooves`.
pub(super) fn grooves_file(doc: &Doc) -> Option<Value> {
    let kept: Vec<Value> = (doc.grooves.stored.iter())
        .filter_map(|g| {
            serde_json::to_value(GrooveFile {
                id: g.id.0,
                name: g.name.clone(),
                step: g.groove.step(),
                cells: (g.groove.slots().iter())
                    .map(|s| (s.shift, s.velocity))
                    .collect(),
            })
            .ok()
        })
        .collect();
    let parent = doc.groove_parent().map(|t| Value::from(t.0));
    if kept.is_empty() && parent.is_none() {
        return None;
    }
    serde_json::to_value(GroovesFile { kept, parent }).ok()
}

/// The grooves of `doc`, whose tracks and `next_id` are read already.
pub(super) fn grooves_of(file: Option<Value>, doc: &Doc) -> GrooveBook {
    let Some(file) = file.and_then(|v| serde_json::from_value::<GroovesFile>(v).ok()) else {
        return GrooveBook::default();
    };
    let mut book = GrooveBook::default();
    for g in file.kept {
        let Ok(g) = serde_json::from_value::<GrooveFile>(g) else {
            continue;
        };
        let slots = (g.cells.iter())
            .map(|&(shift, velocity)| GrooveSlot { shift, velocity })
            .collect();
        let Some(groove) = Groove::new(g.step, slots) else {
            continue;
        };
        let id = GrooveId(g.id);
        if g.id >= doc.next_id || book.get(id).is_some() || book.stored.len() >= MAX_GROOVES {
            continue;
        }
        book.stored.push(StoredGroove {
            id,
            name: g.name.chars().take(MAX_GROOVE_NAME_CHARS).collect(),
            groove: Arc::new(groove),
        });
    }
    book.parent = (file.parent.as_ref())
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
        .map(TrackId)
        .filter(|&id| doc.track(id).is_some());
    book
}

/// The `groove` of a quantize: `None` for the grid.
pub(super) fn choice_file(q: &QuantizeSettings) -> Option<Value> {
    let (kind, id) = match q.groove {
        GrooveChoice::Grid => return None,
        GrooveChoice::Builtin(b) => ("builtin", Some(Value::from(b.id()))),
        GrooveChoice::Stored(id) => ("kept", Some(Value::from(id.0))),
        GrooveChoice::Parent => ("parent", None),
    };
    serde_json::to_value(ChoiceFile {
        kind: kind.to_owned(),
        id,
        velocity: q.groove_velocity,
    })
    .ok()
}

/// `q` with the `groove` of the file.
pub(super) fn with_choice(q: QuantizeSettings, file: Option<&Value>) -> QuantizeSettings {
    let Some(c) = file.and_then(|v| serde_json::from_value::<ChoiceFile>(v.clone()).ok()) else {
        return q;
    };
    let id = c.id.as_ref();
    let choice = match c.kind.as_str() {
        "builtin" => (id.and_then(Value::as_str))
            .and_then(BuiltinGroove::from_id)
            .map(GrooveChoice::Builtin),
        "kept" => (id.and_then(Value::as_u64))
            .and_then(|id| u32::try_from(id).ok())
            .map(|id| GrooveChoice::Stored(GrooveId(id))),
        "parent" => Some(GrooveChoice::Parent),
        _ => None,
    };
    match choice {
        Some(choice) => q.with_groove(choice, c.velocity),
        None => q,
    }
}
