//! Warp: the onsets of the vocal clip of the panel 「選んだクリップ」 while
//! 「ワープ」 is on, and the intents that move its markers. What a marker is:
//! `meloet_model::audio::warp`; what is found in the audio: `crate::onsets`; how it sounds:
//! `made::plan_take`.

use std::sync::Arc;

use meloet_model::song::Clip;
use meloet_model::{
    AudioTake, ClipId, FileClock, TakeId, TempoMap, WarpMap, WarpMove, WarpTarget, clear_warp,
    guess_source_tempo_with, move_warp_marker, snap_warp,
};
use meloet_protocol::{AudioClipState, OnsetsState, WarpMarkerView, WarpView};

use super::Play;
use super::voice_time::nearest_line;
use crate::onsets::{OnsetAsk, OnsetKey, Onsets, OnsetsDone};
use crate::state::Effect;

/// How many takes' onsets are kept: going back and forth between a few clips asks for
/// nothing.
const KEPT: usize = 4;
/// The widest grid of 「頭を拍に寄せる」, in ticks: four whole notes.
const GRID_MOST: u64 = 16 * meloet_model::TICKS_PER_QUARTER;

/// 「ワープ」, the onsets found so far and the ones being looked for.
#[derive(Debug, Default)]
pub(super) struct WarpBook {
    /// 「ワープ」 is on. Not part of the song.
    shown: bool,
    /// The newest last.
    ready: Vec<(OnsetKey, Arc<Onsets>)>,
    asked: Option<OnsetKey>,
    /// The audio of this one could not be read; not asked again until the files change.
    failed: Option<OnsetKey>,
}

impl WarpBook {
    fn get(&self, key: &OnsetKey) -> Option<&Arc<Onsets>> {
        (self.ready.iter()).find(|(k, _)| k == key).map(|(_, o)| o)
    }

    /// The files of the song are found, read or lost: what could not be read may be now.
    pub(super) fn files_changed(&mut self) {
        self.failed = None;
    }
}

fn key_of(take: &AudioTake) -> OnsetKey {
    OnsetKey {
        uid: take.source.uid,
        first_frame: take.first_frame,
        frames: take.frames,
    }
}

/// What is known of the onsets of a take ([`Play::onsets_for`]).
#[derive(Debug, Clone)]
pub(super) enum OnsetsOf {
    Here(Arc<Onsets>),
    /// Its audio is not there or does not read.
    Unreadable,
    /// Being read or listened to, or waiting for its turn.
    Waiting,
}

/// What `c` sounds of its shown take now: the clock and the warp that say where a frame of
/// the file sounds, and the range of frames between the clip's ends.
fn sounding(map: &TempoMap, c: &Clip, shown: &AudioTake) -> Option<(FileClock, WarpMap, u64, u64)> {
    let clock = FileClock::of_clip(c)?;
    let warp = WarpMap::new(&shown.warp, 1.0);
    let (first, last) = (shown.first_frame, shown.first_frame + shown.frames);
    let sounds = |tick: u64| {
        let frame = warp.src_at(clock.frame_at(map, tick as f64)).round();
        (frame.max(0.0) as u64).clamp(first, last)
    };
    let (from, to) = (sounds(c.start), sounds(c.end));
    Some((clock, warp, from, to))
}

/// The ticks of the song at which the vocal clip `c` sounds the `onsets` of its shown take
/// now, inside the clip, in order.
pub(super) fn onset_ticks(map: &TempoMap, c: &Clip, onsets: &Onsets) -> Vec<u64> {
    let Some(shown) = c.active_audio().map(|a| &a.take) else {
        return Vec::new();
    };
    let Some((clock, warp, from, to)) = sounding(map, c, shown) else {
        return Vec::new();
    };
    (onsets.frames.iter())
        .filter(|&&src| from <= src && src < to)
        .map(|&src| clock.tick_at(map, warp.at_of(src as f64)).round().max(0.0) as u64)
        .filter(|t| (c.start..c.end).contains(t))
        .collect()
}

/// `AudioClipView::warp`.
pub(super) fn markers_view(take: &AudioTake) -> Vec<WarpMarkerView> {
    (take.warp.iter())
        .map(|m| WarpMarkerView {
            src: m.src,
            at: m.at,
        })
        .collect()
}

impl Play {
    /// `AudioCommand::ShowWarp`.
    pub fn show_warp(&mut self, on: bool) {
        self.warp.shown = on;
    }

    /// The clip of the panel 「選んだクリップ」 while 「ワープ」 is on.
    fn warp_clip(&self) -> Option<&Arc<Clip>> {
        if !self.warp.shown {
            return None;
        }
        let (_, id, _) = self.selected_vocal_clip()?;
        self.doc().clip(id).map(|(_, c)| c)
    }

    /// `SelectedClip::warp` of `clip`, the clip of the panel.
    pub fn warp_view(&self, clip: ClipId) -> Option<WarpView> {
        let c = self.warp_clip().filter(|c| c.id == clip)?;
        let take = &c.active_audio()?.take;
        let key = key_of(take);
        let found = self.warp.get(&key);
        let state = if found.is_some() {
            OnsetsState::Ready
        } else if self.warp.failed == Some(key)
            || self.audio_state(&take.source) != AudioClipState::Ready
        {
            OnsetsState::Unreadable
        } else {
            OnsetsState::Listening
        };
        let guess = found
            .and_then(|o| o.tempo)
            .and_then(|bpm| guess_source_tempo_with(self.doc(), clip, Some(bpm)).ok()?)
            .map(|g| g.tempo.centi());
        Some(WarpView {
            take: take.id.0,
            state,
            onsets: found.map(|o| o.frames.clone()).unwrap_or_default(),
            tempo_guess_centi: guess,
        })
    }

    /// The tempo the onsets of the shown take of `clip` suggest, when they were looked for
    /// (`AudioCommand::FindSourceTempo`).
    pub(super) fn onsets_tempo(&self, clip: ClipId) -> Option<f64> {
        let (_, c) = self.doc().clip(clip)?;
        self.warp.get(&key_of(&c.active_audio()?.take))?.tempo
    }

    /// After every input: asks for the onsets of the panel's clip when 「ワープ」 is on and
    /// they are neither here nor asked for.
    pub fn want_onsets(&mut self, effects: &mut Vec<Effect>) {
        let Some(take) = self.warp_clip().and_then(|c| c.active_audio()) else {
            return;
        };
        let take = &take.take;
        let key = key_of(take);
        let book = &self.warp;
        if book.get(&key).is_some()
            || book.asked == Some(key)
            || book.failed == Some(key)
            || self.audio_state(&take.source) != AudioClipState::Ready
        {
            return;
        }
        let source_rate = take.source.sample_rate;
        let ask = OnsetAsk {
            key,
            source_rate,
            sample_rate: self.audio_rate().unwrap_or(source_rate),
        };
        self.warp.asked = Some(key);
        effects.push(Effect::ListenOnsets(ask));
    }

    /// The onsets of `take` for a use other than 「ワープ」: what was found, or
    /// asked for now when nothing else is being listened to (one thread listens, and a new
    /// ask gives the one before up).
    pub(super) fn onsets_for(&mut self, take: &AudioTake, effects: &mut Vec<Effect>) -> OnsetsOf {
        let key = key_of(take);
        if let Some(found) = self.warp.get(&key) {
            return OnsetsOf::Here(found.clone());
        }
        match self.audio_state(&take.source) {
            _ if self.warp.failed == Some(key) => return OnsetsOf::Unreadable,
            AudioClipState::Missing => return OnsetsOf::Unreadable,
            AudioClipState::Loading => return OnsetsOf::Waiting,
            AudioClipState::Ready => {}
        }
        if self.warp.asked.is_none() {
            let source_rate = take.source.sample_rate;
            let ask = OnsetAsk {
                key,
                source_rate,
                sample_rate: self.audio_rate().unwrap_or(source_rate),
            };
            self.warp.asked = Some(key);
            effects.push(Effect::ListenOnsets(ask));
        }
        OnsetsOf::Waiting
    }

    /// The answer to `Effect::ListenOnsets`.
    pub fn onsets_listened(&mut self, key: OnsetKey, done: OnsetsDone) {
        let book = &mut self.warp;
        if book.asked == Some(key) {
            book.asked = None;
        }
        match done {
            OnsetsDone::Found(onsets) => {
                book.ready.retain(|(k, _)| *k != key);
                book.ready.push((key, Arc::new(onsets)));
                if book.ready.len() > KEPT {
                    book.ready.remove(0);
                }
            }
            OnsetsDone::Unreadable => book.failed = Some(key),
            OnsetsDone::GivenUp => {}
        }
    }

    /// The clip `clip` when it shows the take `take` and the onsets of that take are here.
    fn warped(&self, clip: u32, take: u32) -> Option<(&Arc<Clip>, &Arc<AudioTake>, &Arc<Onsets>)> {
        if self.busy() {
            return None;
        }
        let (_, c) = self.doc().clip(ClipId(clip))?;
        let shown = &c.active_audio()?.take;
        if shown.id != TakeId(take) {
            return None;
        }
        Some((c, shown, self.warp.get(&key_of(shown))?))
    }

    /// `AudioCommand::MoveWarpMarker`.
    pub fn move_warp_marker(
        &mut self,
        clip: u32,
        take: u32,
        onset: u64,
        tick: f64,
        effects: &mut Vec<Effect>,
    ) {
        if !tick.is_finite() {
            return;
        }
        let Some((c, shown, onsets)) = self.warped(clip, take) else {
            return;
        };
        let (Some((before, after)), Some(clock)) = (onsets.beside(onset), FileClock::of_clip(c))
        else {
            return;
        };
        let at = clock.frame_at(&self.map(), tick).round();
        let mv = WarpMove {
            src: onset,
            at: at.max(0.0) as u64,
            // Where there is no onset on a side, the end of the take stays.
            before: before.unwrap_or(shown.first_frame),
            after: after.unwrap_or(shown.first_frame + shown.frames),
        };
        if let Ok((e, _)) = move_warp_marker(self.doc(), ClipId(clip), TakeId(take), mv) {
            let _made = self.apply(e, effects);
        }
    }

    /// `AudioCommand::SnapOnsets`.
    pub fn snap_onsets(&mut self, clip: u32, take: u32, grid: u64, effects: &mut Vec<Effect>) {
        if grid == 0 || grid > GRID_MOST {
            return;
        }
        let Some((c, shown, onsets)) = self.warped(clip, take) else {
            return;
        };
        let map = self.map();
        let Some((clock, warp, from, to)) = sounding(&map, c, shown) else {
            return;
        };
        let targets: Vec<WarpTarget> = (onsets.frames.iter().zip(&onsets.strengths))
            .filter(|&(&src, _)| from < src && src < to)
            .filter_map(|(&src, &strength)| {
                let tick = clock.tick_at(&map, warp.at_of(src as f64));
                let line = nearest_line(|_| grid, &map, tick);
                let at = clock.frame_at(&map, line).round();
                (at >= 0.0).then_some(WarpTarget {
                    src,
                    at: at as u64,
                    strength,
                })
            })
            .collect();
        let snapped = snap_warp(self.doc(), ClipId(clip), TakeId(take), from, to, &targets);
        if let Ok((e, _)) = snapped {
            let _made = self.apply(e, effects);
        }
    }

    /// `AudioCommand::ClearWarp`.
    pub fn clear_warp(&mut self, clip: u32, take: u32, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok((e, _)) = clear_warp(self.doc(), ClipId(clip), TakeId(take)) {
            let _made = self.apply(e, effects);
        }
    }
}

#[cfg(test)]
mod tests;
