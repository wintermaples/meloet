//! The drawn view of the built-in EQ (round 14 M5; docs/architecture.md 27-17): a band dragged
//! (its rows heard as previews of `Preview::Param`, so `mixsync.rs` sends them as any drag's,
//! and one step on release), bands 5 to 8 put in use and out of it, and which slot's sound goes
//! to the watch ring for the spectrum behind the line (`mixsync.rs`, `sync_watch_slot`).

use meloet_model::effects::{EffectKind as ModelEffect, eq4};
use meloet_model::mixer::eq::{EqBandAt, add_eq_band, eq_band_rows, move_eq_band, remove_eq_band};
use meloet_model::{StripId, effects::eq_curve};
use meloet_protocol::InsertRef;

use super::Play;
use super::mixer::{Picked, Preview, strip_id};
use crate::state::Effect;

/// What the drawn view asks of the sound.
#[derive(Debug, Default)]
pub(super) struct EqSide {
    /// The parameters panel is in front and 「スペクトル」 is on.
    watch_wanted: bool,
}

impl Play {
    /// The EQ at `insert`, by the song's names; `None` when the slot holds no built-in EQ.
    fn eq_at(&self, insert: InsertRef) -> Option<(StripId, usize)> {
        let (strip, slot) = (strip_id(insert.strip), usize::from(insert.slot));
        let held = self.doc().insert(strip, slot)?;
        (held.kind() == Some(ModelEffect::Eq4)).then_some((strip, slot))
    }

    /// `SetEqBand`.
    pub fn set_eq_band(
        &mut self,
        insert: InsertRef,
        band: u8,
        at: EqBandAt,
        commit: bool,
        effects: &mut Vec<Effect>,
    ) {
        let Some((strip, slot)) = self.eq_at(insert) else {
            return;
        };
        let band = u32::from(band);
        let held = self.doc().insert(strip, slot);
        let in_use = held.is_some_and(|i| eq_curve::in_use(i.values(), band));
        let Some(rows) = held
            .filter(|_| in_use)
            .and_then(|i| eq_band_rows(i, band, at))
        else {
            return;
        };
        let all = eq4::band(band).map_or(Vec::new(), |b| {
            [Some(b.freq), Some(b.gain), b.width]
                .into_iter()
                .flatten()
                .collect()
        });
        self.mixer.previews_mut().retain(|p| {
            !matches!(*p, Preview::Param { strip: s, slot: x, param, .. }
                if s == strip && x == slot && all.contains(&param))
        });
        if !commit {
            let previews = rows.into_iter().map(|(param, value)| Preview::Param {
                strip,
                slot,
                kind: ModelEffect::Eq4,
                param,
                value,
            });
            self.mixer.previews_mut().extend(previews);
            return;
        }
        if let Ok(e) = move_eq_band(self.doc(), strip, slot, band, at) {
            self.apply(e, effects);
        }
    }

    /// `AddEqBand`: the band put in use becomes the chosen row.
    pub fn add_eq_band(
        &mut self,
        insert: InsertRef,
        at: Option<[f32; 2]>,
        effects: &mut Vec<Effect>,
    ) {
        let Some((strip, slot)) = self.eq_at(insert) else {
            return;
        };
        let at = at.map(|[freq, gain]| (freq, gain));
        if let Ok((e, band)) = add_eq_band(self.doc(), strip, slot, at) {
            self.apply(e, effects);
            if matches!(self.selected_pick(), Some(Picked::Effect(s, x, _)) if (*s, *x) == (strip, slot))
                && let Some(rows) = eq4::band(band)
            {
                self.select_param(Some(rows.freq));
            }
        }
    }

    /// `RemoveEqBand`.
    pub fn remove_eq_band(&mut self, insert: InsertRef, band: u8, effects: &mut Vec<Effect>) {
        let Some((strip, slot)) = self.eq_at(insert) else {
            return;
        };
        if let Ok(e) = remove_eq_band(self.doc(), strip, slot, u32::from(band)) {
            self.apply(e, effects);
        }
    }

    /// Whether the screen shows the drawn view with its spectrum (the panel in front, and
    /// 「スペクトル」 on); told after every input.
    pub fn want_eq_watch(&mut self, wanted: bool) {
        self.eq.watch_wanted = wanted;
    }

    /// The built-in EQ whose sound goes to the watch ring: the one the parameters panel shows,
    /// while its spectrum is wanted.
    pub(super) fn eq_watched(&self) -> Option<(StripId, usize)> {
        if !self.eq.watch_wanted {
            return None;
        }
        let Some(&Picked::Effect(strip, slot, ModelEffect::Eq4)) = self.selected_pick() else {
            return None;
        };
        let held = self.doc().insert(strip, slot)?;
        (held.kind() == Some(ModelEffect::Eq4)).then_some((strip, slot))
    }
}

#[cfg(test)]
mod tests;
