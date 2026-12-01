//! The clash map (round 14 M12; docs/architecture.md 27-27) as the song sees it: what to
//! render and where the bars are, and the fixes, each one step of an edit that is there
//! already. The measuring itself is in `state/clash.rs` and `export/analysis/clash.rs`.

use std::sync::Arc;

use meloet_model::effects::{EffectKind as ModelEffect, dynamic_eq, eq4};
use meloet_model::mixer::eq::add_eq_band;
use meloet_model::mixer::{add_effect, can_listen, set_key, set_param};
use meloet_model::{Doc, Edit, EditError, StripId, TickRange, TrackId};
use meloet_protocol::{
    CLASH_BANDS, CLASH_CUT_DB, CLASH_DUCK_DB, CLASH_PARTNERS_MAX, ClashFix, InsertRef, StripRef,
};

use super::Play;
use crate::export::analysis::clash::PartnerBand;
use crate::state::Effect;

/// Slices at most: past this many bars, a slice holds two bars or more.
const SLICES_MAX: u64 = 1024;
/// The dynamic EQ of a duck starts to act this far under the chosen track's usual level in
/// the band, so it acts fully on most of its notes.
const DUCK_UNDER_DB: f64 = 10.0;
/// The band's watched level is the square of the band-pass's size, so a sine reads 3 dB over
/// its mean square (the measure's level).
const PEAK_OVER_MEAN_DB: f64 = 3.0;
/// The dynamic EQ's bell for each band of the map.
const DUCK_BELL: [u32; CLASH_BANDS] = [0, 0, 1, 2];

/// The 「しきい値」 of a duck, from the chosen track's level in the band as the map measured it
/// (dB of the mean square); `None`: the dynamic EQ's own.
pub(crate) fn duck_threshold(level_db: Option<f64>) -> f64 {
    level_db.map_or(-30.0, |level| {
        (level + PEAK_OVER_MEAN_DB - DUCK_UNDER_DB).clamp(-60.0, 0.0)
    })
}

/// What a clash map renders.
#[derive(Debug, Clone)]
pub(crate) struct ClashPlan {
    /// The song with the chosen track, its partners and the tracks their effects listen to.
    pub doc: Doc,
    /// From the head of the bar of the chosen track's first clip to the end of the bar of
    /// its last one.
    pub span: TickRange,
    /// Where the slices begin, then where the last one ends.
    pub edges: Vec<u64>,
    /// Frames from the span's start where the slices after the first begin.
    pub cuts: Vec<u64>,
    /// The tracks compared with the chosen one, in the order of the song.
    pub partners: Vec<TrackId>,
    pub left_out: u32,
}

/// How a fix went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClashFixed {
    /// One step: the effect is at `insert`, and `row` is the row to choose in it.
    Made {
        insert: InsertRef,
        row: u32,
    },
    NoSlot,
    CannotDuck,
    /// Nothing was done (counting in or recording, a frozen track, a track gone).
    Not,
}

/// The ticks a track's clips cover, joined, in order.
fn spans(doc: &Doc, track: TrackId) -> Vec<(u64, u64)> {
    let Some(t) = doc.track(track) else {
        return Vec::new();
    };
    let mut all: Vec<(u64, u64)> = (t.clips.iter())
        .filter(|c| c.end > c.start)
        .map(|c| (c.start, c.end))
        .collect();
    all.sort_unstable();
    let mut joined: Vec<(u64, u64)> = Vec::new();
    for (start, end) in all {
        match joined.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    joined
}

/// How long `a` and `b` (joined spans) sound at the same time, in ticks.
fn overlap(a: &[(u64, u64)], b: &[(u64, u64)]) -> u64 {
    let mut sum = 0;
    for &(s0, e0) in a {
        for &(s1, e1) in b {
            sum += e0.min(e1).saturating_sub(s0.max(s1));
        }
    }
    sum
}

/// The track is not heard in the song: muted, or in a folder that is (or in one that is).
fn not_heard(doc: &Doc, track: TrackId) -> bool {
    if doc.track(track).is_none_or(|t| t.muted) {
        return true;
    }
    let mut folder = doc.folders.iter().find(|f| f.tracks.contains(&track));
    let mut steps = 0;
    while let Some(f) = folder {
        if f.muted {
            return true;
        }
        steps += 1;
        if steps > doc.folders.len() {
            break;
        }
        folder = f
            .output
            .and_then(|id| doc.folders.iter().find(|g| g.id == id));
    }
    false
}

/// `kept` and every track an effect of theirs listens to, and so on.
fn with_keys(doc: &Doc, mut kept: Vec<TrackId>) -> Vec<TrackId> {
    let mut at = 0;
    while at < kept.len() {
        if let Some(t) = doc.track(kept[at]) {
            for key in t.channel.inserts.iter().flatten().filter_map(|i| i.key) {
                if !kept.contains(&key) && doc.track(key).is_some() {
                    kept.push(key);
                }
            }
        }
        at += 1;
    }
    kept
}

impl Play {
    /// The version of the song as it is now (undo brings back the number it had).
    pub(crate) fn song_version(&self) -> u64 {
        self.history.version()
    }

    /// What the clash map of `track` renders, at `rate`; `None` for a track that is gone.
    /// No partners or no clip: an empty `partners`.
    pub(crate) fn clash_plan(&self, track: TrackId, rate: u32) -> Option<ClashPlan> {
        let doc = self.doc();
        doc.track(track)?;
        let own = spans(doc, track);
        let map = self.map();
        let (Some(&(first, _)), Some(last)) = (own.first(), own.iter().map(|s| s.1).max()) else {
            return Some(ClashPlan {
                doc: doc.clone(),
                span: TickRange::new(0, 1)?,
                edges: Vec::new(),
                cuts: Vec::new(),
                partners: Vec::new(),
                left_out: 0,
            });
        };
        let start = map.meter_at(first).bar_tick;
        let end = map.bar_at_or_after(last).max(start + 1);
        let span = TickRange::new(start, end)?;
        let mut others: Vec<(TrackId, u64)> = (doc.tracks.iter())
            .filter(|t| t.id != track && !not_heard(doc, t.id))
            .map(|t| (t.id, overlap(&own, &spans(doc, t.id))))
            .filter(|&(_, o)| o > 0)
            .collect();
        let left_out = others.len().saturating_sub(CLASH_PARTNERS_MAX) as u32;
        // Those that sound with it the longest; of as long, the higher one.
        let order = |id: TrackId| doc.tracks.iter().position(|t| t.id == id);
        others.sort_by_key(|&(id, o)| (std::cmp::Reverse(o), order(id)));
        others.truncate(CLASH_PARTNERS_MAX);
        others.sort_by_key(|&(id, _)| order(id));
        let partners: Vec<TrackId> = others.into_iter().map(|(id, _)| id).collect();

        let first_bar = map.meter_at(start).bar;
        let last_bar = map.meter_at(end - 1).bar + 1;
        let per = (last_bar - first_bar).div_ceil(SLICES_MAX).max(1);
        let mut edges: Vec<u64> = (first_bar..last_bar)
            .step_by(per as usize)
            .map(|bar| map.tick_of_bar(bar))
            .collect();
        edges.push(end);
        edges.dedup();
        let from = map.seconds_at(start as f64);
        let cuts = edges[1..edges.len() - 1]
            .iter()
            .map(|&tick| map.frame_of(tick as f64, from, f64::from(rate)))
            .collect();

        let mut kept = vec![track];
        kept.extend(&partners);
        let kept = with_keys(doc, kept);
        let doc = Doc {
            tracks: (doc.tracks.iter())
                .filter(|t| kept.contains(&t.id))
                .map(Arc::clone)
                .collect(),
            ..doc.clone()
        };
        Some(ClashPlan {
            doc,
            span,
            edges,
            cuts,
            partners,
            left_out,
        })
    }

    /// `Command::FixClash` on `partner` for `band`, which `at` describes: the step, or why
    /// none.
    pub(crate) fn fix_clash(
        &mut self,
        chosen: TrackId,
        partner: TrackId,
        band: usize,
        fix: ClashFix,
        at: &PartnerBand,
        effects: &mut Vec<Effect>,
    ) -> ClashFixed {
        if self.busy() || band >= CLASH_BANDS || self.doc().track(partner).is_none() {
            return ClashFixed::Not;
        }
        let made = match fix {
            ClashFix::Cut => self.cut_edit(partner, at.hz as f32),
            ClashFix::Duck => self.duck_edit(chosen, partner, band, at),
        };
        let (edit, slot, row) = match made {
            Ok(made) => made,
            Err(fixed) => return fixed,
        };
        let version = self.song_version();
        self.apply(edit, effects);
        if self.song_version() == version {
            return ClashFixed::Not;
        }
        ClashFixed::Made {
            insert: InsertRef {
                strip: StripRef::Track { id: partner.0 },
                slot: slot as u8,
            },
            row,
        }
    }

    fn empty_slot(&self, track: TrackId) -> Option<usize> {
        let t = self.doc().track(track)?;
        t.channel.inserts.iter().position(Option::is_none)
    }

    /// A band of the first built-in EQ that has one to spare, else a new EQ with that band.
    fn cut_edit(&self, partner: TrackId, hz: f32) -> Result<(Edit, usize, u32), ClashFixed> {
        let doc = self.doc();
        let strip = StripId::Track(partner);
        let at = Some((hz, CLASH_CUT_DB));
        let row_of = |band: u32| eq4::band(band).map_or(0, |rows| rows.freq);
        let eqs = (doc.track(partner).into_iter())
            .flat_map(|t| t.channel.inserts.iter().enumerate())
            .filter(|(_, i)| i.as_ref().and_then(|i| i.kind()) == Some(ModelEffect::Eq4))
            .map(|(slot, _)| slot);
        for slot in eqs {
            if let Ok((edit, band)) = add_eq_band(doc, strip, slot, at) {
                return Ok((edit, slot, row_of(band)));
            }
        }
        let slot = self.empty_slot(partner).ok_or(ClashFixed::NoSlot)?;
        let added = add_effect(doc, strip, slot, ModelEffect::Eq4).map_err(|_| ClashFixed::Not)?;
        let (banded, band) =
            add_eq_band(&added.doc, strip, slot, at).map_err(|_| ClashFixed::Not)?;
        Ok((
            Edit {
                doc: banded.doc,
                step: added.step,
            },
            slot,
            row_of(band),
        ))
    }

    /// A new dynamic EQ that listens to the chosen track, with the band's bell set.
    fn duck_edit(
        &self,
        chosen: TrackId,
        partner: TrackId,
        band: usize,
        at: &PartnerBand,
    ) -> Result<(Edit, usize, u32), ClashFixed> {
        let doc = self.doc();
        if !can_listen(doc, partner, chosen) {
            return Err(ClashFixed::CannotDuck);
        }
        let strip = StripId::Track(partner);
        let slot = self.empty_slot(partner).ok_or(ClashFixed::NoSlot)?;
        let added =
            add_effect(doc, strip, slot, ModelEffect::DynamicEq).map_err(|_| ClashFixed::Not)?;
        let bell = DUCK_BELL[band];
        let threshold = duck_threshold(at.level_db);
        let rows = [
            (dynamic_eq::FREQUENCY, at.hz as f32),
            (dynamic_eq::THRESHOLD, threshold as f32),
            (dynamic_eq::GAIN, CLASH_DUCK_DB),
        ];
        let mut now = added.doc;
        for (param, value) in rows {
            let param = dynamic_eq::of(bell, param);
            match set_param(&now, strip, slot, ModelEffect::DynamicEq, param, value) {
                Ok(e) => now = e.doc,
                Err(EditError::Unchanged) => {}
                Err(_) => return Err(ClashFixed::Not),
            }
        }
        let keyed = set_key(&now, partner, slot, Some(chosen)).map_err(|_| ClashFixed::Not)?;
        Ok((
            Edit {
                doc: keyed.doc,
                step: added.step,
            },
            slot,
            dynamic_eq::of(bell, dynamic_eq::GAIN),
        ))
    }
}

#[cfg(test)]
mod tests;
