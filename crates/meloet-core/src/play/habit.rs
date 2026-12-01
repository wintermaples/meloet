//! Round 14 E11: 「クセを残す」 of the quantize panel and 「タイミングのクセ」 (spec 3, round
//! 14 E11; docs/architecture.md 27-31). The setting is one of the quantize settings of the
//! session; the quantize itself is `meloet_model::quantize`, which reads it there.

use meloet_model::quantize::habit::HABIT_MIN_HITS;
use meloet_model::quantize::habit_chart;
use meloet_protocol::{HabitCellView, HabitChartView, HabitView};

use super::Play;

fn narrow(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

fn signed(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Play {
    /// `Command::SetKeepHabit`.
    pub fn set_keep_habit(&mut self, keep: bool) {
        let q = &mut self.song.session.roll.quantize;
        *q = q.with_habit(keep);
    }

    /// `PianoRollView::habit`. The chart is measured only while 「クセを残す」 is on. With
    /// 「ノリの親」 as the 型, it is measured against the parent's keys alone: the sounds of
    /// its vocal clips are heard only when a quantize asks for them.
    pub fn habit_view(&self) -> HabitView {
        let q = self.song.session.roll.quantize;
        let chart = (self.shown().filter(|_| q.keep_habit))
            .and_then(|c| Some((c.start, habit_chart(self.doc(), c.id, q, &[])?)))
            .map(|(head, chart)| {
                let tempo = self.map().tempo_at(head as f64);
                let quarter = meloet_model::TICKS_PER_QUARTER as f64;
                HabitChartView {
                    bar: narrow(chart.bar),
                    beat: narrow(chart.beat),
                    step: narrow(chart.step),
                    tick_nanos: (60e9 / (tempo * quarter)).round() as u32,
                    min_hits: HABIT_MIN_HITS as u32,
                    cells: (chart.cells.iter())
                        .map(|c| HabitCellView {
                            at: narrow(c.at),
                            hits: c.hits as u32,
                            middle: signed(c.middle),
                            spread: narrow(c.spread),
                            kept: signed(c.kept),
                        })
                        .collect(),
                }
            });
        HabitView {
            keep: q.keep_habit,
            chart,
        }
    }
}

#[cfg(test)]
mod tests;
