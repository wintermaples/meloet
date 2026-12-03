//! The section lane (docs/architecture.md 27-19). The boxes dragged, the color
//! of a box, the jump at the end of the bar, and 「並べかえの試し聞き」.
//!
//! 「並べかえの試し聞き」 is the song-swap arm of the listen-only state (`listen.rs`): the
//! engine plays another `Doc`, the song as 「この順にする」 would make it, while the song, its
//! history and what the screen is shown of the song stay as they are. What the engine is
//! told of a `Doc` and the two differ in (the notes and vocal clips of every seat, the
//! lanes, the tempo map) is told from the other one when it goes on, and from the song again
//! when it goes off ([`Play::tell_doc`], the diff a step makes). It lasts while it plays: a
//! stop, a step, undo, another song, a new stream and another listen-only state end it,
//! the transport stops, and the position is where it was before.

use std::sync::Arc;

use meloet_model::edit::{Edit, EditError};
use meloet_model::sections::{self, Placed, Section};
use meloet_model::{Doc, MarkerId, StepKind, TICKS_PER_QUARTER, TempoMap, TrackColor};
use meloet_protocol::{
    HeardPieceView, SECTION_ORDER_MAX, SectionBoxView, SectionJumpView, SectionLaneView,
    SectionUse, SectionsHeardView, StatusMessage, TransportState,
};

use super::Play;
use super::listen::Listening;
use super::told::HeardBy;
use crate::feed::EngineOp;
use crate::state::Effect;

/// How long before a bar line a box must be pressed for the song to jump on that line: the
/// engine is ahead of what is heard by the output's delay, and a jump it is told of too
/// late does nothing. Pressed later, the song jumps a bar on.
const JUMP_LEAD_US: f64 = 200_000.0;

/// What is made for the `Doc` that is heard gets its ids from here on. The song gives its
/// ids out from the low end, so a clip or a lane made for listening never has the id of one
/// the song makes later: what the engine was told by id is told again when the song comes
/// back.
const HEARD_IDS: u32 = 1 << 31;

/// Another order of the sections, heard in place of the song.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionsHeard {
    order: Vec<MarkerId>,
    /// The song in that order.
    doc: Arc<Doc>,
    /// The pieces of the song where they are in `doc`, and the entry of `order` each is.
    pieces: Vec<(Placed, Option<u32>)>,
}

impl SectionsHeard {
    fn view(&self) -> SectionsHeardView {
        SectionsHeardView {
            order: self.order.iter().map(|m| m.0).collect(),
            pieces: (self.pieces.iter())
                .map(|&(p, entry)| HeardPieceView {
                    at: p.at,
                    from: p.from,
                    to: (p.to != u64::MAX).then_some(p.to),
                    entry,
                })
                .collect(),
        }
    }
}

/// What the engine was told in place of the song.
#[derive(Debug)]
struct Told {
    doc: Arc<Doc>,
    /// Where the song was before: it is there again afterwards.
    back: u64,
}

#[derive(Debug, Clone, Copy)]
struct Jump {
    marker: MarkerId,
    at: u64,
    /// The last place heard: a place before it, or at `at` or later, says the jump is over.
    seen: u64,
}

#[derive(Debug, Default)]
pub(crate) struct SectionSide {
    told: Option<Told>,
    jump: Option<Jump>,
}

impl Play {
    pub(super) fn sections_view(&self) -> SectionLaneView {
        let doc = self.doc();
        let map = self.map();
        let boxes = (sections::section_boxes(doc, &map).into_iter())
            .filter_map(|b| {
                let m = doc.marker(b.marker)?;
                Some(SectionBoxView {
                    marker: m.id.0,
                    name: m.name.clone(),
                    color: m.color.map(TrackColor::get),
                    from: b.from,
                    to: b.to,
                    bars: b.bars,
                })
            })
            .collect();
        let heard = match self.listening() {
            Some(Listening::Sections(heard)) if self.sections.told.is_some() => Some(heard.view()),
            _ => None,
        };
        SectionLaneView {
            boxes,
            heard,
            jump: self.sections.jump.map(|j| SectionJumpView {
                marker: j.marker.0,
                at: j.at,
            }),
        }
    }

    /// A box dragged to the head of the box of `before` (`None`: after the last), or a copy
    /// of it with Alt. Returns the notice to show.
    pub fn move_section(
        &mut self,
        marker: u32,
        before: Option<u32>,
        copy: bool,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let before = before.map(MarkerId);
        let edited = sections::move_section(self.doc(), MarkerId(marker), before, copy);
        self.section_step(edited, effects)
    }

    /// 「この順にする」. Returns the notice to show.
    pub fn reorder_sections(
        &mut self,
        order: &[u32],
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() || order.len() > SECTION_ORDER_MAX {
            return None;
        }
        let order: Vec<MarkerId> = order.iter().map(|&m| MarkerId(m)).collect();
        let edited = sections::reorder_sections(self.doc(), &order);
        self.section_step(edited, effects)
    }

    pub fn set_section_color(&mut self, marker: u32, color: Option<u8>, effects: &mut Vec<Effect>) {
        let color = match color {
            Some(n) => match TrackColor::new(n) {
                Some(color) => Some(color),
                None => return,
            },
            None => None,
        };
        if self.busy() {
            return;
        }
        let edited = meloet_model::timeline::set_marker_color(self.doc(), MarkerId(marker), color);
        if let Ok(e) = edited {
            let _made = self.apply(e, effects);
        }
    }

    /// A box pressed. While the song plays it goes on from the head of the box at the end of
    /// the bar that plays (at the loop's end, when that comes first); stopped, the position
    /// goes there at once. Nothing while recording, and while another order is heard.
    pub fn jump_to_section(&mut self, marker: u32, effects: &mut Vec<Effect>) {
        if self.busy() || self.sections.told.is_some() {
            return;
        }
        let map = self.map();
        let boxes = sections::section_boxes(self.doc(), &map);
        let Some(to) = boxes.iter().find(|b| b.marker.0 == marker).map(|b| b.from) else {
            return;
        };
        let now = match (self.state, self.heard.and_then(|h| h.moving_tick())) {
            (TransportState::Playing, Some(now)) => now,
            (TransportState::Playing, None) => self.position,
            _ => {
                self.locate(to, effects);
                return;
            }
        };
        let lead = map.tempo_at(now as f64) * TICKS_PER_QUARTER as f64 / 60.0 * JUMP_LEAD_US / 1e6;
        let from = now + lead.ceil() as u64;
        let mut at = map.bar_at_or_after(from.max(1));
        if let Some(range) = self.loop_on()
            && now < range.end()
            && range.end() <= at
        {
            at = range.end();
        }
        self.sections.jump = Some(Jump {
            marker: MarkerId(marker),
            at,
            seen: now,
        });
        effects.push(Effect::Engine(EngineOp::JumpAt { at, to }));
    }

    /// 「並べかえの試し聞き」: the song is heard in `order` from the head of entry `from`, and
    /// plays. Returns the notice to show.
    pub fn hear_sections(
        &mut self,
        order: &[u32],
        from: u32,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() || !can_play || self.auditioning() || order.len() > SECTION_ORDER_MAX {
            return None;
        }
        let order: Vec<MarkerId> = order.iter().map(|&m| MarkerId(m)).collect();
        let song = self.doc();
        let to = sections::section_order(song, &order).ok()?;
        let base = Doc {
            next_id: song.next_id.max(HEARD_IDS),
            ..song.clone()
        };
        let doc = match sections::arranged(&base, &to) {
            Ok(doc) => doc,
            // The order the song has: the song as it is.
            Err(EditError::Unchanged) => song.clone(),
            Err(EditError::OffTheSong) => return Some(StatusMessage::SongTooLong),
            Err(_) => return None,
        };
        // What 「この順にする」 would be refused for is not heard either.
        let as_step = Edit {
            doc,
            step: StepKind::ReorderSections {
                sections: order.len() as u32,
            },
        };
        if self.refuses(&as_step) {
            return None;
        }
        let placed = to.placed();
        // The pieces are what is before the first box (when there is something), the
        // entries, and the tail.
        let lead = placed.len() - 1 - order.len();
        let pieces: Vec<(Placed, Option<u32>)> = (placed.iter().enumerate())
            .map(|(i, &p)| {
                let entry = i.checked_sub(lead).filter(|&e| e < order.len());
                (p, entry.map(|e| e as u32))
            })
            .collect();
        let start = (pieces.iter())
            .find(|(_, entry)| *entry == Some(from))
            .map_or(0, |(p, _)| p.at);
        let doc = Arc::new(Doc {
            // Not a part of what is heard: it goes straight through.
            loop_range: None,
            ..as_step.doc
        });

        // The engine is told from the song, or from another order that is heard already.
        self.leave_heard(HeardBy::Sections, effects);
        if self.state == TransportState::Playing {
            self.stop(effects);
        }
        let (was, back) = match self.sections.told.take() {
            Some(told) => (told.doc, told.back),
            None => (Arc::new(self.doc().clone()), self.position),
        };
        self.tell_doc(&was, &doc, effects);
        effects.push(Effect::Engine(EngineOp::Loop {
            start: 0,
            end: 0,
            on: false,
        }));
        self.sections.jump = None;
        // Keys played from here on are heard at places of the other order: not what
        // 「さっきのを残す」 keeps.
        self.recent.forget();
        self.recent.lost_track();
        self.sections.told = Some(Told {
            doc: Arc::clone(&doc),
            back,
        });
        self.listen_to(Listening::Sections(SectionsHeard { order, doc, pieces }));
        self.position = start;
        self.homed_at_us = None;
        self.located_at_us = None;
        self.state = TransportState::Playing;
        self.last_heard = None;
        effects.push(Effect::Engine(EngineOp::Play { from: start }));
        None
    }

    /// The position was moved by hand: the engine forgot the jump that waited.
    pub(super) fn sections_located(&mut self) {
        self.sections.jump = None;
    }

    /// Whether another order of the song is heard.
    pub fn hears_sections(&self) -> bool {
        self.sections.told.is_some()
    }

    /// The engine has the song again, stopped where it was before. Nothing when it has.
    pub fn end_hear_sections(&mut self, effects: &mut Vec<Effect>) {
        if let Some(was) = self.leave_heard_song(effects) {
            let song = Arc::new(self.doc().clone());
            self.tell_doc(&was, &song, effects);
        }
    }

    /// After every input: what is heard in place of the song ends with its play, and when
    /// another listen-only state took its place; a jump that waited is over when the song
    /// is past it.
    pub fn sync_heard_song(&mut self, effects: &mut Vec<Effect>) {
        // A proposal that came to be heard takes the place of a cell of the take table,
        // before `sync_heard_proposal` tells the engine what plays of it.
        if matches!(self.listening(), Some(Listening::Proposal(_))) && self.hears_take_line() {
            if self.state == TransportState::Playing {
                self.stop(effects);
            }
            self.leave_heard(HeardBy::Proposal, effects);
        }
        let on = matches!(self.listening(), Some(Listening::Sections(_)));
        if self.sections.told.is_some() && (!on || self.state != TransportState::Playing) {
            self.end_hear_sections(effects);
        }
        if let Some(jump) = &mut self.sections.jump {
            let now = match self.heard.and_then(|h| h.moving_tick()) {
                Some(now) if self.state == TransportState::Playing => Some(now),
                _ if self.state == TransportState::Playing => Some(jump.seen),
                _ => None,
            };
            match now {
                Some(now) if jump.seen <= now && now < jump.at => jump.seen = now,
                _ => self.sections.jump = None,
            }
        }
    }

    /// Ends what is heard in place of the song, for one who tells the engine the song
    /// anew: the transport stops, the position and the loop are the song's again. Returns
    /// the `Doc` the engine still has, to tell it the song from.
    pub(super) fn leave_heard_song(&mut self, effects: &mut Vec<Effect>) -> Option<Arc<Doc>> {
        self.sections.jump = None;
        let told = self.sections.told.take()?;
        if matches!(self.listening(), Some(Listening::Sections(_))) {
            self.end_listening();
        }
        if self.state == TransportState::Playing {
            self.stop(effects);
        }
        self.recent.forget();
        self.recent.lost_track();
        self.position = told.back;
        self.homed_at_us = None;
        self.located_at_us = Some(self.now_us);
        effects.push(Effect::Engine(EngineOp::Locate { tick: told.back }));
        self.send_loop(effects);
        Some(told.doc)
    }

    /// Tells the engine `to` where it has `was`: what a step from one to the other would
    /// tell it of the notes, the vocal clips, the lanes and the tempo map. The two have the
    /// same tracks, instruments and mixer.
    pub(super) fn tell_doc(&mut self, was: &Doc, to: &Doc, effects: &mut Vec<Effect>) {
        // The rules that tell the engine read the song: for them, `to` is the song.
        let song = std::mem::replace(&mut self.song.doc, to.clone());
        self.sync_seats(was, effects);
        self.send_automation(false, effects);
        if to.timeline != was.timeline {
            effects.push(Effect::Engine(self.tempo_op()));
        }
        self.song.doc = song;
    }
}

/// `MarkerView::section` of each marker, in the order of `Doc::markers`: from the marker to
/// the next one that is later, after the last one to the latest clip end up to the head of
/// a bar.
pub(crate) fn section_uses(doc: &Doc) -> Vec<SectionUse> {
    let map = TempoMap::new(&doc.timeline);
    let end = sections::song_end(doc, &map);
    (doc.markers.iter())
        .map(|m| match sections::section_from(doc, &map, m.tick, end) {
            Section::Usable { .. } => SectionUse::Usable,
            Section::NotOnBars => SectionUse::NotOnBars,
            Section::Empty => SectionUse::Empty,
        })
        .collect()
}

#[cfg(test)]
mod tests;
