//! The AI link's writes as rules (`meloet_core::ai::Rule`): pure functions of the song that
//! the core thread runs when their turn comes, each giving back the one edit that core makes
//! one undoable step. What a rule has to tell besides its edit it keeps here, for the tool
//! that asked.

use std::sync::{Arc, Mutex, PoisonError};

use meloet_core::ai::{AiAsk, AiRefusal, Rule, RuleView};
use meloet_model::{ClipId, Doc, Edit, TrackId};

pub mod automation;
pub mod clips;
pub mod notes;
pub mod timeline;

/// What a rule over a clip tells: the clip, the take that clip shows once the edit is taken,
/// and for a write of notes where they went and which were left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    pub clip: u32,
    pub take: Option<u32>,
    pub notes: Option<Box<notes::AiNotesDone>>,
}

/// What is told of an edit of `clip`: the take it shows in the song the edit makes.
fn wrote(edit: &Edit, clip: ClipId, notes: Option<notes::AiNotesDone>) -> Wrote {
    let take = (edit.doc.clip(clip))
        .filter(|(_, c)| c.is_keys())
        .map(|(_, c)| c.active_take_id().0);
    Wrote {
        clip: clip.0,
        take,
        notes: notes.map(Box::new),
    }
}

/// The id of the track of number `number` (from 1).
fn track_numbered(doc: &Doc, number: u32) -> Result<TrackId, AiRefusal> {
    let index = number
        .checked_sub(1)
        .ok_or(AiRefusal::NoSuchTrack(number))?;
    (doc.tracks.get(index as usize))
        .map(|t| t.id)
        .ok_or(AiRefusal::NoSuchTrack(number))
}

/// Refuses, naming the clip, when a clip of `track` holds `tick` or starts after it before
/// `end`.
fn free(doc: &Doc, track: TrackId, tick: u64, end: u64) -> Result<(), AiRefusal> {
    let t = (doc.track(track)).ok_or(AiRefusal::NoSuchTrack(track.0))?;
    if t.kind.is_vocal() {
        return Err(AiRefusal::NotKeys);
    }
    let in_the_way = (t.clips.iter()).find(|c| c.start < end.max(tick + 1) && tick < c.end);
    match in_the_way {
        Some(c) => Err(AiRefusal::OverlapsClip {
            clip: c.id.0,
            start: c.start,
            end: c.end,
        }),
        None => Ok(()),
    }
}

/// What a rule told besides its edit.
pub struct Told<T>(Arc<Mutex<Option<T>>>);

impl<T> Told<T> {
    /// What the rule told as it ran; `None` when it has not run, or refused. It is told
    /// before core takes the edit: read it once the answer is `Done`.
    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The ask that runs `rule`, and where what it tells is kept. `name`: what the ask does,
/// for the answer's text ("write notes").
pub fn ask<T: Send + 'static>(
    name: &'static str,
    rule: impl Fn(&RuleView<'_>) -> Result<(Edit, T), AiRefusal> + Send + Sync + 'static,
) -> (AiAsk, Told<T>) {
    let told = Arc::new(Mutex::new(None));
    let keep = told.clone();
    let rule = Rule::new(name, move |view| {
        let (edit, tells) = rule(view)?;
        *keep.lock().unwrap_or_else(PoisonError::into_inner) = Some(tells);
        Ok(edit)
    });
    (AiAsk::Rule(rule), Told(told))
}
