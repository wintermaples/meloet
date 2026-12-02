//! The rules over the timeline: a tempo from a place on, and a marker. Each place is snapped
//! to the nearest beat, as the screen snaps it.

use meloet_core::ai::{AiAsk, AiRefusal, Rule, RuleView, refusal};
use meloet_model::{Doc, Edit, MAX_TICK, Tempo, TempoMap, timeline};

/// The tempo from `tick` on; 0 is the song's head.
pub fn set_tempo(tick: u64, bpm: f64) -> AiAsk {
    AiAsk::Rule(Rule::new("set the tempo", move |view| {
        tempo_from(view, tick, bpm)
    }))
}

pub fn add_marker(tick: u64, name: String) -> AiAsk {
    AiAsk::Rule(Rule::new("add a marker", move |view| {
        marker_at(view, tick, &name)
    }))
}

/// The nearest beat to `tick`, in the song meloet can hold.
fn snapped(doc: &Doc, tick: u64) -> u64 {
    TempoMap::new(&doc.timeline)
        .nearest_beat(tick.min(MAX_TICK))
        .min(MAX_TICK)
}

pub fn tempo_from(view: &RuleView<'_>, tick: u64, bpm: f64) -> Result<Edit, AiRefusal> {
    let tempo = Tempo::from_bpm(bpm).ok_or(AiRefusal::BadTempo)?;
    let tick = snapped(view.doc, tick);
    timeline::add_tempo_point(view.doc, tick, tempo).map_err(refusal)
}

pub fn marker_at(view: &RuleView<'_>, tick: u64, name: &str) -> Result<Edit, AiRefusal> {
    let tick = snapped(view.doc, tick);
    let (edit, _) = timeline::add_marker(view.doc, tick, name).map_err(refusal)?;
    Ok(edit)
}

#[cfg(test)]
mod tests;
