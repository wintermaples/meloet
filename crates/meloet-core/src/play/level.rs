//! The volume line of a vocal clip (docs/architecture.md 27-16): the intents
//! that put, move and take away its points, and the steps 「大きさをそろえる」 makes once
//! the words are measured (`state/level.rs`).

use std::sync::Arc;

use meloet_model::song::Clip;
use meloet_model::{
    ClipGain, ClipId, ClipLevel, FileClock, LevelPoint, TickRange, TrackId, WarpMap,
    add_level_point, clear_level, delete_level_point, even_level, move_level_point,
};
use meloet_protocol::{AudioClipState, LevelPointView};

use super::Play;
use crate::level::{ClipWord, LevelFileAsk, LevelKey, Word};
use crate::state::Effect;

/// A take of a clip that sounds in it: its place among the clip's takes, the ticks from the
/// clip's start it sounds over, and where its words are found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelTake {
    pub index: usize,
    pub from: u64,
    pub to: u64,
    pub ask: LevelFileAsk,
}

/// `AudioClipView::level`.
pub(super) fn level_view(level: &ClipLevel) -> Vec<LevelPointView> {
    (level.points().iter())
        .map(|p| LevelPointView {
            tick: p.tick,
            db: p.gain.db() as f32,
        })
        .collect()
}

/// The point of the line at `tick`.
fn point_at(clip: &Clip, tick: u64) -> Option<usize> {
    (clip.level.points())
        .binary_search_by_key(&tick, |p| p.tick)
        .ok()
}

impl Play {
    /// The vocal clip `clip` as the song has it now.
    pub(crate) fn vocal_clip(&self, clip: u32) -> Option<(TrackId, Arc<Clip>)> {
        let (t, c) = self.doc().clip(ClipId(clip))?;
        (!c.is_keys()).then(|| (t.id, c.clone()))
    }

    /// `AudioCommand::AddLevelPoint`.
    pub fn add_level_point(&mut self, clip: u32, tick: u64, db: f32, effects: &mut Vec<Effect>) {
        let Some(gain) = ClipGain::from_db(f64::from(db)) else {
            return;
        };
        if self.busy() {
            return;
        }
        if let Ok((e, _)) = add_level_point(self.doc(), ClipId(clip), tick, gain) {
            self.apply(e, effects);
        }
    }

    /// `AudioCommand::MoveLevelPoint`.
    pub fn move_level_point(
        &mut self,
        clip: u32,
        from: u64,
        tick: u64,
        db: f32,
        effects: &mut Vec<Effect>,
    ) {
        let Some(gain) = ClipGain::from_db(f64::from(db)) else {
            return;
        };
        let Some(index) = (self.vocal_clip(clip)).and_then(|(_, c)| point_at(&c, from)) else {
            return;
        };
        if self.busy() {
            return;
        }
        if let Ok(e) = move_level_point(self.doc(), ClipId(clip), index, tick, gain) {
            self.apply(e, effects);
        }
    }

    /// `AudioCommand::DeleteLevelPoint`.
    pub fn delete_level_point(&mut self, clip: u32, tick: u64, effects: &mut Vec<Effect>) {
        let Some(index) = (self.vocal_clip(clip)).and_then(|(_, c)| point_at(&c, tick)) else {
            return;
        };
        if self.busy() {
            return;
        }
        if let Ok(e) = delete_level_point(self.doc(), ClipId(clip), index) {
            self.apply(e, effects);
        }
    }

    /// `AudioCommand::ClearLevel`.
    pub fn clear_level(&mut self, clip: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = clear_level(self.doc(), ClipId(clip)) {
            self.apply(e, effects);
        }
    }

    /// The line 「大きさをそろえる」 made, into the clip `asked` (as it was when its words were
    /// measured): only while the song still has it so. Returns whether the step was made.
    pub(crate) fn put_even_level(
        &mut self,
        asked: &Clip,
        points: Vec<LevelPoint>,
        effects: &mut Vec<Effect>,
    ) -> bool {
        if self.busy() || !self.still(asked) {
            return false;
        }
        match even_level(self.doc(), asked.id, (asked.start, asked.end), points) {
            Ok(e) => {
                self.apply(e, effects);
                true
            }
            Err(_) => false,
        }
    }

    /// The same into the volume lane of `track`: `changes` in ticks of the song and dB, over
    /// `range`. Returns whether the step was made.
    pub(crate) fn put_even_volume(
        &mut self,
        asked: &Clip,
        track: TrackId,
        range: TickRange,
        changes: &[(u64, f64)],
        effects: &mut Vec<Effect>,
    ) -> bool {
        if self.busy() || !self.still(asked) {
            return false;
        }
        match meloet_model::automation::even_volume(self.doc(), track, range, changes) {
            Ok(e) => {
                self.apply(e, effects);
                true
            }
            Err(_) => false,
        }
    }

    /// The takes of `clip` that sound, and where: each with the ticks from the clip's start
    /// it sounds over, and what its words are to be found in. `None` when a file is not
    /// there (missing or still being read).
    pub(crate) fn level_asks(&self, clip: &Clip) -> Option<Vec<LevelTake>> {
        let length = clip.end - clip.start;
        let pieces: Vec<(usize, u64, u64)> = match clip.comp.is_empty() {
            true => vec![(clip.active, 0, length)],
            false => (clip.comp.iter().enumerate())
                .map(|(i, p)| {
                    let to = clip.comp.get(i + 1).map_or(length, |n| n.from);
                    (p.take, p.from, to)
                })
                .collect(),
        };
        let mut out = Vec::with_capacity(pieces.len());
        for (index, from, to) in pieces {
            let take = &clip.takes.vocal().get(index)?.take;
            if self.audio_state(&take.source) != AudioClipState::Ready {
                return None;
            }
            let source_rate = take.source.sample_rate;
            out.push(LevelTake {
                index,
                from,
                to,
                ask: LevelFileAsk {
                    key: LevelKey {
                        uid: take.source.uid,
                        first_frame: take.first_frame,
                        frames: take.frames,
                    },
                    source_rate,
                    sample_rate: self.audio_rate().unwrap_or(source_rate),
                },
            });
        }
        Some(out)
    }

    /// The words of `takes` of `clip` (their file's words in `found`), in ticks from the
    /// clip's start, in order: each where the take sounds it in the clip, and only inside
    /// the part of the clip the take sounds in.
    pub(crate) fn clip_words(
        &self,
        clip: &Clip,
        takes: &[LevelTake],
        found: impl Fn(&LevelKey) -> Option<Arc<[Word]>>,
    ) -> Option<Vec<ClipWord>> {
        let map = self.map();
        let follow = clip.takes.shape()?.follow;
        let mut out: Vec<ClipWord> = Vec::new();
        for t in takes {
            let shown = clip.takes.vocal().get(t.index)?;
            let take = &shown.take;
            let clock = FileClock::new(
                clip.zero(shown),
                take.first_frame as f64,
                f64::from(take.source.sample_rate),
                take.sync.as_ref().filter(|_| follow),
            );
            let warp = WarpMap::new(&take.warp, 1.0);
            let tick =
                |frame: u64| clock.tick_at(&map, warp.at_of(frame as f64)) - clip.start as f64;
            let (from, to) = (t.from as f64, t.to as f64);
            for w in found(&t.ask.key)?.iter() {
                let (a, b) = (tick(w.from), tick(w.to));
                let middle = (a + b) / 2.0;
                if !(from..to).contains(&middle) {
                    continue;
                }
                out.push(ClipWord {
                    from: a.max(from),
                    to: b.min(to),
                    db: f64::from(w.db),
                });
            }
        }
        out.sort_by(|a, b| a.from.total_cmp(&b.from));
        Some(out)
    }

    /// The seconds of the song at `tick`, and the tick at `seconds`.
    pub(crate) fn seconds_at(&self, tick: f64) -> f64 {
        self.map().seconds_at(tick)
    }

    pub(crate) fn tick_at(&self, seconds: f64) -> f64 {
        self.map().tick_at(seconds)
    }

    /// Whether the song has the clip as it is in `asked`: the same edges, takes and comp.
    pub(crate) fn still(&self, asked: &Clip) -> bool {
        self.doc().clip(asked.id).is_some_and(|(_, c)| {
            (c.start, c.end, c.active, &c.comp)
                == (asked.start, asked.end, asked.active, &asked.comp)
                && c.takes.shape().map(|s| s.follow) == asked.takes.shape().map(|s| s.follow)
                && (c.takes.vocal().iter().map(|t| t.take.id)).eq(asked
                    .takes
                    .vocal()
                    .iter()
                    .map(|t| t.take.id))
        })
    }
}

#[cfg(test)]
mod tests;
