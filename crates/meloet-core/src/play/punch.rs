//! 「パンチ」 and 「録音の範囲」 (spec 3, V4): the switch and the range, kept in the song's
//! session (no step). What a recording does with them is in `Play::record` and
//! `Play::finish`; what it keeps is `meloet_model::record`'s `punched`.

use meloet_model::{MAX_TICK, TickRange};
use meloet_protocol::TickSpan;

use super::Play;

/// The range 「パンチ」 makes when there is none and no clip is selected.
const DEFAULT_PUNCH_BARS: u64 = 2;

impl Play {
    /// 「録音の範囲」 while 「パンチ」 is on.
    pub(super) fn punch_on(&self) -> Option<TickRange> {
        let session = &self.song.session;
        session.punch_range.filter(|_| session.punch_on)
    }

    pub fn punch_span(&self) -> Option<TickSpan> {
        self.song.session.punch_range.map(|r| TickSpan {
            start: r.start(),
            end: r.end(),
        })
    }

    pub fn toggle_punch(&mut self) {
        if self.busy() {
            return;
        }
        let before = (self.song.session.punch_on, self.song.session.punch_range);
        let on = !self.song.session.punch_on;
        if on && self.song.session.punch_range.is_none() {
            self.song.session.punch_range = self.first_punch_range();
        }
        self.song.session.punch_on = on && self.song.session.punch_range.is_some();
        self.punch_kept(before);
    }

    /// The song keeps the switch and the range, though no step does (as the monitor's
    /// effects): its file needs writing again when they changed.
    fn punch_kept(&mut self, before: (bool, Option<TickRange>)) {
        if before != (self.song.session.punch_on, self.song.session.punch_range) {
            self.unsaved_anyway = true;
            self.changes += 1;
        }
    }

    /// The span of the selected clips, else 2 bars from the bar of the play line.
    fn first_punch_range(&self) -> Option<TickRange> {
        let doc = self.doc();
        let chosen = (self.clips_sel.iter())
            .filter_map(|&c| doc.clip(c))
            .map(|(_, c)| c.range())
            .reduce(TickRange::union);
        chosen.or_else(|| {
            let map = self.map();
            let head = map.meter_at(self.play_line());
            TickRange::new(
                head.bar_tick,
                map.tick_of_bar(head.bar + DEFAULT_PUNCH_BARS).min(MAX_TICK),
            )
        })
    }

    pub fn set_punch_range(&mut self, start: u64, end: u64) {
        if self.busy() {
            return;
        }
        if let Some(range) = TickRange::new(start, end.min(MAX_TICK)) {
            let before = (self.song.session.punch_on, self.song.session.punch_range);
            self.song.session.punch_range = Some(range);
            // As a loop drawn on the ruler turns the loop on.
            self.song.session.punch_on = true;
            self.punch_kept(before);
        }
    }
}
