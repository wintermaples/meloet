//! Round 14 O2: 「ペダルのにごり取り」 (spec 3, round 14 O2; docs/architecture.md 27-34). The
//! rules are `meloet_model::controls::pedal`; here the list for the screen and the one step.

use std::sync::Arc;

use meloet_model::controls::pedal::{self, PedalSpot};
use meloet_model::song::{Clip, Take};
use meloet_model::{ChordLane, Timeline};
use meloet_protocol::{PedalFixView, PedalMoveView, PedalSpotKind, PedalSpotView};

use super::{Play, indexes};
use crate::state::Effect;

/// The spots last read and everything they were read from. The view is made on every input
/// that is published; reading the chords of a long take each time would be felt in a drag.
pub(super) struct PedalSeen {
    take: Arc<Take>,
    place: (u64, u64, i64),
    timeline: Arc<Timeline>,
    chords: Arc<ChordLane>,
    view: PedalFixView,
}

impl PedalSeen {
    fn is_of(&self, c: &Clip, timeline: &Arc<Timeline>, chords: &Arc<ChordLane>) -> bool {
        let shown = c.active_take();
        Arc::ptr_eq(&self.take, &shown.take)
            && self.place == (c.start, c.end, shown.offset)
            && Arc::ptr_eq(&self.timeline, timeline)
            && Arc::ptr_eq(&self.chords, chords)
    }
}

fn spot_view(s: PedalSpot) -> PedalSpotView {
    let moved = |m: Option<(u64, u64)>| m.map(|(from, to)| PedalMoveView { from, to });
    PedalSpotView {
        at: s.at,
        until: s.until,
        kind: match s.kind {
            pedal::PedalSpotKind::LateRelease => PedalSpotKind::LateRelease,
            pedal::PedalSpotKind::EarlyRepress => PedalSpotKind::EarlyRepress,
            pedal::PedalSpotKind::NoChange => PedalSpotKind::NoChange,
            pedal::PedalSpotKind::FingerHeld => PedalSpotKind::FingerHeld,
        },
        grade: s.grade,
        late_ms: s.late_ms,
        ring_ms: s.ring_ms,
        keys: s.keys,
        held: s.held,
        release: moved(s.release),
        repress: moved(s.repress),
    }
}

impl Play {
    /// `PianoRollView::pedal`.
    pub(super) fn pedal_view(&self) -> PedalFixView {
        let Some(c) = self.shown() else {
            return PedalFixView::default();
        };
        let doc = self.doc();
        let mut seen = self.pedal_seen.borrow_mut();
        if let Some(s) = seen
            .as_ref()
            .filter(|s| s.is_of(c, &doc.timeline, &doc.chords))
        {
            return s.view.clone();
        }
        let spots = pedal::pedal_spots(doc, c.id).unwrap_or_default();
        let view = PedalFixView {
            spots: spots.into_iter().map(spot_view).collect(),
        };
        let shown = c.active_take();
        *seen = Some(PedalSeen {
            take: shown.take.clone(),
            place: (c.start, c.end, shown.offset),
            timeline: doc.timeline.clone(),
            chords: doc.chords.clone(),
            view: view.clone(),
        });
        view
    }

    /// `Command::FixPedal`.
    pub fn fix_pedal(&mut self, take: u32, spots: &[u32], effects: &mut Vec<Effect>) {
        let Some(clip) = self.aimed(take) else {
            return;
        };
        let edited = pedal::fix_pedal(self.doc(), clip, &indexes(spots));
        self.apply_notes(edited, effects);
    }
}

#[cfg(test)]
mod tests;
