//! 「AI に見せる」 (round 14 AI4; docs/architecture.md 27-39): the latest point, kept until
//! the person points again or clears it, or another song takes the place of this one.

use meloet_protocol::{AI_NOTE_MAX, AiPointView, StatusMessage};

use super::Model;
use crate::ai_point::AiPointed;

#[derive(Debug, Default)]
pub(super) struct PointSide {
    held: Option<Held>,
}

#[derive(Debug)]
struct Held {
    at_us: u64,
    /// The song's `serial` and `changes` when pointed.
    serial: u32,
    changes: u64,
    pointed: AiPointed,
}

/// The spaces at the ends taken off, at most [`AI_NOTE_MAX`] characters.
fn note_of(text: &str) -> String {
    let cut: String = text.trim().chars().take(AI_NOTE_MAX).collect();
    cut.trim_end().to_owned()
}

impl Model {
    /// `Command::PointForAi`. Not while the AI link is off.
    pub(super) fn point_for_ai(&mut self, note: &str) {
        if !self.ai.on {
            return;
        }
        self.ai_point.held = Some(Held {
            at_us: self.now_us,
            serial: self.play.serial(),
            changes: self.play.changes(),
            pointed: self.play.ai_pointed(note_of(note)),
        });
        self.notice = Some(StatusMessage::PointedForAi);
    }

    /// `Command::ClearAiPoint`.
    pub(super) fn clear_ai_point(&mut self) {
        self.ai_point.held = None;
    }

    /// The point, while it is of the song open now and the AI link is on.
    fn held_point(&self) -> Option<&Held> {
        (self.ai_point.held.as_ref()).filter(|h| self.ai.on && h.serial == self.play.serial())
    }

    pub(super) fn ai_point_view(&self) -> Option<AiPointView> {
        self.held_point().map(|h| AiPointView {
            note: h.pointed.note.clone(),
        })
    }

    /// `AiAsk::Pointed`.
    pub(super) fn ai_pointed_now(&self) -> Option<AiPointed> {
        let held = self.held_point()?;
        Some(AiPointed {
            changed_since: held.changes != self.play.changes(),
            seconds_ago: self.now_us.saturating_sub(held.at_us) / 1_000_000,
            ..held.pointed.clone()
        })
    }
}

#[cfg(test)]
mod tests;
