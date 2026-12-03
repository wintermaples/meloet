//! Timing of a sung line: the intents that move the blobs of the shown
//! vocal clip's voice left and right, put their heads on the beat, and align them to the
//! voice of another track. What a move is: `meloet_model::audio::timing` (warp markers at
//! the edges of blobs); the blobs: `crate::voice`; how it sounds: `made::plan_take`.

use std::sync::Arc;

use meloet_model::song::Clip;
use meloet_model::{
    AudioTake, BlobSpan, ClipId, FileClock, HeadsTo, Meter, TakeId, TempoMap, TrackId, TrackKind,
    WarpMap, match_heads, move_blobs, place_heads,
};
use meloet_protocol::{ALIGN_REACH_MS, AudioClipState, BlobPart, VoiceLeadView, VoiceState};

use super::Play;
use super::voice::key_of;
use crate::state::Effect;
use crate::voice::Voice;

/// The widest grid of 「頭を拍に寄せる」, in ticks: four whole notes.
const GRID_MOST: u64 = 16 * meloet_model::TICKS_PER_QUARTER;
/// How many clips of the lead under the shown clip are listened to and matched: the
/// earliest ones. With the shown clip's own voice they all stay kept.
pub(super) const LEAD_CLIPS_MOST: usize = 4;

/// The line nearest to `tick` among lines `width` of the meter apart, the later one from the
/// middle between two. The lines are counted as the screen draws them and quantize counts
/// them: from the head of each meter change, and every change starts on one.
pub(super) fn nearest_line(width: impl Fn(Meter) -> u64, map: &TempoMap, tick: f64) -> f64 {
    let tick = tick.max(0.0);
    let whole = tick.floor() as u64;
    let (head, meter, next) = map.meter_stretch(whole);
    let width = width(meter).max(1);
    let before = head + (whole - head) / width * width;
    let after = before.saturating_add(width);
    let (before, after) = (before as f64, next.map_or(after, |n| after.min(n)) as f64);
    if after - tick <= tick - before {
        after
    } else {
        before
    }
}

/// The spans of the blobs as the piano roll shows them, and the indexes of those named in
/// `blobs` (`VoiceBlob::from`), in order. `None` when a name is no blob.
fn chosen_of(
    voice: &Voice,
    take: &AudioTake,
    blobs: &[u64],
) -> Option<(Vec<BlobSpan>, Vec<usize>)> {
    let spans: Vec<BlobSpan> = (voice.shown(&take.fixes).iter())
        .map(|b| (b.from, b.to))
        .collect();
    let chosen: Vec<usize> = (0..spans.len())
        .filter(|&i| blobs.contains(&spans[i].0))
        .collect();
    let all_named = blobs.iter().all(|f| spans.iter().any(|s| s.0 == *f));
    (all_named && !chosen.is_empty()).then_some((spans, chosen))
}

impl Play {
    /// `AudioCommand::SetVoiceLead`.
    pub fn set_voice_lead(&mut self, track: Option<u32>) {
        let vocal = |id: u32| {
            (self.doc().track(TrackId(id)))
                .is_some_and(|t| matches!(t.kind, TrackKind::Vocal { .. }))
        };
        match track {
            Some(id) if !vocal(id) => {}
            _ => self.voice.lead = track.map(TrackId),
        }
    }

    /// The clips of the lead that sound under `clip`, the earliest first: none when no lead
    /// is chosen, when it is gone, and when it is the clip's own track.
    pub(super) fn lead_clips(&self, clip: &Clip) -> Vec<&Arc<Clip>> {
        let Some(track) = self.voice.lead.and_then(|id| self.doc().track(id)) else {
            return Vec::new();
        };
        if track.clips.iter().any(|c| c.id == clip.id) {
            return Vec::new();
        }
        (track.clips.iter())
            .filter(|c| c.active_audio().is_some() && c.start < clip.end && clip.start < c.end)
            .take(LEAD_CLIPS_MOST)
            .collect()
    }

    /// `VoiceView::lead` for the shown clip `clip`.
    pub(super) fn lead_view(&self, clip: &Clip) -> Option<VoiceLeadView> {
        let track = self.voice.lead.filter(|&id| {
            (self.doc().track(id)).is_some_and(|t| {
                matches!(t.kind, TrackKind::Vocal { .. })
                    && !t.clips.iter().any(|c| c.id == clip.id)
            })
        })?;
        let clips = self.lead_clips(clip);
        let state_of = |c: &&Arc<Clip>| {
            let take = &c.active_audio()?.take;
            let key = key_of(take);
            Some(if self.voice.get(&key).is_some() {
                VoiceState::Ready
            } else if self.voice.failed(&key)
                || self.audio_state(&take.source) != AudioClipState::Ready
            {
                VoiceState::Unreadable
            } else {
                VoiceState::Listening
            })
        };
        let states: Vec<VoiceState> = clips.iter().filter_map(state_of).collect();
        let state = if states.is_empty() || states.contains(&VoiceState::Unreadable) {
            VoiceState::Unreadable
        } else if states.contains(&VoiceState::Listening) {
            VoiceState::Listening
        } else {
            VoiceState::Ready
        };
        Some(VoiceLeadView {
            track: track.0,
            state,
        })
    }

    /// The clip `clip` when it shows the take `take` and the voice of that take is here.
    fn timed(&self, clip: u32, take: u32) -> Option<(&Arc<Clip>, &Arc<AudioTake>, &Arc<Voice>)> {
        if self.busy() {
            return None;
        }
        let (_, c) = self.doc().clip(ClipId(clip))?;
        let shown = &c.active_audio()?.take;
        if shown.id != TakeId(take) {
            return None;
        }
        Some((c, shown, self.voice.get(&key_of(shown))?))
    }

    /// `AudioCommand::MoveVoiceBlobs`.
    #[allow(clippy::too_many_arguments)]
    pub fn move_voice_blobs(
        &mut self,
        clip: u32,
        take: u32,
        blobs: &[u64],
        part: BlobPart,
        anchor: u64,
        tick: f64,
        effects: &mut Vec<Effect>,
    ) {
        if !tick.is_finite() || !blobs.contains(&anchor) {
            return;
        }
        let Some((c, shown, voice)) = self.timed(clip, take) else {
            return;
        };
        let (Some((spans, chosen)), Some(clock)) =
            (chosen_of(voice, shown, blobs), FileClock::of_clip(c))
        else {
            return;
        };
        let Some(held) = spans.iter().find(|s| s.0 == anchor) else {
            return;
        };
        let (part, src) = match part {
            BlobPart::Whole => (meloet_model::BlobPart::Whole, held.0),
            BlobPart::Head => (meloet_model::BlobPart::Head, held.0),
            BlobPart::End => (meloet_model::BlobPart::End, held.1),
        };
        // Where the held frame sounds now, as the marker it gets says it.
        let now = WarpMap::new(&shown.warp, 1.0)
            .at_of(src as f64)
            .round()
            .max(0.0);
        let to = clock.frame_at(&self.map(), tick).round();
        let d = (to - now) as i64;
        let moved = move_blobs(
            self.doc(),
            ClipId(clip),
            TakeId(take),
            &spans,
            &chosen,
            part,
            d,
        );
        if let Ok((e, _)) = moved {
            let _made = self.apply(e, effects);
        }
    }

    /// `AudioCommand::SnapVoiceBlobs`: each head goes to the nearest line of the grid the
    /// piano roll draws, which counts its steps from the head of each meter change. `grid`,
    /// the screen's width of a step, only says whether there is a grid to go to.
    pub fn snap_voice_blobs(
        &mut self,
        clip: u32,
        take: u32,
        blobs: &[u64],
        grid: u64,
        effects: &mut Vec<Effect>,
    ) {
        if grid == 0 || grid > GRID_MOST {
            return;
        }
        let Some((c, shown, voice)) = self.timed(clip, take) else {
            return;
        };
        let (Some((spans, chosen)), Some(clock)) =
            (chosen_of(voice, shown, blobs), FileClock::of_clip(c))
        else {
            return;
        };
        let map = self.map();
        let grid = self.song.session.roll.grid;
        let warp = WarpMap::new(&shown.warp, 1.0);
        let targets: Vec<(usize, u64)> = (chosen.iter())
            .filter_map(|&i| {
                let tick = clock.tick_at(&map, warp.at_of(spans[i].0 as f64));
                let at = clock
                    .frame_at(&map, nearest_line(|m| grid.ticks(m), &map, tick))
                    .round();
                (at >= 0.0).then_some((i, at as u64))
            })
            .collect();
        let (clip, take) = (ClipId(clip), TakeId(take));
        if let Ok((e, _)) = place_heads(self.doc(), clip, take, &spans, &targets, HeadsTo::Beat) {
            let _made = self.apply(e, effects);
        }
    }

    /// The ticks of the song at which the heads of the lead's blobs under `clip` sound, in
    /// order. `None` while the voice of one of its clips is not here, and when it has no
    /// clip there.
    fn lead_heads(&self, clip: &Clip) -> Option<Vec<f64>> {
        let clips = self.lead_clips(clip);
        if clips.is_empty() {
            return None;
        }
        let map = self.map();
        let mut heads: Vec<f64> = Vec::new();
        for c in clips {
            let take = &c.active_audio()?.take;
            let voice = self.voice.get(&key_of(take))?;
            let clock = FileClock::of_clip(c)?;
            let warp = WarpMap::new(&take.warp, 1.0);
            heads.extend(
                (voice.shown(&take.fixes).iter())
                    .filter(|b| !b.note.is_nan())
                    .map(|b| clock.tick_at(&map, warp.at_of(b.from as f64)))
                    .filter(|&tick| c.start as f64 <= tick && tick < c.end as f64),
            );
        }
        heads.sort_by(f64::total_cmp);
        Some(heads)
    }

    /// `AudioCommand::AlignVoiceBlobs`.
    pub fn align_voice_blobs(
        &mut self,
        clip: u32,
        take: u32,
        blobs: &[u64],
        effects: &mut Vec<Effect>,
    ) {
        let Some((c, shown, voice)) = self.timed(clip, take) else {
            return;
        };
        let (Some((spans, chosen)), Some(clock), Some(lead)) = (
            chosen_of(voice, shown, blobs),
            FileClock::of_clip(c),
            self.lead_heads(c),
        ) else {
            return;
        };
        let map = self.map();
        let warp = WarpMap::new(&shown.warp, 1.0);
        let seconds = |tick: f64| map.seconds_at(tick);
        let double: Vec<f64> = (chosen.iter())
            .map(|&i| seconds(clock.tick_at(&map, warp.at_of(spans[i].0 as f64))))
            .collect();
        let lead_at: Vec<f64> = lead.iter().map(|&t| seconds(t)).collect();
        let reach = f64::from(ALIGN_REACH_MS) / 1000.0;
        let targets: Vec<(usize, u64)> = (match_heads(&double, &lead_at, reach).into_iter())
            .zip(&chosen)
            .filter_map(|(partner, &i)| {
                let at = clock.frame_at(&map, lead[partner?]).round();
                (at >= 0.0).then_some((i, at as u64))
            })
            .collect();
        let (clip, take) = (ClipId(clip), TakeId(take));
        if let Ok((e, _)) = place_heads(self.doc(), clip, take, &spans, &targets, HeadsTo::Lead) {
            let _made = self.apply(e, effects);
        }
    }
}

#[cfg(test)]
mod tests;
