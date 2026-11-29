//! Keyboard knobs (round 13 P5): a control change of a keyboard, by its channel and number,
//! tied to a fader, a pan, a send or a parameter of the song.
//!
//! A tie names its target by ids (a track, an insert, a parameter's number), so that undo,
//! renames and another order of the slots keep it on what it moves. One knob moves one
//! thing, and one thing is moved by one knob. A tie whose target is gone is dropped in the
//! same step that took the target away ([`drop_gone_ties`], from [`crate::History::apply`]),
//! so undo brings both back.

use std::sync::Arc;

use crate::TrackId;
use crate::automation::AutoTarget;
use crate::edit::{Edit, EditError};
use crate::history::StepKind;
use crate::instrument::InstrumentRef;
use crate::mixer::{Bus, InsertId, StripId};
use crate::song::Doc;

/// MIDI channels are 0..=15 (shown as 1..=16).
pub const CHANNELS: u8 = 16;
/// The highest control change a knob can be: 120..=127 are the channel mode messages (All
/// Notes Off and the like), never a knob.
pub const MAX_KNOB_CC: u8 = 119;

/// What a knob moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnobTarget {
    /// The fader of a track, a return or the master.
    Gain(StripId),
    Pan(StripId),
    Send(TrackId, Bus),
    /// A parameter of what sits in an insert slot of `strip`: its place in the table for an
    /// effect that comes with meloet, the plugin's own number for a plugin.
    Insert {
        strip: StripId,
        insert: InsertId,
        param: u32,
    },
    /// A parameter of the plugin that is the track's instrument (the plugin's own number), or
    /// a knob of a sound that comes with meloet (its place in `SoundKnob::ALL`), as
    /// [`AutoTarget::Instrument`].
    Instrument {
        track: TrackId,
        param: u32,
    },
}

impl KnobTarget {
    /// The track the target belongs to; `None` for a return, the master or a folder.
    pub fn track(self) -> Option<TrackId> {
        match self {
            KnobTarget::Gain(strip) | KnobTarget::Pan(strip) | KnobTarget::Insert { strip, .. } => {
                match strip {
                    StripId::Track(track) => Some(track),
                    StripId::Return(_) | StripId::Master | StripId::Folder(_) => None,
                }
            }
            KnobTarget::Send(track, _) | KnobTarget::Instrument { track, .. } => Some(track),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KnobTie {
    /// 0..[`CHANNELS`].
    pub channel: u8,
    /// 0..=[`MAX_KNOB_CC`].
    pub cc: u8,
    pub target: KnobTarget,
}

impl KnobTie {
    /// Whether the channel and the number can be a knob's.
    pub fn is_knob(channel: u8, cc: u8) -> bool {
        channel < CHANNELS && cc <= MAX_KNOB_CC
    }

    fn same_knob(&self, channel: u8, cc: u8) -> bool {
        (self.channel, self.cc) == (channel, cc)
    }
}

impl Doc {
    /// The tie of the knob `cc` on `channel`.
    pub fn knob_tie(&self, channel: u8, cc: u8) -> Option<&KnobTie> {
        self.knob_ties.iter().find(|t| t.same_knob(channel, cc))
    }

    /// Whether the song has what `target` moves.
    pub fn has_knob_target(&self, target: KnobTarget) -> bool {
        match target {
            KnobTarget::Gain(strip) | KnobTarget::Pan(strip) => self.channel(strip).is_some(),
            KnobTarget::Send(track, bus) => self.track(track).is_some() && self.returns.has(bus),
            KnobTarget::Insert {
                strip,
                insert,
                param,
            } => self.channel(strip).is_some_and(|c| {
                let held = c.inserts.iter().flatten();
                held.filter(|i| i.id == insert).any(|i| match i.kind() {
                    Some(kind) => kind.param(param).is_some(),
                    None => true,
                })
            }),
            KnobTarget::Instrument { track, param } => self
                .track(track)
                .is_some_and(|t| t.has_target(AutoTarget::Instrument { param })),
        }
    }
}

/// 「つまみを割り当てる」: the knob `cc` on `channel` moves `target` from now on. A tie the knob
/// had, and a tie of another knob to the same target, go in the same step. `NoSuchKnob`
/// when the song does not have the target or the numbers are no knob's; `Unchanged` when the
/// knob moves it already.
pub fn assign_knob(doc: &Doc, tie: KnobTie) -> Result<Edit, EditError> {
    if !KnobTie::is_knob(tie.channel, tie.cc) || !doc.has_knob_target(tie.target) {
        return Err(EditError::NoSuchKnob);
    }
    if doc.knob_ties.contains(&tie) {
        return Err(EditError::Unchanged);
    }
    let mut ties: Vec<KnobTie> = (doc.knob_ties.iter())
        .filter(|t| !t.same_knob(tie.channel, tie.cc) && t.target != tie.target)
        .copied()
        .collect();
    ties.push(tie);
    Ok(Edit {
        doc: Doc {
            knob_ties: Arc::new(ties),
            ..doc.clone()
        },
        step: StepKind::AssignKnob {
            channel: tie.channel,
            cc: tie.cc,
        },
    })
}

/// 「つまみを外す」. `NoSuchKnob` when the knob moves nothing.
pub fn remove_knob(doc: &Doc, channel: u8, cc: u8) -> Result<Edit, EditError> {
    if doc.knob_tie(channel, cc).is_none() {
        return Err(EditError::NoSuchKnob);
    }
    let ties = (doc.knob_ties.iter())
        .filter(|t| !t.same_knob(channel, cc))
        .copied()
        .collect();
    Ok(Edit {
        doc: Doc {
            knob_ties: Arc::new(ties),
            ..doc.clone()
        },
        step: StepKind::RemoveKnob { channel, cc },
    })
}

/// Lets go of the ties of `after` whose target is gone. A parameter of a track's instrument
/// goes with the instrument: another plugin, or another sound, has other parameters (as the
/// lanes of `edit::with_instrument`).
pub(crate) fn drop_gone_ties(before: &Doc, after: &mut Doc) {
    if after.knob_ties.is_empty() {
        return;
    }
    let other_sound = |track: TrackId| {
        let (Some(was), Some(is)) = (before.track(track), after.track(track)) else {
            return false;
        };
        match (&was.instrument, &is.instrument) {
            (InstrumentRef::Plugin(a), InstrumentRef::Plugin(b)) => a.key != b.key,
            (a, b) => a != b,
        }
    };
    let kept = |t: &KnobTie| {
        after.has_knob_target(t.target)
            && !matches!(t.target, KnobTarget::Instrument { track, .. } if other_sound(track))
    };
    if after.knob_ties.iter().all(kept) {
        return;
    }
    let ties = after
        .knob_ties
        .iter()
        .filter(|t| kept(t))
        .copied()
        .collect();
    after.knob_ties = Arc::new(ties);
}

#[cfg(test)]
mod tests;
