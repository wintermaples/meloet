//! Keys takes compared note by note: the take the piano roll compares the
//! shown take with, 「こちらをもらう」 and 「真ん中をとる」. The rules:
//! `meloet_model::notes::keycomp`.

use meloet_model::notes;
use meloet_model::song::Clip;
use meloet_model::{ClipId, TakeId};
use meloet_protocol::{TakeCompareView, TakePairView};

use super::{Play, indexes};
use crate::state::Effect;

impl Play {
    /// `NotesCommand::CompareTake`. `true` when what the piano roll shows changed.
    pub fn compare_take(&mut self, clip: u32, number: Option<u32>) -> bool {
        let before = self.take_compare;
        self.take_compare = number.and_then(|number| {
            let c = self.shown().filter(|c| c.id == ClipId(clip))?;
            let index = (number as usize).checked_sub(1)?;
            let other = c.keys().get(index).filter(|_| index != c.active)?;
            Some((c.id, other.take.id))
        });
        before != self.take_compare
    }

    /// The take number (from 0) the shown clip `c` is compared with: one of its takes other
    /// than the shown one.
    fn compared_with(&self, c: &Clip) -> Option<usize> {
        let (clip, other) = self.take_compare?;
        let index = c.keys().iter().position(|t| t.take.id == other)?;
        (clip == c.id && index != c.active).then_some(index)
    }

    /// `PianoRollView::compare`.
    pub(super) fn take_compare_view(&self) -> Option<TakeCompareView> {
        let c = self.shown()?;
        let index = self.compared_with(c)?;
        let other = &c.keys()[index];
        let compared = notes::compare(c, index)?;
        let u = |v: &[usize]| v.iter().map(|&i| i as u32).collect();
        Some(TakeCompareView {
            other: other.take.id.0,
            number: index as u32 + 1,
            offset: other.offset,
            only_mine: u(&compared.only_mine),
            only_theirs: u(&compared.only_theirs),
            changed: (compared.pairs.iter())
                .filter(|p| p.moved || p.velocity)
                .map(|p| TakePairView {
                    mine: p.mine as u32,
                    theirs: p.theirs as u32,
                    moved: p.moved,
                    velocity: p.velocity,
                })
                .collect(),
        })
    }

    /// `NotesCommand::TakeFromTake`.
    pub fn take_from_take(
        &mut self,
        take: u32,
        other: u32,
        mine: &[u32],
        theirs: &[u32],
        effects: &mut Vec<Effect>,
    ) {
        let Some(clip) = self.aimed(take) else {
            return;
        };
        let (mine, theirs) = (indexes(mine), indexes(theirs));
        let edited = notes::take_from(self.doc(), clip, TakeId(other), &mine, &theirs);
        let _made = self.apply_notes(edited, effects);
    }

    /// `NotesCommand::MedianTake`.
    pub fn median_take(&mut self, take: u32, numbers: &[u32], effects: &mut Vec<Effect>) {
        let Some(clip) = self.aimed(take) else {
            return;
        };
        let Some(c) = self.shown() else {
            return;
        };
        let ids: Option<Vec<TakeId>> = (numbers.iter())
            .map(|&n| {
                let index = (n as usize).checked_sub(1)?;
                c.keys().get(index).map(|t| t.take.id)
            })
            .collect();
        let Some(ids) = ids else {
            return;
        };
        if let Ok(e) = notes::median_take(self.doc(), clip, &ids) {
            let _made = self.apply(e, effects);
        }
    }
}

#[cfg(test)]
mod tests;
