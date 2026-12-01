//! Round 14 M10, the loudness of two whole mixes matched (spec 3 M10; docs/architecture.md
//! 27-18; user:2026-12-01). The two cannot be measured at the same place of the song at once,
//! so the song is rendered over one stretch twice, with its own mix and with the mix heard,
//! by the export's thread (faster than it plays, with no sound), and the integrated loudness
//! of each (BS.1770, gated) is measured at the master (`crate::state::mix_match` runs the
//! jobs). With 「音量をそろえる」 the louder of the two is brought down by the difference with
//! a listen-only gain after the master's inserts (`Listen::trim`), whichever of 「この時」 and
//! 「今」 that is: nothing is brought up, at most `COMPARE_MATCH_MOST_DB`.
//!
//! A change of the song while the mix is heard (a note, a clip, the tempo, the loop range)
//! measures anew: the number shown and the gain stay until the new number comes. Silence (no
//! block over the gates in one of the two) and a rendering that fails bring nothing down.

use std::sync::Arc;

use meloet_model::mix_snapshots::apply_mix;
use meloet_model::{Doc, Gain, MarkerId, TickRange, sections};
use meloet_protocol::{
    COMPARE_MATCH_MOST_DB, MIX_MATCH_HERE_BARS, MixLevelState, MixLevelView, MixMatchOver,
};

use super::Play;
use super::listen::Listening;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct MixLevel {
    /// 「音量をそろえる」.
    matched: bool,
    over: MixMatchOver,
    /// For `MixMatchOver::Here`: the head of the bar it starts at.
    here: u64,
    /// `over` as the song is now; `None`: not there.
    span: Option<TickRange>,
    /// The number of the measurement wanted now: one is never given twice.
    serial: u32,
    state: MixLevelState,
    /// How many dB louder the mix heard is than the song's own, to 0.1 dB.
    louder: Option<f32>,
}

impl MixLevel {
    pub(super) fn new(over: MixMatchOver, here: u64) -> MixLevel {
        MixLevel {
            matched: true,
            over,
            here,
            span: None,
            serial: 0,
            state: MixLevelState::Idle,
            louder: None,
        }
    }

    /// The listen-only gain of the master while `then` (「この時」) or the song's own mix is
    /// heard: the louder of the two comes down by the difference.
    pub(super) fn trim(&self, then: bool) -> Option<Gain> {
        let louder = self.louder.filter(|_| self.matched)?;
        let by = f64::from(louder.clamp(-COMPARE_MATCH_MOST_DB, COMPARE_MATCH_MOST_DB));
        match then {
            true if by > 0.0 => Some(Gain::from_db(-by)),
            false if by < 0.0 => Some(Gain::from_db(by)),
            _ => None,
        }
    }
}

fn tenths(db: f64) -> f32 {
    ((db * 10.0).round() / 10.0) as f32
}

/// What the rules render to measure the mix heard (`Play::mix_measure`).
#[derive(Debug, Clone)]
pub(crate) struct MixMeasure {
    pub serial: u32,
    pub span: TickRange,
    /// The song with its own mix, and with the mix heard.
    pub own: Arc<Doc>,
    pub then: Arc<Doc>,
}

impl Play {
    fn heard_level(&self) -> Option<&MixLevel> {
        match self.listening()? {
            Listening::Mix(listen) => Some(&listen.level),
            // round 14 AI3
            Listening::Proposal(heard) => Some(&heard.level),
            _ => None,
        }
    }

    fn heard_level_mut(&mut self) -> Option<&mut MixLevel> {
        match self.listening_mut()? {
            Listening::Mix(listen) => Some(&mut listen.level),
            Listening::Proposal(heard) => Some(&mut heard.level),
            _ => None,
        }
    }

    /// Where the stretch is measured at first: over the loop while the loop is on, else from
    /// the head of the bar the play line is in.
    pub(super) fn level_at_first(&self) -> MixLevel {
        let over = match self.loop_on() {
            Some(_) => MixMatchOver::Loop,
            None => MixMatchOver::Here,
        };
        MixLevel::new(over, self.bar_head(self.play_line()))
    }

    /// `over` in ticks, as the song is now.
    fn level_span(&self, over: MixMatchOver, here: u64) -> Option<TickRange> {
        let doc = self.doc();
        match over {
            MixMatchOver::Loop => doc.loop_range,
            MixMatchOver::Here => {
                let map = self.map();
                let bar = map.meter_at(here).bar + u64::from(MIX_MATCH_HERE_BARS);
                TickRange::new(here, map.tick_of_bar(bar))
            }
            MixMatchOver::Section { marker } => {
                let boxes = sections::section_boxes(doc, &self.map());
                let found = boxes.into_iter().find(|b| b.marker == MarkerId(marker))?;
                TickRange::new(found.from, found.to)
            }
            MixMatchOver::Song => TickRange::new(0, sections::last_clip_end(doc)),
        }
    }

    /// The mix heard is measured anew under a number of its own: its stretch is taken as the
    /// song has it now, and nothing is measured when the mix is the song's or there is no
    /// stretch (nothing is brought down then).
    pub(super) fn level_again(&mut self) {
        let same = match self.listening() {
            Some(Listening::Mix(listen)) => listen.diff_is_empty(),
            Some(Listening::Proposal(heard)) => heard.as_song(),
            _ => return,
        };
        let Some(level) = self.heard_level() else {
            return;
        };
        let span = self.level_span(level.over, level.here);
        let serial = self.next_listen_serial();
        let Some(level) = self.heard_level_mut() else {
            return;
        };
        level.span = span;
        level.serial = serial;
        if same || span.is_none() {
            level.state = MixLevelState::Idle;
            level.louder = None;
        } else {
            level.state = MixLevelState::Measuring { percent: 0 };
        }
    }

    /// `Command::SetListenMixMatch`.
    pub fn set_listen_mix_match(&mut self, on: bool) {
        if let Some(level) = self.heard_level_mut() {
            level.matched = on;
        }
    }

    /// `Command::MeasureListenMix`.
    pub fn measure_listen_mix(&mut self, over: MixMatchOver) {
        let here = self.bar_head(self.play_line());
        let Some(level) = self.heard_level_mut() else {
            return;
        };
        level.over = over;
        if over == MixMatchOver::Here {
            level.here = here;
        }
        self.level_again();
    }

    /// The number of the measurement the mix heard waits for; `None`: none.
    pub(crate) fn mix_measure_wanted(&self) -> Option<u32> {
        let level = self.heard_level()?;
        matches!(level.state, MixLevelState::Measuring { .. }).then_some(level.serial)
    }

    /// The two songs to render for the measurement numbered `serial`, while it is wanted.
    pub(crate) fn mix_measure(&self, serial: u32) -> Option<MixMeasure> {
        let level = self.heard_level()?;
        if self.mix_measure_wanted() != Some(serial) {
            return None;
        }
        let own = self.doc();
        let then = match self.listening()? {
            Listening::Mix(listen) => Arc::new(apply_mix(own, listen.mix(), None, None).ok()?.doc),
            Listening::Proposal(heard) => heard.whole().clone(),
            _ => return None,
        };
        Some(MixMeasure {
            serial,
            span: level.span?,
            own: Arc::new(own.clone()),
            then,
        })
    }

    /// How far the measurement `serial` is, 0..=100.
    pub(crate) fn mix_measure_progress(&mut self, serial: u32, percent: u8) {
        if let Some(level) = self.heard_level_mut()
            && level.serial == serial
            && matches!(level.state, MixLevelState::Measuring { .. })
        {
            level.state = MixLevelState::Measuring {
                percent: percent.min(100),
            };
        }
    }

    /// The integrated loudness (LUFS) of the song's own mix and of the mix heard over the
    /// stretch of `serial`; `None` for one with no block over the gates.
    pub(crate) fn mix_measured(&mut self, serial: u32, own: Option<f32>, then: Option<f32>) {
        let Some(level) = self.heard_level_mut().filter(|l| l.serial == serial) else {
            return;
        };
        let both = (own.zip(then)).filter(|(a, b)| a.is_finite() && b.is_finite());
        match both {
            Some((own, then)) => {
                level.louder = Some(tenths(f64::from(then) - f64::from(own)));
                level.state = MixLevelState::Measured;
            }
            None => {
                level.louder = None;
                level.state = MixLevelState::Silent;
            }
        }
    }

    /// The stretch of `serial` could not be rendered.
    pub(crate) fn mix_measure_failed(&mut self, serial: u32) {
        if let Some(level) = self.heard_level_mut().filter(|l| l.serial == serial) {
            level.louder = None;
            level.state = MixLevelState::Failed;
        }
    }

    /// `MixListenView::level`.
    pub(super) fn level_view(&self, level: &MixLevel) -> MixLevelView {
        MixLevelView {
            matched: level.matched,
            over: level.over,
            bars: level.span.map(|r| self.bars(r)),
            louder_db: level.louder,
            state: level.state,
        }
    }
}

#[cfg(test)]
mod tests;
