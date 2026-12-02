//! The rules over clips: an empty keys clip made, a clip named, clips deleted, and another
//! take shown.

use meloet_core::ai::{AiAsk, AiRefusal, Rule, RuleView, refusal};
use meloet_model::edit::{self, EditError, MAX_TICK};
use meloet_model::{ClipId, Edit, TempoMap, arrange, notes};

use super::{Told, Wrote, free, track_numbered, wrote};

/// An empty keys clip on the track of number `track` (from 1) from the head of the bar of
/// `tick`: 4 bars long, or up to the next clip.
pub fn create(track: u32, tick: u64) -> (AiAsk, Told<Wrote>) {
    super::ask("create a clip", move |view| create_clip(view, track, tick))
}

/// [`create`] up to `end`, which is brought on to the head of a bar.
pub fn create_to(track: u32, tick: u64, end: u64) -> (AiAsk, Told<Wrote>) {
    super::ask("create a clip", move |view| {
        create_clip_to(view, track, tick, end)
    })
}

pub fn rename(clip: u32, name: String) -> (AiAsk, Told<Wrote>) {
    super::ask("rename a clip", move |view| rename_clip(view, clip, &name))
}

pub fn delete(clips: Vec<u32>) -> AiAsk {
    AiAsk::Rule(Rule::new("delete clips", move |view| {
        delete_clips(view, &clips)
    }))
}

/// The take of number `index` (from 0) of the clip.
pub fn switch_take(clip: u32, index: u32) -> (AiAsk, Told<Wrote>) {
    super::ask("switch the take", move |view| take_shown(view, clip, index))
}

pub fn create_clip(view: &RuleView<'_>, track: u32, tick: u64) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let track = track_numbered(doc, track)?;
    free(doc, track, tick, tick)?;
    let (edit, clip) = notes::create_clip(doc, track, tick).map_err(refusal)?;
    let wrote = wrote(&edit, clip, None);
    Ok((edit, wrote))
}

/// A clip from the head of the bar of `tick` to the first head of a bar at `end` or after it.
pub fn create_clip_to(
    view: &RuleView<'_>,
    track: u32,
    tick: u64,
    end: u64,
) -> Result<(Edit, Wrote), AiRefusal> {
    let doc = view.doc;
    let track = track_numbered(doc, track)?;
    if tick >= MAX_TICK || end > MAX_TICK {
        return Err(AiRefusal::OffTheSong);
    }
    if end <= tick {
        return Err(AiRefusal::Unchanged);
    }
    let end = TempoMap::new(&doc.timeline)
        .bar_at_or_after(end)
        .min(MAX_TICK);
    free(doc, track, tick, end)?;
    let (edit, clip) = notes::create_clip_to(doc, track, tick, end).map_err(refusal)?;
    let wrote = wrote(&edit, clip, None);
    Ok((edit, wrote))
}

pub fn rename_clip(view: &RuleView<'_>, clip: u32, name: &str) -> Result<(Edit, Wrote), AiRefusal> {
    let clip = ClipId(clip);
    let edit = arrange::rename_clip(view.doc, clip, name).map_err(refusal)?;
    let wrote = wrote(&edit, clip, None);
    Ok((edit, wrote))
}

pub fn delete_clips(view: &RuleView<'_>, clips: &[u32]) -> Result<Edit, AiRefusal> {
    let ids: Vec<ClipId> = clips.iter().map(|&c| ClipId(c)).collect();
    edit::delete_clips(view.doc, &ids, false).map_err(refusal)
}

pub fn take_shown(view: &RuleView<'_>, clip: u32, index: u32) -> Result<(Edit, Wrote), AiRefusal> {
    let clip = ClipId(clip);
    let edit = match edit::switch_take(view.doc, clip, index as usize) {
        Err(EditError::NoSuchTake(_)) => return Err(AiRefusal::NoSuchTake(index)),
        e => e.map_err(refusal)?,
    };
    let wrote = wrote(&edit, clip, None);
    Ok((edit, wrote))
}

#[cfg(test)]
mod tests;
