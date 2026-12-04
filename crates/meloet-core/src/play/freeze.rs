//! 「フリーズ」 (docs/architecture.md 27-11) as far as it touches the song and
//! what the engine is told.
//!
//! One rule says what a track sounds from: its baked sound is heard only while that sound
//! is **fresh** (made from the track as it is now, at the tempo the song has now, at the rate
//! the engine runs at), and then when the track is frozen, when one of its plugins cannot
//! sound, or when it was asked to stand in. Everything else follows from it: a frozen track
//! whose baked sound is not there yet (or is of another tempo) sounds live until the new one
//! comes; a track that thaws goes on sounding baked until its plugins are loaded. The
//! plugins of a track are let go of only when it is frozen and has sounded baked for
//! [`UNLOAD_AFTER_US`].

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use meloet_model::freeze::{
    FreezeNo, baked_clip, can_bake, can_freeze, freeze_track, same_sound, same_sound_track,
    unfreeze_track,
};
use meloet_model::{
    AudioSource, BakeKey, Baked, Edit, InstrumentRef, PluginChange, PluginPlace, StepKind, StripId,
    Timeline, Track, TrackId,
};
use meloet_protocol::{
    AudioClipState, FreezeBlocked, FreezeState, FreezeView, PluginState, StandInWhy, StatusMessage,
};

use super::Play;
use super::plugs::CopyStates;
use super::seats::AUDITION_SEAT;
use crate::bakekey::bake_key;
use crate::feed::EngineOp;
use crate::state::Effect;

/// How long a frozen track has sounded from its baked sound before its plugins are let go
/// of: the engine goes over to the baked sound within this, once the audio is read.
pub const UNLOAD_AFTER_US: u64 = 1_000_000;

/// What the engine was told of the baked sound of the track on a seat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Told {
    /// The baked sound given as the seat's clips: its key and the uid of its file.
    clip: Option<(BakeKey, [u8; 16])>,
    /// `EngineOp::Frozen` was sent for the seat, with `on` or without.
    known: bool,
    on: bool,
    /// When `on` was sent.
    on_at_us: u64,
    /// The plugins of the track are not loaded.
    unloaded: bool,
}

type AudioTable = Arc<Vec<Arc<AudioSource>>>;

#[derive(Debug)]
pub(super) struct FreezeSide {
    /// The key of each track, with what it was worked out from.
    keys: HashMap<TrackId, (Arc<Track>, Arc<Timeline>, BakeKey)>,
    /// By seat.
    told: Vec<Told>,
    /// Something of `told` or `sources` is not as an engine that was told nothing has it.
    told_any: bool,
    /// The uids of the baked sounds the audio side was told with the song's audio table.
    sources: Vec<[u8; 16]>,
    /// [`Play::all_audio`] as it was last made, with the table and the uids it was made of.
    audio: Option<(AudioTable, Vec<[u8; 16]>, AudioTable)>,
    /// A 「フリーズ」 that waits for the states of the track's plugins.
    asked: Option<TrackId>,
    /// The frozen track an intent would have changed the sound of.
    refused: Option<TrackId>,
    /// The tracks asked to stand in (the PC cannot keep up).
    standing: BTreeSet<TrackId>,
    /// `TracksCommand::EndStandIn`: these do not stand in by themselves.
    kept_live: BTreeSet<TrackId>,
    /// The tracks whose baked sound began to stand in since it was last asked.
    stood: Vec<(TrackId, StandInWhy)>,
}

impl FreezeSide {
    pub fn new() -> FreezeSide {
        FreezeSide {
            keys: HashMap::new(),
            told: vec![Told::default(); AUDITION_SEAT + 1],
            told_any: false,
            sources: Vec::new(),
            audio: None,
            asked: None,
            refused: None,
            standing: BTreeSet::new(),
            kept_live: BTreeSet::new(),
            stood: Vec::new(),
        }
    }
}

/// The places of the plugins of a track.
fn plugin_places(track: &Track) -> Vec<PluginPlace> {
    let instrument = matches!(track.instrument, InstrumentRef::Plugin(_))
        .then_some(PluginPlace::Instrument(track.id));
    let strip = StripId::Track(track.id);
    let inserts = (track.channel.inserts.iter().enumerate())
        .filter(|(_, i)| i.as_ref().is_some_and(|i| i.plugin_ref().is_some()))
        .map(|(slot, _)| PluginPlace::Insert(strip, slot));
    instrument.into_iter().chain(inserts).collect()
}

/// `track` has a plugin, as its instrument or in a slot.
pub fn has_plugin(track: &Track) -> bool {
    !plugin_places(track).is_empty()
}

impl Play {
    /// The key of the baked sound of `track` as the song is now.
    pub fn bake_key(&mut self, track: TrackId) -> Option<BakeKey> {
        let doc = &self.song.doc;
        let t = doc.track(track)?;
        if let Some((of, timeline, key)) = self.freeze.keys.get_mut(&track)
            && same_sound_track(of, t)
            && (Arc::ptr_eq(timeline, &doc.timeline) || *timeline == doc.timeline)
        {
            // The same sound: the next time is told by the pointers alone.
            (*of, *timeline) = (t.clone(), doc.timeline.clone());
            return Some(*key);
        }
        let key = bake_key(doc, track)?;
        let from = (t.clone(), doc.timeline.clone(), key);
        self.freeze.keys.insert(track, from);
        Some(key)
    }

    /// The baked sound the song keeps for `track`, fresh or not.
    pub fn baked(&self, track: TrackId) -> Option<&Baked> {
        self.song.session.baked.iter().find(|b| b.track == track)
    }

    /// The baked sound of `track`, when it is the sound of the track as it is now and can be
    /// played by the engine as it runs now: made at its rate (one that came in a pack, at any
    /// rate), and its file is there.
    pub fn fresh_baked(&mut self, track: TrackId) -> Option<Baked> {
        // No key is worked out for a track that has no baked sound.
        self.baked(track)?;
        let key = self.bake_key(track)?;
        let rate = self.plug_rate();
        let baked = self.baked(track)?;
        let there = self.audio_state(&baked.source) == AudioClipState::Ready;
        let rate_fits = baked.insured || baked.source.sample_rate == rate;
        (baked.key == key && rate_fits && there).then(|| baked.clone())
    }

    /// The baked sound of `track` came in a pack and is the sound of the track as it is now,
    /// and its file is not known to be lost (it may still be read in at the engine's rate):
    /// it is not made again.
    pub fn packed_holds(&mut self, track: TrackId) -> bool {
        if !self.baked(track).is_some_and(|b| b.insured) {
            return false;
        }
        let key = self.bake_key(track);
        (self.baked(track)).is_some_and(|b| {
            Some(b.key) == key && self.audio_state(&b.source) != AudioClipState::Missing
        })
    }

    /// [`Play::packed_holds`] by the key worked out last, for the view.
    fn packed_holds_now(&self, track: &Arc<Track>) -> bool {
        let Some(baked) = self.baked(track.id).filter(|b| b.insured) else {
            return false;
        };
        let doc = &self.song.doc;
        let key = (self.freeze.keys.get(&track.id))
            .filter(|(of, timeline, _)| {
                same_sound_track(of, track)
                    && (Arc::ptr_eq(timeline, &doc.timeline) || **timeline == *doc.timeline)
            })
            .map(|(.., key)| *key);
        key == Some(baked.key) && self.audio_state(&baked.source) != AudioClipState::Missing
    }

    /// The baked sounds whose files are not found go. Returns the frozen tracks among them.
    pub fn take_lost_baked(&mut self) -> Vec<TrackId> {
        let missing = |b: &Baked| self.audio_state(&b.source) == AudioClipState::Missing;
        let (lost, kept): (Vec<Baked>, Vec<Baked>) =
            (self.song.session.baked.iter().cloned()).partition(missing);
        if lost.is_empty() {
            return Vec::new();
        }
        self.song.session.baked = kept;
        let doc = &self.song.doc;
        (lost.iter().map(|b| b.track))
            .filter(|t| doc.is_frozen(*t))
            .collect()
    }

    /// 「フリーズをとく」 of tracks whose baked sound was lost, each a step. Returns how many.
    pub fn unfreeze_lost(&mut self, tracks: &[TrackId], effects: &mut Vec<Effect>) -> u32 {
        let before = self.undo_count();
        for &track in tracks {
            if let Ok(edit) = unfreeze_track(self.doc(), track) {
                let _made = self.apply(edit, effects);
            }
        }
        self.undo_count() - before
    }

    /// A baked sound was made: it is the one the song keeps for its track from now on.
    /// Returns the file of the one it takes the place of, when that is another file.
    pub fn put_baked(&mut self, baked: Baked) -> Option<String> {
        let kept = &mut self.song.session.baked;
        let old = (kept.iter().position(|b| b.track == baked.track)).map(|at| kept.remove(at));
        let file = baked.source.file.clone();
        kept.push(baked);
        self.changes += 1;
        old.map(|b| b.source.file.clone()).filter(|f| *f != file)
    }

    /// The baked sounds of tracks the song does not have any more go. Returns their files.
    pub fn drop_gone_baked(&mut self) -> Vec<String> {
        let doc = &self.song.doc;
        let (kept, gone): (Vec<Baked>, Vec<Baked>) = std::mem::take(&mut self.song.session.baked)
            .into_iter()
            .partition(|b| doc.track(b.track).is_some());
        self.song.session.baked = kept;
        gone.into_iter().map(|b| b.source.file.clone()).collect()
    }

    /// The song's audio table with the baked sounds after it: what the place that opens the
    /// files and the thread that watches them are told. The same table for as long as it
    /// holds the same files.
    pub fn all_audio(&mut self) -> AudioTable {
        let (doc, baked) = (&self.song.doc, &self.song.session.baked);
        if baked.is_empty() {
            return Arc::clone(&doc.audio);
        }
        let uids: Vec<[u8; 16]> = baked.iter().map(|b| b.source.uid).collect();
        if let Some((of, with, all)) = &self.freeze.audio
            && Arc::ptr_eq(of, &doc.audio)
            && *with == uids
        {
            return Arc::clone(all);
        }
        let sources = baked.iter().map(|b| &b.source);
        let all = Arc::new(doc.audio.iter().chain(sources).cloned().collect());
        self.freeze.audio = Some((Arc::clone(&doc.audio), uids, Arc::clone(&all)));
        all
    }

    /// A plugin of `track` is not on this PC.
    fn plugin_missing(&self, track: &Track) -> bool {
        (plugin_places(track).into_iter())
            .any(|place| self.plugin_state(place) == PluginState::Missing)
    }

    /// A plugin of `track` cannot sound now though this PC has it: it is being loaded, or
    /// it stopped.
    fn plugin_down(&self, track: &Track) -> bool {
        plugin_places(track).into_iter().any(|place| {
            matches!(
                self.plugin_state(place),
                PluginState::Loading | PluginState::Stopped
            )
        })
    }

    /// Whether the engine is to sound `track` from its baked sound, why when the track is
    /// not frozen, and whether its plugins are to be let go of.
    fn baked_wanted(&mut self, track: &Arc<Track>) -> (Option<Baked>, Option<StandInWhy>, bool) {
        let id = track.id;
        let Some(fresh) = self.fresh_baked(id) else {
            return (None, None, false);
        };
        if self.song.doc.is_frozen(id) {
            return (Some(fresh), None, true);
        }
        let side = &self.freeze;
        let asked = side.standing.contains(&id)
            && !side.kept_live.contains(&id)
            && self.song.keys_target() != Some(id);
        let why = if self.plugin_missing(track) {
            Some(StandInWhy::PluginMissing)
        } else if self.plugin_down(track) {
            Some(StandInWhy::PluginDown)
        } else if asked {
            Some(StandInWhy::Overload)
        } else {
            None
        };
        (why.is_some().then_some(fresh), why, false)
    }

    /// The plugins of the track on `seat` are not loaded: it is frozen and sounds baked.
    pub(super) fn seat_unloaded(&self, seat: usize) -> bool {
        self.freeze.told.get(seat).is_some_and(|t| t.unloaded)
    }

    /// The engine sounds the track from its baked sound.
    pub(crate) fn sounds_baked(&self, track: TrackId) -> bool {
        (self.seats.of(track))
            .and_then(|seat| self.freeze.told.get(seat))
            .is_some_and(|t| t.on && t.clip.is_some())
    }

    /// Another song is on the seats, or the seats are told anew: nothing was told of baked
    /// sounds. A frozen track whose baked sound is fresh starts with its plugins not loaded.
    pub(super) fn freeze_reseated(&mut self) {
        self.freeze.told.fill(Told::default());
        self.freeze.sources.clear();
        self.freeze.asked = None;
        let frozen: Vec<TrackId> = self.song.doc.frozen.iter().copied().collect();
        for track in frozen {
            if let Some(seat) = self.seats.of(track)
                && self.song.doc.is_frozen(track)
                && self.fresh_baked(track).is_some()
            {
                self.freeze.told[seat].unloaded = true;
                self.freeze.told_any = true;
            }
        }
    }

    /// Another song: who stands in is of the song before.
    pub(super) fn forget_stand_ins(&mut self) {
        let side = &mut self.freeze;
        side.keys.clear();
        side.standing.clear();
        side.kept_live.clear();
        side.stood.clear();
        side.refused = None;
    }

    /// A seat was emptied in the engine.
    pub(super) fn freeze_seat_cleared(&mut self, seat: usize) {
        if let Some(told) = self.freeze.told.get_mut(seat) {
            *told = Told::default();
        }
    }

    /// An engine made anew was told the seats and the mixer; the baked sounds follow with
    /// the next [`Play::sync_freeze`].
    pub(super) fn freeze_retell(&mut self) {
        for told in &mut self.freeze.told {
            *told = Told {
                unloaded: told.unloaded,
                ..Told::default()
            };
        }
        self.freeze.sources.clear();
    }

    /// After every input, before the mixer and the plugins are told: the engine hears which
    /// tracks sound from their baked sounds, and the plugins of frozen tracks are let go of
    /// or wanted again.
    pub fn sync_freeze(&mut self, effects: &mut Vec<Effect>) {
        // A song with no baked sound, and an engine that was told of none: nothing to say.
        if self.song.session.baked.is_empty() && !self.freeze.told_any {
            return;
        }
        let doc = self.song.doc.clone();
        let sources: Vec<[u8; 16]> = (self.song.session.baked.iter())
            .map(|b| b.source.uid)
            .collect();
        if sources != self.freeze.sources {
            self.freeze.sources = sources;
            let sources = self.all_audio();
            effects.push(Effect::Engine(EngineOp::AudioSources { sources }));
        }
        let now = self.now_us;
        for t in &doc.tracks {
            let Some(seat) = self.seats.of(t.id) else {
                continue;
            };
            let (baked, why, frozen) = self.baked_wanted(t);
            let mut told = self.freeze.told[seat];
            let clip = baked.as_ref().map(|b| (b.key, b.source.uid));
            if clip != told.clip {
                if clip.is_some() && !told.known {
                    // The engine has to know whose clips these are before it gets them.
                    told.known = true;
                    effects.push(Effect::Engine(EngineOp::Frozen { seat, on: false }));
                }
                let clips = (baked.as_ref())
                    .and_then(|b| baked_clip(&doc, b))
                    .into_iter()
                    .collect();
                told.clip = clip;
                effects.push(Effect::Engine(EngineOp::Clips { seat, clips }));
            }
            let on = clip.is_some();
            if on != told.on {
                told.on = on;
                told.on_at_us = now;
                told.known = true;
                effects.push(Effect::Engine(EngineOp::Frozen { seat, on }));
                if let (true, Some(why)) = (on, why) {
                    self.freeze.stood.push((t.id, why));
                }
            }
            let unloaded = frozen
                && on
                && (told.unloaded || now.saturating_sub(told.on_at_us) >= UNLOAD_AFTER_US);
            if unloaded && !told.unloaded {
                self.unload_instrument(seat, t, effects);
            }
            told.unloaded = unloaded;
            self.freeze.told[seat] = told;
        }
        let side = &mut self.freeze;
        side.told_any = !side.sources.is_empty() || side.told.iter().any(|t| *t != Told::default());
    }

    /// The plugin that is the instrument of the track on `seat` is let go of: the engine gets
    /// the silent place of a plugin not loaded yet, and hands the plugin back. (The plugins
    /// in the slots go with the mixer, which sees the slots of an unloaded track empty.)
    fn unload_instrument(&mut self, seat: usize, track: &Track, effects: &mut Vec<Effect>) {
        if !matches!(track.instrument, InstrumentRef::Plugin(_)) {
            return;
        }
        self.drop_plug(crate::feed::Spot::Seat(seat), effects);
        effects.push(Effect::Engine(EngineOp::Instrument {
            seat,
            instrument: self.engine_instrument(&track.instrument),
        }));
    }

    /// When the plugins of a frozen track that sounds baked are due to be let go of.
    pub(super) fn freeze_wake_us(&self) -> Option<u64> {
        let doc = &self.song.doc;
        (self.seats.taken())
            .filter(|(_, track, _)| doc.is_frozen(*track))
            .filter_map(|(seat, ..)| self.freeze.told.get(seat))
            .filter(|t| t.on && !t.unloaded)
            .map(|t| t.on_at_us + UNLOAD_AFTER_US)
            .min()
    }

    /// An edit that would change what a frozen track sounds like is not taken: the track it
    /// would have changed. Freezing, thawing and whole songs put in are not asked.
    fn frozen_refuses(&self, edit: &Edit) -> Option<TrackId> {
        if matches!(
            edit.step,
            StepKind::Freeze { .. }
                | StepKind::Unfreeze { .. }
                | StepKind::Recovered
                | StepKind::DiscardRecovered
        ) {
            return None;
        }
        let before = &self.song.doc;
        (before.frozen.iter().copied())
            .filter(|t| before.is_frozen(*t) && edit.doc.is_frozen(*t))
            .find(|t| !same_sound(before, &edit.doc, *t))
    }

    /// Whether a frozen track refuses `edit`; then the notice is noted. Asked before
    /// anything of the edit is told to the engine, a plugin or a book.
    #[must_use]
    pub(super) fn refuses(&mut self, edit: &Edit) -> bool {
        let refused = self.frozen_refuses(edit);
        if let Some(track) = refused {
            self.freeze.refused = Some(track);
        }
        refused.is_some()
    }

    /// 「フリーズ中なので変えられません」 is to be said of `track`.
    pub(super) fn note_frozen(&mut self, track: TrackId) {
        self.freeze.refused = Some(track);
    }

    /// Whether the plugin at `place` is of a frozen track: nothing of it may be changed, and
    /// the notice is noted. Asked before anything is sent to the plugin.
    #[must_use]
    pub(super) fn frozen_plugin(&mut self, place: PluginPlace) -> bool {
        let frozen = self.frozen_place(place);
        if frozen.is_some() {
            self.freeze.refused = frozen;
        }
        frozen.is_some()
    }

    /// The frozen track the plugin at `place` is of. Nothing is noted.
    pub(crate) fn frozen_place(&self, place: PluginPlace) -> Option<TrackId> {
        let track = match place {
            PluginPlace::Instrument(track) | PluginPlace::Insert(StripId::Track(track), _) => track,
            PluginPlace::Insert(..) => return None,
        };
        self.doc().is_frozen(track).then_some(track)
    }

    /// The frozen track that refused a step of this input, if one did. The notice stays to
    /// be taken.
    pub(crate) fn frozen_refusal(&self) -> Option<TrackId> {
        self.freeze.refused
    }

    /// 「フリーズ中なので変えられません」, once for an intent that was not taken.
    pub fn take_frozen_notice(&mut self) -> Option<StatusMessage> {
        let track = self.freeze.refused.take()?;
        Some(StatusMessage::FrozenTrack {
            track: self.track_ref(track)?,
        })
    }

    /// The ❄ of a track (`TracksCommand::SetFrozen`). Returns the notice to show.
    pub fn set_frozen(
        &mut self,
        track: u32,
        on: bool,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() || self.copy_waits() {
            return None;
        }
        let id = TrackId(track);
        if !on {
            let edit = unfreeze_track(self.doc(), id).ok()?;
            let _made = self.apply(edit, effects);
            return None;
        }
        let blocked = |why| Some(StatusMessage::FreezeBlocked { why });
        match can_freeze(self.doc(), id) {
            Ok(()) => {}
            Err(FreezeNo::Nothing) => return blocked(FreezeBlocked::Nothing),
            Err(FreezeNo::Keyed) => return blocked(FreezeBlocked::Keyed),
            Err(FreezeNo::Outside) => return blocked(FreezeBlocked::Outside),
            Err(FreezeNo::NoSuchTrack | FreezeNo::WrongKind | FreezeNo::Already) => return None,
        }
        // What its plugins are set to now is what comes back when it thaws: they are asked
        // first, as a duplicate asks them. Not for a track whose sound came in a pack: what
        // the song has is what that sound was made with.
        if !self.packed_holds(id) && self.ask_copy_states(id, effects) {
            self.freeze.asked = Some(id);
            return None;
        }
        self.freeze_now(id, effects);
        None
    }

    /// A 「フリーズ」 waits for the states of the track's plugins. Meanwhile the inputs that
    /// can end in a step wait too (`state/batch.rs`), so that its step comes before theirs.
    pub(crate) fn freeze_waits(&self) -> bool {
        self.freeze.asked.is_some() && self.freeze.asked == self.copy_waits_for()
    }

    /// When the plugins a 「フリーズ」 waits for count as ones that cannot say their states.
    pub(crate) fn freeze_due_us(&self) -> Option<u64> {
        self.copy_due_us().filter(|_| self.freeze_waits())
    }

    /// The plugins of a track said their states for a 「フリーズ」 that waited for them.
    /// `false`: they were asked for a duplicate.
    pub(super) fn freeze_states_said(
        &mut self,
        track: TrackId,
        states: &CopyStates,
        effects: &mut Vec<Effect>,
    ) -> bool {
        if self.freeze.asked.take_if(|t| *t == track).is_none() {
            return false;
        }
        if self.busy() || can_freeze(self.doc(), track).is_err() {
            return true;
        }
        // What a visit to a plugin's window changed and the song does not have yet becomes
        // the step it would have become, before the step of the freeze: undo of the freeze
        // then brings the plugin back as it was heard. A plugin nobody visits has nothing
        // the song lacks, whatever bytes it says.
        for (place, state) in states {
            let ticket = (self.spot_of(*place))
                .and_then(|spot| self.plug_ticket(spot))
                .zip(state.clone());
            if let Some((ticket, state)) = ticket
                && self.visit_changed(ticket, &state)
            {
                self.plugin_changed(ticket, state, PluginChange::Window, effects);
            }
        }
        self.freeze_now(track, effects);
        true
    }

    fn freeze_now(&mut self, track: TrackId, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(edit) = freeze_track(self.doc(), track) {
            // 「聞きくらべ」 of one of its slots ends: the slots will not run.
            if self.compares_on(StripId::Track(track)) {
                self.end_listening();
            }
            let _made = self.apply(edit, effects);
        }
    }

    pub fn now_us(&self) -> u64 {
        self.now_us
    }

    /// The track as the screen names it now.
    pub fn track_named(&self, track: TrackId) -> Option<meloet_protocol::TrackRef> {
        self.track_ref(track)
    }

    /// Every plugin of `track` can be rendered by a job: this PC has it, and it has not
    /// stopped.
    pub fn plugins_render(&self, track: TrackId) -> bool {
        let Some(t) = self.song.doc.track(track) else {
            return false;
        };
        plugin_places(t).into_iter().all(|place| {
            let known = (self.song.doc.plugin(place)).is_some_and(|p| self.has_plugin(&p.key));
            known && !self.plugin_is_down(Play::slot_ref(place))
        })
    }

    /// A person touched the track (the keys go to it): it does not stand in for the PC any
    /// more, until the PC cannot keep up again.
    pub fn touched(&mut self, track: TrackId) {
        self.freeze.standing.remove(&track);
    }

    /// The tracks that stand in from now on while their baked sounds are fresh (the PC
    /// cannot keep up); the ones asked before stay. Listening only.
    pub fn stand_in(&mut self, tracks: impl IntoIterator<Item = TrackId>) {
        self.freeze.standing.extend(tracks);
    }

    /// No track stands in for the PC any more.
    pub fn end_stand_ins(&mut self) {
        self.freeze.standing.clear();
    }

    /// `TracksCommand::EndStandIn`: the track sounds through its plugins again, and does not stand
    /// in by itself any more.
    pub fn end_stand_in(&mut self, track: u32) {
        let id = TrackId(track);
        if self.sounds_baked(id) && !self.song.doc.is_frozen(id) {
            self.freeze.kept_live.insert(id);
            self.freeze.standing.remove(&id);
        }
    }

    /// The tracks whose baked sounds began to stand in since this was last asked.
    pub fn take_stood_in(&mut self) -> Vec<(TrackId, StandInWhy)> {
        std::mem::take(&mut self.freeze.stood)
    }

    /// The tracks that could stand in: keys tracks with a plugin that are neither frozen nor
    /// kept live, in the order of the song, each with its key and whether its baked sound is
    /// fresh.
    pub fn stand_in_candidates(&mut self) -> Vec<(TrackId, BakeKey, bool)> {
        let doc = self.song.doc.clone();
        let kept_live = self.freeze.kept_live.clone();
        let mut all = Vec::new();
        for t in &doc.tracks {
            let could = has_plugin(t) && !doc.is_frozen(t.id) && can_bake(&doc, t.id).is_ok();
            if !could || kept_live.contains(&t.id) {
                continue;
            }
            if let Some(key) = self.bake_key(t.id) {
                let fresh = self.fresh_baked(t.id).is_some() || self.packed_holds(t.id);
                all.push((t.id, key, fresh));
            }
        }
        all
    }

    /// The frozen tracks whose baked sound is not fresh, each with its key.
    pub fn frozen_unbaked(&mut self) -> Vec<(TrackId, BakeKey)> {
        let frozen: Vec<TrackId> = self.song.doc.frozen.iter().copied().collect();
        let mut all = Vec::new();
        for track in frozen {
            let doc = &self.song.doc;
            if !doc.is_frozen(track) || can_bake(doc, track).is_err() {
                continue;
            }
            if self.fresh_baked(track).is_none()
                && !self.packed_holds(track)
                && let Some(key) = self.bake_key(track)
            {
                all.push((track, key));
            }
        }
        all
    }

    /// `TrackView::freeze`, without the percent of a baked sound being made.
    pub fn freeze_view(&self, track: &Track) -> Option<FreezeView> {
        if track.kind.is_vocal() {
            return None;
        }
        let doc = &self.song.doc;
        let baked = self.sounds_baked(track.id);
        let frozen = doc.is_frozen(track.id);
        let state = match (frozen, baked) {
            (true, true) => FreezeState::Frozen,
            (true, false) => FreezeState::Preparing,
            (false, true) => FreezeState::StandIn,
            (false, false) => FreezeState::Off,
        };
        let stand_in = (state == FreezeState::StandIn).then(|| {
            if self.plugin_missing(track) {
                StandInWhy::PluginMissing
            } else if self.plugin_down(track) {
                StandInWhy::PluginDown
            } else {
                StandInWhy::Overload
            }
        });
        let blocked = match can_freeze(doc, track.id) {
            Err(FreezeNo::Nothing) if state == FreezeState::Off => Some(FreezeBlocked::Nothing),
            Err(FreezeNo::Keyed) if state == FreezeState::Off => Some(FreezeBlocked::Keyed),
            Err(FreezeNo::Outside) if state == FreezeState::Off => Some(FreezeBlocked::Outside),
            _ => None,
        };
        let packed = !frozen
            && blocked.is_none()
            && has_plugin(track)
            && (doc.track(track.id)).is_some_and(|t| self.packed_holds_now(t));
        Some(FreezeView {
            state,
            percent: None,
            stand_in,
            blocked,
            packed,
        })
    }

    /// The rate the engine runs at, which the plugins are loaded for.
    pub fn engine_rate(&self) -> u32 {
        self.plug_rate()
    }
}

#[cfg(test)]
mod tests;
