//! 「フリーズ」 (round 14 M7, docs/architecture.md 27-11) as the rules see it: when baked
//! sounds are made, and when they stand in by themselves.
//!
//! - A baked sound is made by a job of the export, as 「音のクリップにする」 is
//!   (`state/bounce.rs`), of the track's sound alone ([`sound_doc`]), with the states the
//!   song has for its plugins. First for the frozen tracks that have none that is fresh;
//!   then, while the song stands still, for the tracks with plugins that were not touched
//!   for [`IDLE_US`]. Anything else a person asks of the second engine comes first: the job
//!   is let go of.
//! - While the song moves and the sound breaks up ([`OVERLOAD_XRUNS`] xruns within
//!   [`OVERLOAD_WINDOW_US`]), the tracks with a fresh baked sound stand in, until they are
//!   touched. That is listening only: the song does not change, and the status line says it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use meloet_model::freeze::{bake_span, baked_audio_id, sound_doc};
use meloet_model::{AudioSource, BakeKey, Baked, NewAudio, TickRange, TrackId};
use meloet_protocol::{ExportTail, StandInWhy, StatusMessage};

use super::bounce::Purpose;
use super::{Effect, Model};
use crate::vocalrec;

/// A track with plugins that was not changed for this long is baked while the song stands
/// still.
pub const IDLE_US: u64 = 20_000_000;
/// This many xruns within [`OVERLOAD_WINDOW_US`] while the song moves: the PC cannot keep up.
pub const OVERLOAD_XRUNS: usize = 3;
pub const OVERLOAD_WINDOW_US: u64 = 10_000_000;
/// After the second engine was not free for a baked sound, it is asked again this much
/// later.
const RETRY_US: u64 = 5_000_000;

/// What the name of the file of a baked sound has after the name of its track.
const FILE_SUFFIX: &str = "（フリーズ）";
const FILE_SUFFIX_EN: &str = " (frozen)";

/// What a baked sound is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Baking {
    pub track: TrackId,
    pub key: BakeKey,
    pub span: TickRange,
}

#[derive(Debug, Default)]
pub(super) struct FreezeBaker {
    /// The key each track that could stand in has, and since when.
    seen: HashMap<TrackId, (BakeKey, u64)>,
    /// What did not bake, with the rate it was for: not tried again while the track stays
    /// as it is.
    failed: HashSet<(TrackId, BakeKey, u32)>,
    /// The baked sound last made for each track, with its rate: not made a second time
    /// while the song keeps it, whether it can be used or not.
    made: HashMap<TrackId, (BakeKey, u32)>,
    /// The xruns of the stream as last heard, and when each of the last ones came.
    xruns: u64,
    xrun_times: VecDeque<u64>,
    /// No baked sound is asked for before this.
    not_before_us: u64,
}

impl Model {
    /// Xruns of the open stream since it was opened, as they are heard.
    pub(super) fn freeze_xruns(&mut self, count: u64) {
        let now = self.play.now_us();
        let baker = &mut self.freeze;
        let more = count.saturating_sub(baker.xruns);
        baker.xruns = count;
        if !self.play.is_moving() {
            // Opening a stream, loading a song: not the song being too much for the PC.
            baker.xrun_times.clear();
            return;
        }
        for _ in 0..more.min(OVERLOAD_XRUNS as u64) {
            baker.xrun_times.push_back(now);
        }
        while baker.xrun_times.len() > OVERLOAD_XRUNS {
            baker.xrun_times.pop_front();
        }
        let overloaded = baker.xrun_times.len() == OVERLOAD_XRUNS
            && now.saturating_sub(baker.xrun_times[0]) <= OVERLOAD_WINDOW_US;
        if overloaded {
            baker.xrun_times.clear();
            let fresh = (self.play.stand_in_candidates().into_iter())
                .filter(|(_, _, fresh)| *fresh)
                .map(|(track, ..)| track);
            self.play.stand_in(fresh);
        }
    }

    /// Another stream: its xruns count from 0.
    pub(super) fn freeze_stream_anew(&mut self) {
        self.freeze.xruns = 0;
        self.freeze.xrun_times.clear();
    }

    /// The ❄ of a track.
    pub(super) fn set_frozen(&mut self, track: u32, on: bool, effects: &mut Vec<Effect>) {
        if let Some(notice) = self.play.set_frozen(track, on, effects) {
            self.notice = Some(notice);
        }
    }

    /// After every input, before the engine is told: what was lost, what stands in, and the
    /// next baked sound to make.
    pub(super) fn freeze_follow(&mut self, effects: &mut Vec<Effect>) {
        if let Some(notice) = self.play.take_frozen_notice() {
            self.notice = Some(notice);
        }
        let free = !self.play.busy() && !self.ai_batch_open();
        if free {
            let lost = self.play.take_lost_baked();
            let count = self.play.unfreeze_lost(&lost, effects);
            if count > 0 {
                self.notice = Some(StatusMessage::FrozenLost { count });
            }
        }
        // The baked sounds of tracks that are gone are of no use: undo makes them again.
        let gone = self.play.drop_gone_baked();
        self.drop_baked_files(gone);
        // Touched: the track the keys go to sounds through its plugins.
        if let Some(target) = self.play.song().keys_target() {
            self.play.touched(target);
        }
        self.bake_stale();
        self.bake_next(effects);
    }

    /// After the engine was told: the status line says which baked sounds stand in now.
    pub(super) fn freeze_said(&mut self) {
        let stood = self.play.take_stood_in();
        let Some(&(_, why)) = stood.first() else {
            return;
        };
        let why = match stood.iter().all(|(_, w)| *w == why) {
            true => why,
            false => StandInWhy::Overload,
        };
        self.notice = Some(StatusMessage::StoodIn {
            count: stood.len() as u32,
            why,
        });
    }

    /// The baked sound being made is of a track that is another now, or gone: its job is let
    /// go of.
    fn bake_stale(&mut self) {
        let Some(baking) = self.baking() else {
            return;
        };
        if self.play.bake_key(baking.track) != Some(baking.key) {
            self.drop_bake();
        }
    }

    fn bake_next(&mut self, effects: &mut Vec<Effect>) {
        let now = self.play.now_us();
        let candidates = self.play.stand_in_candidates();
        let baker = &mut self.freeze;
        baker
            .seen
            .retain(|t, _| candidates.iter().any(|c| c.0 == *t));
        for (track, key, _) in &candidates {
            let seen = baker.seen.entry(*track).or_insert((*key, now));
            if seen.0 != *key {
                *seen = (*key, now);
            }
        }
        let busy = self.bouncing()
            || self.export.dialog_open()
            || self.export.running()
            || self.play.busy()
            || now < self.freeze.not_before_us;
        if busy {
            return;
        }
        let rate = self.play.engine_rate();
        let baker = &self.freeze;
        let kept: Vec<TrackId> = (baker.made.iter())
            .filter(|(track, made)| {
                (self.play.baked(**track)).is_some_and(|b| (b.key, b.source.sample_rate) == **made)
            })
            .map(|(track, _)| *track)
            .collect();
        let untried = |track: TrackId, key: BakeKey| {
            let made = kept.contains(&track) && baker.made.get(&track) == Some(&(key, rate));
            !made && !baker.failed.contains(&(track, key, rate))
        };
        let frozen = (self.play.frozen_unbaked().into_iter()).find(|c| untried(c.0, c.1));
        let idle = || {
            let seen = &self.freeze.seen;
            (candidates.iter())
                .filter(|(track, key, fresh)| !fresh && untried(*track, *key))
                .find(|(track, ..)| {
                    (seen.get(track))
                        .is_some_and(|(_, since)| now.saturating_sub(*since) >= IDLE_US)
                })
                .map(|(track, key, _)| (*track, *key))
        };
        let next = frozen.or_else(|| (!self.play.is_moving()).then(idle).flatten());
        let Some((track, key)) = next else {
            return;
        };
        let doc = &self.play.song().doc;
        let (Some(span), true) = (bake_span(doc, track), self.play.plugins_render(track)) else {
            return;
        };
        let alone = sound_doc(doc, track);
        let name = doc.track(track).map_or("", |t| t.name.as_str());
        let suffix = self.play.names().pick(FILE_SUFFIX, FILE_SUFFIX_EN);
        let wanted = vocalrec::file_name(&format!("{name}{suffix}"), doc.next_id);
        let purpose = Purpose::Bake(Baking { track, key, span });
        self.start_render(purpose, alone, ExportTail::UntilSilent, wanted, effects);
    }

    /// The baked sound of a job is in the work place: the song keeps it for its track, when
    /// the track is still what it was made of. `false`: the file is not used.
    pub(super) fn bake_in(&mut self, baking: Baking, audio: NewAudio) -> Option<String> {
        if self.play.bake_key(baking.track) != Some(baking.key) {
            return Some(audio.file);
        }
        let made = (baking.key, audio.sample_rate);
        self.freeze.made.insert(baking.track, made);
        let baked = Baked {
            track: baking.track,
            key: baking.key,
            source: Arc::new(AudioSource {
                id: baked_audio_id(baking.track),
                uid: audio.uid,
                file: audio.file,
                frames: audio.frames,
                sample_rate: audio.sample_rate,
                channels: audio.channels,
                bits: audio.bits,
                sha256: None,
            }),
            start: baking.span.start(),
            insured: false,
        };
        self.play.put_baked(baked)
    }

    /// The job of a baked sound failed.
    pub(super) fn bake_failed(&mut self, baking: Baking) {
        let rate = self.play.engine_rate();
        self.freeze.failed.insert((baking.track, baking.key, rate));
        let frozen = self.play.song().doc.is_frozen(baking.track);
        if let (true, Some(track)) = (frozen, self.play.track_named(baking.track)) {
            self.notice = Some(StatusMessage::FreezeFailed { track });
        }
    }

    /// The second engine was not free for a baked sound: later.
    pub(super) fn bake_later(&mut self) {
        self.freeze.not_before_us = self.play.now_us() + RETRY_US;
    }

    /// Another song: what was seen of the one before is forgotten.
    pub(super) fn freeze_song_anew(&mut self) {
        let baker = &mut self.freeze;
        baker.seen.clear();
        baker.failed.clear();
        baker.made.clear();
        baker.xrun_times.clear();
    }

    /// `FreezeView::percent` of the frozen track whose baked sound is being made.
    pub(super) fn with_baking(
        &self,
        mut song: meloet_protocol::SongView,
    ) -> meloet_protocol::SongView {
        if let Some((baking, percent)) = self.baking_percent()
            && self.play.song().doc.is_frozen(baking.track)
            && let Some(track) = song.tracks.iter_mut().find(|t| t.id == baking.track.0)
            && let Some(view) = track.freeze.as_mut()
        {
            view.percent = Some(percent.min(99));
        }
        song
    }
}

#[cfg(test)]
mod tests;
