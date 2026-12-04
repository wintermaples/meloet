//! Several keys tracks record at once, each the keyboard it takes.
//!
//! The keys target sounds and records as before, with all of its rules (the notes shown
//! while recording, 「重ねる」 pass by pass, the arpeggio). The other keys tracks with a ●
//! ([`meloet_model::Song::keys_armed`]) sound what their keyboard plays as it is played, and
//! each has a [`Recorder`] of its own; the engine says with every key which of them it
//! sounded on (`RecordReport::Event::routes`). Their takes go into the song with the rest of
//! the recording, as one step.

use meloet_engine::MAX_ALSO_KEYS;
use meloet_model::edit::{self, Edit, EditError, RecordingAdded};
use meloet_model::record::{HeldControls, RecEvent, Recorded, Recorder};
use meloet_model::{ClipId, Doc, KeysArmError, TickRange, TrackId};
use meloet_protocol::{KeysInView, KeysRecordingView, StatusMessage};

use super::{Play, Rec};
use crate::feed::EngineOp;
use crate::state::Effect;

/// A keys track other than the keys target that a recording goes to.
pub(super) struct AlsoKeys {
    /// Its place in `EngineOp::KeyRoutes::also`: an event sounded on it when bit `slot + 1`
    /// of its routes is set.
    slot: usize,
    pub(super) track: TrackId,
    pub(super) seat: usize,
    /// The clip its takes will join, and the number the next take gets.
    clip: Option<ClipId>,
    pub(super) take: u32,
    /// Made when the engine says the recording started.
    recorder: Option<Recorder>,
}

/// Puts what a keys track recorded into `base`: with 「重ねる」 each pass on top of the one
/// before (`replay`: with 「弾き直し」, whether the track plays a kit), with 「パンチ」 in
/// place of what the range held, else as new takes.
pub(super) fn add_keys(
    base: &Doc,
    track: TrackId,
    recorded: Recorded,
    overdub: bool,
    replay: Option<bool>,
    punch: bool,
) -> Result<(Edit, RecordingAdded), EditError> {
    if overdub {
        super::replay::layer_takes(base, track, recorded.takes, replay)
    } else if punch {
        edit::add_punch_recording(base, track, recorded.takes, recorded.active)
    } else {
        edit::add_recording(base, track, recorded.takes, recorded.active)
    }
}

impl Rec {
    /// The engine says the recording started at `from`.
    pub(super) fn also_started(&mut self, from: u64, held: &[HeldControls; MAX_ALSO_KEYS]) {
        for a in &mut self.also {
            a.recorder = Some(Recorder::new(from, self.loop_range, held[a.slot]));
        }
    }

    /// A key of the recording that sounded on the tracks of `routes`.
    pub(super) fn also_event(&mut self, event: RecEvent, routes: u16) {
        for a in &mut self.also {
            if routes & (meloet_engine::ROUTE_TARGET << (a.slot + 1)) != 0
                && let Some(recorder) = &mut a.recorder
            {
                recorder.push(event);
            }
        }
    }

    /// The keyboards are gone: the keys held are let go at `tick`.
    pub(super) fn also_let_go(&mut self, tick: i64, lap: u32) {
        for recorder in self.also.iter_mut().filter_map(|a| a.recorder.as_mut()) {
            recorder.let_go(tick, lap);
        }
    }

    /// The recording stopped at `tick` in pass `lap`: what each of the other keys tracks
    /// holds, on top of `edit` (or of `doc`), one after the other. Returns the clip of the
    /// first that has notes. A frozen track's notes are left out: `left_out` gets the first
    /// such track.
    pub(super) fn also_finish(
        &mut self,
        doc: &Doc,
        (tick, lap): (i64, u32),
        kits: &[TrackId],
        edit: &mut Option<Edit>,
        left_out: &mut Option<TrackId>,
    ) -> Option<ClipId> {
        let window = self.window();
        let mut first = None;
        for a in std::mem::take(&mut self.also) {
            let recorded = a.recorder.and_then(|r| r.finish(tick, lap));
            let recorded = match self.punch {
                Some(_) => (window.zip(recorded)).and_then(|(w, r)| r.punched(w, self.punch_catch)),
                None => recorded,
            };
            let Some(recorded) = recorded else {
                continue;
            };
            if doc.is_frozen(a.track) {
                left_out.get_or_insert(a.track);
                continue;
            }
            let base = edit.as_ref().map_or(doc, |e| &e.doc);
            let punch = self.punch.is_some();
            let replay = self.also_replay.then(|| kits.contains(&a.track));
            let added = add_keys(base, a.track, recorded, self.also_overdub, replay, punch);
            if let Ok((e, added)) = added {
                first.get_or_insert(added.clip);
                *edit = Some(e);
            }
        }
        first
    }
}

impl Play {
    /// The keys tracks beside the keys target that take keyboards, each with its seat, in
    /// the order of `EngineOp::KeyRoutes::also`.
    fn also_keys(&self) -> Vec<(TrackId, usize)> {
        (self.song.keys_armed().also.into_iter())
            .filter_map(|t| Some((t, self.seats.of(t)?)))
            .take(MAX_ALSO_KEYS)
            .collect()
    }

    fn key_routes(&self) -> EngineOp {
        let from = |t: TrackId| self.song.keys_from(t).map(str::to_owned);
        EngineOp::KeyRoutes {
            // What the shelf tries out is played by every keyboard.
            target_from: (self.song.keys_target())
                .filter(|_| !self.auditioning())
                .and_then(from),
            also: (self.also_keys().into_iter())
                .map(|(track, seat)| (seat, from(track)))
                .collect(),
        }
    }

    /// Tells the engine when the keyboards sound on other tracks now.
    pub(super) fn sync_key_routes(&mut self, effects: &mut Vec<Effect>) {
        let routes = self.key_routes();
        if routes != self.key_routes_sent {
            self.key_routes_sent = routes.clone();
            effects.push(Effect::Engine(routes));
        }
    }

    /// The ● of a keys track, set by hand; a frozen track takes none. Returns the notice to
    /// show.
    pub fn toggle_keys_arm(&mut self, track: u32) -> Option<StatusMessage> {
        if self.busy() || self.doc().is_frozen(TrackId(track)) {
            return None;
        }
        let toggled = self.song.toggle_keys_arm(TrackId(track));
        // The first ● set by hand keeps one for the keys target, which may be frozen.
        self.drop_gone_keys();
        match toggled {
            Err(KeysArmError::TooMany) => Some(StatusMessage::TooManyArmedKeys {
                max: meloet_protocol::MAX_ARMED_KEYS,
            }),
            Ok(_) | Err(KeysArmError::NotKeys) => None,
        }
    }

    /// The keyboard a keys track takes. No step; the song counts as changed, so it is
    /// saved and kept in the recovery file.
    pub fn set_keys_from(&mut self, track: u32, keyboard: Option<String>) {
        if self.busy() {
            return;
        }
        if self.song.set_keys_from(TrackId(track), keyboard) {
            self.unsaved_anyway = true;
            self.changes += 1;
        }
    }

    /// The ● set by hand stay only on keys tracks that are in the song and not frozen.
    pub(super) fn drop_gone_keys(&mut self) {
        let doc = self.song.doc.clone();
        let keys =
            |t: &TrackId| !doc.is_frozen(*t) && doc.track(*t).is_some_and(|t| !t.kind.is_vocal());
        self.song.session.keys_in.armed.retain(keys);
    }

    /// `None` for a vocal track. The keyboard's name and whether it is plugged in are the
    /// model's to fill in.
    pub fn keys_in_view(&self, track: TrackId) -> Option<KeysInView> {
        let t = self.doc().track(track)?;
        if t.kind.is_vocal() {
            return None;
        }
        let from = self.song.keys_from(track).map(str::to_owned);
        Some(KeysInView {
            // The keys target has the ● with none set by hand, but not while it is frozen.
            armed: self.song.keys_armed_on(track) && !self.doc().is_frozen(track),
            by_hand: self.song.session.keys_in.armed.contains(&track),
            from_name: from.clone(),
            from_ready: from.is_none(),
            from,
        })
    }

    /// The other keys tracks a recording from `from` goes to.
    pub(super) fn also_to_record(
        &self,
        from: u64,
        joined: Option<TickRange>,
        overdub: bool,
    ) -> Vec<AlsoKeys> {
        let doc = self.doc();
        // The slots are the engine's, counted with the frozen tracks that are left out.
        (self.also_keys().into_iter().enumerate())
            .filter(|(_, (track, _))| !doc.is_frozen(*track))
            .map(|(slot, (track, seat))| {
                let span = joined.or_else(|| TickRange::new(from, from + 1));
                let clip = (doc.track(track).zip(span))
                    .and_then(|(t, span)| t.clips.iter().find(|c| c.range().overlaps(span)));
                AlsoKeys {
                    slot,
                    track,
                    seat,
                    clip: clip.map(|c| c.id),
                    take: clip.map_or(1, |c| {
                        let n = if overdub { c.active } else { c.takes.len() };
                        n as u32 + 1
                    }),
                    recorder: None,
                }
            })
            .collect()
    }

    pub(super) fn recording_keys_view(&self) -> Vec<KeysRecordingView> {
        let Some(rec) = &self.rec else {
            return Vec::new();
        };
        (rec.also.iter())
            .map(|a| KeysRecordingView {
                track: a.track.0,
                from: rec.from,
                take: a.take,
                clip: a.clip.map(|c| c.0),
            })
            .collect()
    }
}
