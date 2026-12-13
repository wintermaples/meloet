//! The plugins the engine holds for the song and the shelf: which is where, and how far each
//! has come (docs/architecture.md 20-10).
//!
//! A plugin is loaded off the core thread ([`Effect::LoadPlugin`]) under a ticket. Until the
//! answer comes its place in the engine is silent (an instrument) or empty (an effect); then
//! `EngineOp::Plug` puts it there. Nothing here unloads: a plugin is let go of when the
//! engine hands it back, which it does when something else takes its place.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::mixer::{moved_slot, set_plugin_state};
use meloet_model::{
    InstrumentGroup, InstrumentRef, PluginChange, PluginOutputs, PluginPlace, PluginRef, StripId,
    TrackId,
};
use meloet_plugin::HostKind;
use meloet_plugin::wire::KeyName;
use meloet_protocol::{InsertRef, PluginSlotRef, PluginState, PluginWindowKind, StatusMessage};

use super::Play;
use super::mixer::{strip_id, strip_ref};
use super::seats::AUDITION_SEAT;
use super::shelf::Mode;
use super::sounds::Sample;
use crate::added::sound_ref;
use crate::feed::{EngineOp, Spot, StripSeat};
use crate::plugins::hosts::OutputSet;
use crate::state::{Effect, PluginAsk, StateAsk};

mod copies;
mod dragout;
pub(crate) mod keys;
mod stateput;

pub(super) use copies::CopyStates;
pub use dragout::{PLUGIN_DROP_KEEP_US, PluginDrop};

/// The sample rate of the engine before any stream told another.
const START_RATE: u32 = 48_000;

/// The state a plugin is loaded with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlugState {
    /// As the plugin starts.
    Fresh,
    Bytes(Arc<[u8]>),
    /// What the plugin of this ticket says its state is now; when it cannot say, what was
    /// last known of it.
    Of(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Loading,
    Ready,
    /// Its process answers no more.
    Stopped,
    /// Stopped, and being put into a new process.
    Reloading,
    /// It did not load.
    Failed,
}

#[derive(Debug, Clone)]
pub(super) struct Plug {
    pub spot: Spot,
    pub ticket: u64,
    /// As it was asked for: the key, and the state it was given.
    pub plugin: Arc<PluginRef>,
    pub phase: Phase,
    /// It is in the engine. A plugin that became ready under a trial waits until the trial
    /// is over.
    pub placed: bool,
    /// What window it has, as the plugin itself said when it was loaded (a VST3 plugin does
    /// not say).
    window: Option<PluginWindowKind>,
    /// What the plugin said its state was while the song had it "as it starts" (an empty
    /// state): taking a step back to that puts this state back, in place of loading the
    /// plugin anew.
    base: Option<Arc<[u8]>>,
    base_asked: bool,
    /// How many states were put back into it.
    pub puts: u32,
    /// The output sets it has, as its plugin host said when it was loaded.
    sets: Option<Arc<[OutputSet]>>,
    /// The settings of its output sets its plugin host was last told, or is told with the
    /// load on its way.
    told: PluginOutputs,
    /// The keys it names, as its plugin host said last ([`keys::cleaned`]); `None` while it
    /// has said nothing or names no key.
    key_names: Option<Arc<[KeyName]>>,
    /// The sample rate its plugin host was last asked to run it at.
    rate: u32,
    /// What it made of the last state the AI link put into it.
    put_made: Option<stateput::PutMade>,
}

impl Plug {
    /// It sounds: its window can be opened and its parameters moved.
    pub fn sounds(&self) -> bool {
        self.phase == Phase::Ready && self.placed
    }

    /// Its plugin host is told the settings of its output sets when they are not the ones
    /// it was told last. One that is loading is told when its load answers.
    fn tell_outputs(&mut self, effects: &mut Vec<Effect>) {
        let wanted = wanted_outputs(self.spot, &self.plugin);
        if self.told == wanted || matches!(self.phase, Phase::Loading | Phase::Failed) {
            return;
        }
        self.told = wanted.clone();
        effects.push(Effect::SetPluginOutputs {
            ticket: self.ticket,
            outputs: wanted,
        });
    }
}

/// The settings of the output sets a plugin at `spot` has: only a track's instrument has
/// any other than the default (docs/architecture.md 20-15).
fn wanted_outputs(spot: Spot, plugin: &PluginRef) -> PluginOutputs {
    match spot {
        Spot::Seat(_) => plugin.outputs.clone(),
        Spot::Trial(_) | Spot::Insert(..) | Spot::Sample => PluginOutputs::default(),
    }
}

#[derive(Debug)]
pub(super) struct Plugs {
    pub list: Vec<Plug>,
    next: u64,
    /// Every plugin this PC has, by its exact key, with the bundle it is loaded from, what
    /// the scan says of its window and what it sounds in.
    known: HashMap<Arc<str>, (PathBuf, PluginWindowKind, HostKind)>,
    rate: u32,
    /// The tickets of the song's plugins that stopped, in the order they did.
    stopped: Vec<u64>,
    /// The phrase the sample plays once its plugin is loaded.
    sample_group: InstrumentGroup,
    /// What the AI link reads of plugins' states and puts into them.
    state_puts: stateput::StatePuts,
    /// A duplicate that waits for the states of the track's plugins.
    copying: copies::Copying,
    /// The MIDI files a plugin dragged out last (`dragout`).
    dropped: Option<PluginDrop>,
    /// Counts the drops of plugins; `PluginDrop::id`.
    drops: u32,
}

impl Default for Plugs {
    fn default() -> Plugs {
        Plugs {
            list: Vec::new(),
            next: 1,
            known: HashMap::new(),
            rate: START_RATE,
            stopped: Vec::new(),
            sample_group: InstrumentGroup::Synth,
            state_puts: stateput::StatePuts::default(),
            copying: copies::Copying::default(),
            dropped: None,
            drops: 0,
        }
    }
}

impl Plugs {
    pub fn at(&self, spot: Spot) -> Option<&Plug> {
        self.list.iter().find(|p| p.spot == spot)
    }

    pub fn of(&self, ticket: u64) -> Option<&Plug> {
        self.list.iter().find(|p| p.ticket == ticket)
    }

    fn of_mut(&mut self, ticket: u64) -> Option<&mut Plug> {
        self.list.iter_mut().find(|p| p.ticket == ticket)
    }

    fn at_mut(&mut self, spot: Spot) -> Option<&mut Plug> {
        self.list.iter_mut().find(|p| p.spot == spot)
    }

    fn ticket(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }
}

/// What came of asking for a plugin at a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    /// It is there already, or on its way.
    Kept,
    /// It is being loaded now; what was at the spot is no plugin of the book any more.
    Loading,
    /// This PC does not have it.
    Missing,
}

impl Play {
    /// The plugins this PC has. Told at the start and whenever the scan has news.
    pub fn set_known_plugins(&mut self, known: crate::exporting::KnownPlugins) {
        self.plugs.known = (known.into_iter())
            .map(|(key, bundle, window, host)| (key, (bundle, window, host)))
            .collect();
    }

    /// Whether the plugin at `place` has a window of its own that meloet opens: as the
    /// plugin said when it was loaded, else as the scan found it. One this PC does not have
    /// counts as having none.
    pub(super) fn window_kind(&self, place: PluginPlace, key: &str) -> PluginWindowKind {
        let said = (self.spot_of(place))
            .and_then(|spot| self.plugs.at(spot))
            .filter(|plug| &*plug.plugin.key == key)
            .and_then(|plug| plug.window);
        let scanned = || (self.plugs.known.get(key)).map(|(_, window, _)| *window);
        said.or_else(scanned).unwrap_or(PluginWindowKind::None)
    }

    /// `PluginSaid::Editor`.
    pub(super) fn plug_window_said(&mut self, ticket: u64, window: PluginWindowKind) {
        if let Some(plug) = self.plugs.of_mut(ticket) {
            plug.window = Some(window);
        }
    }

    /// `PluginSaid::Outputs`.
    pub(super) fn plug_outputs_said(&mut self, ticket: u64, sets: Vec<OutputSet>) {
        if let Some(plug) = self.plugs.of_mut(ticket) {
            plug.sets = Some(sets.into());
        }
    }

    /// The output sets of the plugin that is the track's instrument, as its plugin host
    /// said when it was loaded; `None` while it is not loaded (yet).
    pub(crate) fn instrument_sets(&self, track: TrackId) -> Option<Arc<[OutputSet]>> {
        let InstrumentRef::Plugin(p) = &self.doc().track(track)?.instrument else {
            return None;
        };
        let plug = self.plugs.at(Spot::Seat(self.seats.of(track)?))?;
        (plug.plugin.key == p.key).then(|| plug.sets.clone())?
    }

    /// [`Play::instrument_sets`] of every track whose instrument plugin is loaded.
    pub(crate) fn all_instrument_sets(&self) -> Vec<(TrackId, Arc<[OutputSet]>)> {
        (self.doc().tracks.iter())
            .filter_map(|t| Some((t.id, self.instrument_sets(t.id)?)))
            .collect()
    }

    /// Whether meloet opens the plugin's window.
    pub(super) fn plug_opens(&self, plug: &Plug) -> bool {
        let scanned = || (self.plugs.known.get(&*plug.plugin.key)).map(|(_, window, _)| *window);
        plug.window.or_else(scanned) == Some(PluginWindowKind::Opens)
    }

    /// Before the first change to a plugin the song has "as it starts": its state is asked
    /// for, so that a step back has something to put back.
    pub(super) fn want_base(&mut self, ticket: u64, effects: &mut Vec<Effect>) {
        if let Some(plug) = self.plugs.of_mut(ticket)
            && plug.plugin.state.is_empty()
            && plug.base.is_none()
            && !plug.base_asked
        {
            plug.base_asked = true;
            effects.push(Effect::AskPlugin {
                ticket,
                ask: PluginAsk::State(StateAsk::Base),
            });
        }
    }

    /// The plugin said its state while nothing was changed in it yet.
    pub(super) fn base_said(&mut self, ticket: u64, state: &Arc<[u8]>) {
        if let Some(plug) = self.plugs.of_mut(ticket)
            && plug.plugin.state.is_empty()
            && plug.base.is_none()
        {
            plug.base = Some(state.clone());
        }
    }

    /// The plugin said its state after a change made in it (its window, the parameters
    /// panel): the song gets the state as one step. The plugin has the state already, so
    /// nothing is put back into it. The state the song has already is no step.
    pub(super) fn plugin_changed(
        &mut self,
        ticket: u64,
        state: Arc<[u8]>,
        change: PluginChange,
        effects: &mut Vec<Effect>,
    ) {
        // The lanes that rest with this step (docs/architecture.md 21-10, 21-11).
        let rests = match change {
            PluginChange::Param(param) => self.take_param_rests(ticket, param),
            PluginChange::Window => self.take_window_rests(ticket, effects),
        };
        let edit = self.plugin_state_edit(ticket, state, change);
        // Before the book takes the state for the song's: a frozen track's plugin gets the
        // song's state again.
        if let Some(edit) = &edit
            && self.refuses(edit)
        {
            self.put_song_state_back(ticket, effects);
            return;
        }
        if let Some(edit) = &edit
            && let (Some(place), Some(plug)) = (self.plugin_place_of(ticket), self.plugs.of(ticket))
            && let Some(now) = edit.doc.plugin(place).filter(|p| p.key == plug.plugin.key)
        {
            let now = now.clone();
            if let Some(plug) = self.plugs.of_mut(ticket) {
                plug.plugin = now;
            }
        }
        let name = match change {
            PluginChange::Param(param) => self.panel_param_name(ticket, param),
            PluginChange::Window => None,
        };
        if self.apply_resting(edit, &rests, true, effects)
            && let Some(name) = name
        {
            self.note_param_step(name);
        }
    }

    fn plugin_place_of(&self, ticket: u64) -> Option<PluginPlace> {
        self.place_of(self.plugs.of(ticket)?.spot)
    }

    /// The step that gives the song the plugin's state, if it is another.
    fn plugin_state_edit(
        &self,
        ticket: u64,
        state: Arc<[u8]>,
        change: PluginChange,
    ) -> Option<meloet_model::Edit> {
        let plug = self.plugs.of(ticket)?;
        // The state it started with, said again: the song has that as "as it starts".
        if plug.plugin.state.is_empty() && plug.base.as_ref() == Some(&state) {
            return None;
        }
        let place = self.place_of(plug.spot)?;
        set_plugin_state(self.doc(), place, &plug.plugin.key, state, change).ok()
    }

    /// The shelf's 「決める」 just made the auditioned plugin the instrument of `track`, as it
    /// sounds: it is asked for its state, which that step is to hold.
    pub(super) fn ask_confirm_state(&mut self, track: TrackId, effects: &mut Vec<Effect>) {
        let place = PluginPlace::Instrument(track);
        let Some(plug) = self.spot_of(place).and_then(|spot| self.plugs.at(spot)) else {
            return;
        };
        let same = (self.doc().plugin(place)).is_some_and(|p| p.key == plug.plugin.key);
        if !plug.sounds() || !same {
            return;
        }
        let at = self.song_place();
        effects.push(Effect::AskPlugin {
            ticket: plug.ticket,
            ask: PluginAsk::State(StateAsk::Confirm {
                at,
                puts: plug.puts,
            }),
        });
    }

    /// The plugin said its state for the step of 「決める」: the step holds it, when it is
    /// still the last step done. When another step came first, the state is a step of its own,
    /// as at the end of a visit to the plugin's window. Nothing changes when it is the state
    /// the plugin started with, or when another state was put into the plugin since.
    pub(in crate::play) fn confirm_state_said(
        &mut self,
        ticket: u64,
        (at, puts): ((u32, u64), u32),
        state: Arc<[u8]>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(spot) = (self.plugs.of(ticket))
            .filter(|p| p.sounds() && p.puts == puts && at.0 == self.serial)
            .map(|p| p.spot)
        else {
            return;
        };
        if self.song_place() != at || self.history.redo_count() > 0 {
            self.plugin_changed(ticket, state, PluginChange::Window, effects);
            return;
        }
        let (Some(place), Some(edit)) = (
            self.place_of(spot),
            self.plugin_state_edit(ticket, state, PluginChange::Window),
        ) else {
            return;
        };
        let Some(now) = edit.doc.plugin(place).cloned() else {
            return;
        };
        if self.refuses(&edit) {
            self.put_song_state_back(ticket, effects);
            return;
        }
        // The plugin and its seat have the state already: nothing is put into the plugin, and
        // a trial on the seat is not taken for stale.
        if let Some(plug) = self.plugs.of_mut(ticket) {
            plug.plugin = now.clone();
        }
        if let (Spot::Seat(seat), PluginPlace::Instrument(_)) = (spot, place) {
            self.seats.set_instrument(seat, InstrumentRef::Plugin(now));
        }
        let _made = self.amend(edit, false, effects);
    }

    pub(super) fn has_plugin(&self, key: &str) -> bool {
        self.plugs.known.contains_key(key)
    }

    /// What the engine is given for a seat's instrument: the sine wave in place of a plugin
    /// this PC does not have, so that its track is not silent.
    pub(crate) fn engine_instrument(&self, instrument: &InstrumentRef) -> InstrumentRef {
        match instrument {
            InstrumentRef::Plugin(p) if !self.has_plugin(&p.key) => InstrumentRef::SINE,
            other => other.clone(),
        }
    }

    /// Forgets the plugin at the spot. One that is loaded and not in the engine is let go of
    /// here; any other goes when the engine hands it back, or when its load answers.
    pub(super) fn drop_plug(&mut self, spot: Spot, effects: &mut Vec<Effect>) {
        let plugs = &mut self.plugs;
        if let Some(at) = plugs.list.iter().position(|p| p.spot == spot) {
            let gone = plugs.list.remove(at);
            plugs.stopped.retain(|t| *t != gone.ticket);
            if gone.phase != Phase::Loading && !gone.placed {
                effects.push(Effect::DropPlugin {
                    ticket: gone.ticket,
                });
            }
        }
    }

    /// Makes `plugin` the one at `spot`: kept when it is there with the same state, given
    /// the new state when only that differs, else loaded anew. `from`: load it with the
    /// state the plugin of that ticket has now.
    pub(super) fn want_plug(
        &mut self,
        spot: Spot,
        plugin: &Arc<PluginRef>,
        from: Option<u64>,
        effects: &mut Vec<Effect>,
    ) -> Want {
        if let Some(have) = self.plugs.at_mut(spot)
            && have.plugin.key == plugin.key
            && from.is_none()
        {
            if have.plugin.state == plugin.state {
                have.plugin = plugin.clone();
                have.tell_outputs(effects);
                return Want::Kept;
            }
            let state = match plugin.state.is_empty() {
                true => have.base.clone(),
                false => Some(plugin.state.clone()),
            };
            if let (Phase::Ready, Some(state)) = (have.phase, state) {
                have.plugin = plugin.clone();
                have.puts += 1;
                let ticket = have.ticket;
                effects.push(Effect::SetPluginState { ticket, state });
                have.tell_outputs(effects);
                self.table_stale(ticket);
                self.visit_overtaken(ticket, effects);
                self.lanes_anew(spot, effects);
                return Want::Kept;
            }
        }
        self.drop_plug(spot, effects);
        let Some((bundle, _, host)) = self.plugs.known.get(&*plugin.key).cloned() else {
            return Want::Missing;
        };
        let ticket = self.plugs.ticket();
        let outputs = wanted_outputs(spot, plugin);
        self.plugs.list.push(Plug {
            spot,
            ticket,
            plugin: plugin.clone(),
            phase: Phase::Loading,
            placed: false,
            window: None,
            base: None,
            base_asked: false,
            puts: 0,
            sets: None,
            told: outputs.clone(),
            key_names: None,
            rate: self.plugs.rate,
            put_made: None,
        });
        effects.push(Effect::LoadPlugin {
            ticket,
            key: plugin.key.clone(),
            bundle,
            host,
            state: match from {
                Some(ticket) => PlugState::Of(ticket),
                None if plugin.state.is_empty() => PlugState::Fresh,
                None => PlugState::Bytes(plugin.state.clone()),
            },
            sample_rate: self.plugs.rate,
            outputs,
            role: spot.role(),
        });
        Want::Loading
    }

    /// The seat's own instrument is `instrument` from now on: the engine is told, and a
    /// plugin is loaded. Not for a seat with a trial on it.
    pub(super) fn seat_instrument(
        &mut self,
        seat: usize,
        instrument: &InstrumentRef,
        effects: &mut Vec<Effect>,
    ) {
        let given = match instrument {
            // The plugin of a frozen track that sounds baked is not loaded.
            InstrumentRef::Plugin(_) if self.seat_unloaded(seat) => {
                self.drop_plug(Spot::Seat(seat), effects);
                self.engine_instrument(instrument)
            }
            InstrumentRef::Plugin(p) => match self.want_plug(Spot::Seat(seat), p, None, effects) {
                Want::Kept => return,
                Want::Loading => instrument.clone(),
                Want::Missing => InstrumentRef::SINE,
            },
            other => {
                self.drop_plug(Spot::Seat(seat), effects);
                other.clone()
            }
        };
        effects.push(Effect::Engine(EngineOp::Instrument {
            seat,
            instrument: given,
        }));
    }

    /// The seat on which a row is tried over the track's own instrument.
    fn trial_seat(&self) -> Option<usize> {
        match (self.shelf.mode, &self.shelf.trial) {
            (Mode::Replace(track), Some(_)) => self.seats.of(track),
            _ => None,
        }
    }

    /// A seat was emptied in the engine: nothing of it is in the book any more.
    pub(super) fn seat_plugs_gone(&mut self, seat: usize, effects: &mut Vec<Effect>) {
        let gone: Vec<Spot> = (self.plugs.list.iter())
            .map(|p| p.spot)
            .filter(|spot| match *spot {
                Spot::Seat(s) | Spot::Trial(s) => s == seat,
                Spot::Insert(strip, _) => strip == StripSeat::Track(seat),
                Spot::Sample => false,
            })
            .collect();
        for spot in gone {
            self.drop_plug(spot, effects);
        }
    }

    /// The plugin at `from`, if any, counts as the one at `to`, where the engine has it now.
    pub(super) fn move_plug(&mut self, from: Spot, to: Spot, effects: &mut Vec<Effect>) {
        if self.plugs.at(from).is_some() {
            self.drop_plug(to, effects);
        }
        if let Some(plug) = self.plugs.at_mut(from) {
            plug.spot = to;
        }
    }

    /// The slot `from` of the strip went to `to` in the engine, and the slots between moved
    /// by one: the plugins in them are where the engine has them.
    pub(super) fn plugs_follow(&mut self, strip: StripSeat, from: usize, to: usize) {
        for plug in &mut self.plugs.list {
            if let Spot::Insert(s, slot) = plug.spot
                && s == strip
            {
                plug.spot = Spot::Insert(s, moved_slot(slot, from, to));
            }
        }
    }

    /// A trial on `seat` ended and the seat's own instrument is back: its plugin, when it
    /// became ready meanwhile, goes on the seat now; when it did not load, the sine wave does.
    pub(super) fn place_waiting(&mut self, seat: usize, effects: &mut Vec<Effect>) {
        let Some(plug) = self.plugs.at_mut(Spot::Seat(seat)) else {
            return;
        };
        match plug.phase {
            Phase::Ready if !plug.placed => {
                plug.placed = true;
                effects.push(Effect::Engine(EngineOp::Plug {
                    ticket: plug.ticket,
                    spot: plug.spot,
                }));
            }
            Phase::Failed => effects.push(Effect::Engine(EngineOp::Instrument {
                seat,
                instrument: InstrumentRef::SINE,
            })),
            _ => {}
        }
    }

    /// Whether the plugin of `ticket` waits for its first load ([`Effect::LoadPlugin`]).
    pub fn plugin_waits(&self, ticket: u64) -> bool {
        (self.plugs.of(ticket)).is_some_and(|p| p.phase == Phase::Loading)
    }

    pub(super) fn plug_loading(&self, spot: Spot) -> bool {
        (self.plugs.at(spot)).is_some_and(|p| matches!(p.phase, Phase::Loading | Phase::Reloading))
    }

    pub(super) fn plug_ticket(&self, spot: Spot) -> Option<u64> {
        self.plugs.at(spot).map(|p| p.ticket)
    }

    /// The answer to [`Effect::LoadPlugin`] and [`Effect::ReloadPlugin`]: the plugin is
    /// ready for the engine.
    pub fn plugin_loaded(&mut self, ticket: u64, effects: &mut Vec<Effect>) {
        let trial_seat = self.trial_seat();
        let plugs = &mut self.plugs;
        let Some(plug) = plugs.list.iter_mut().find(|p| p.ticket == ticket) else {
            // Nothing waits for it any more.
            effects.push(Effect::DropPlugin { ticket });
            return;
        };
        plug.phase = Phase::Ready;
        // Settings changed while it was loading.
        plug.tell_outputs(effects);
        // A process started again answers no ask the old one was sent.
        plug.base_asked = plug.base.is_some();
        plugs.stopped.retain(|t| *t != ticket);
        let spot = plug.spot;
        match spot {
            // Under a trial the engine would take it for the tried one.
            Spot::Seat(seat) if trial_seat == Some(seat) => plug.placed = false,
            Spot::Sample => {
                plug.placed = true;
                let group = plugs.sample_group;
                effects.push(Effect::Engine(EngineOp::PlugSample { ticket, group }));
                if let Some(waiting) = self.shelf.sample_waiting.take() {
                    self.shelf.sample = Some(Sample {
                        instrument: waiting.instrument,
                        started_us: self.now_us + waiting.latency_us,
                        pattern: None,
                    });
                }
            }
            _ => {
                plug.placed = true;
                effects.push(Effect::Engine(EngineOp::Plug { ticket, spot }));
                self.lanes_anew(spot, effects);
            }
        }
        // Loaded again, it may list its parameters another way.
        self.table_stale(ticket);
        // What a row of the shelf starts with: 「決める」 gives the song another state only.
        if Self::is_trial_spot(spot) {
            self.want_base(ticket, effects);
        }
        // Loaded again at a sample rate the stream no longer runs at.
        let rate = self.plugs.rate;
        if let Some(at) =
            (self.plugs.list.iter()).position(|p| p.ticket == ticket && p.rate != rate)
        {
            self.load_again_at(at, true, effects);
        }
    }

    /// The lanes of the track a plugin of the song sits on go to the engine again, which
    /// gives the plugin their values anew.
    fn lanes_anew(&mut self, spot: Spot, effects: &mut Vec<Effect>) {
        if let Spot::Seat(seat) | Spot::Insert(StripSeat::Track(seat), _) = spot {
            self.resend_automation(seat, effects);
        }
    }

    /// The row that is tried could not be loaded, or stopped: the shelf says so under it and
    /// nothing is tried any more.
    fn trial_failed(&mut self, effects: &mut Vec<Effect>) {
        self.shelf.unreadable = self.shelf.trial.as_ref().map(sound_ref);
        self.end_audition(effects);
    }

    fn is_trial_spot(spot: Spot) -> bool {
        matches!(spot, Spot::Seat(AUDITION_SEAT) | Spot::Trial(_))
    }

    /// The other answer to [`Effect::LoadPlugin`] and [`Effect::ReloadPlugin`]. A track's
    /// instrument that did not load sounds as the sine wave (spec 3, 89-12); returns what the
    /// status line says of it then.
    pub fn plugin_unreadable(
        &mut self,
        ticket: u64,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let trial_seat = self.trial_seat();
        let plug = self.plugs.list.iter_mut().find(|p| p.ticket == ticket)?;
        let spot = plug.spot;
        match plug.phase {
            // Still as it was: stopped.
            Phase::Reloading => plug.phase = Phase::Stopped,
            _ if Self::is_trial_spot(spot) => self.trial_failed(effects),
            _ if spot == Spot::Sample => self.stop_sample(effects),
            _ => {
                plug.phase = Phase::Failed;
                let Spot::Seat(seat) = spot else {
                    return None;
                };
                let key = plug.plugin.key.clone();
                let name = plug.plugin.name.to_string();
                if trial_seat != Some(seat) {
                    effects.push(Effect::Engine(EngineOp::Instrument {
                        seat,
                        instrument: InstrumentRef::SINE,
                    }));
                }
                let tracks = (self.plugs.list.iter())
                    .filter(|p| matches!(p.spot, Spot::Seat(_)) && p.phase == Phase::Failed)
                    .filter(|p| p.plugin.key == key)
                    .count() as u32;
                return Some(StatusMessage::PluginUnreadable { name, tracks });
            }
        }
        None
    }

    /// The plugin at a place of the song is there and did not load.
    pub fn plugin_failed(&self, place: PluginPlace) -> bool {
        let key = self.doc().plugin(place).map(|p| &p.key);
        (self.spot_of(place).and_then(|spot| self.plugs.at(spot)))
            .is_some_and(|p| p.phase == Phase::Failed && Some(&p.plugin.key) == key)
    }

    /// The process of the plugin answers no more.
    pub fn plugin_stopped(&mut self, ticket: u64, effects: &mut Vec<Effect>) {
        let Some(plug) = self.plugs.list.iter_mut().find(|p| p.ticket == ticket) else {
            return;
        };
        let spot = plug.spot;
        if Self::is_trial_spot(spot) {
            self.trial_failed(effects);
        } else if spot == Spot::Sample {
            self.stop_sample(effects);
        } else if plug.phase != Phase::Stopped {
            plug.phase = Phase::Stopped;
            self.plugs.stopped.retain(|t| *t != ticket);
            self.plugs.stopped.push(ticket);
            self.revive_stopped(ticket, effects);
        }
    }

    /// Loads every plugin of the book again under a new ticket. `live`: with the state each
    /// has now (the old ones still run); else with the state it was asked for with.
    fn load_again(&mut self, live: bool, effects: &mut Vec<Effect>) {
        for at in 0..self.plugs.list.len() {
            self.load_again_at(at, live, effects);
        }
    }

    /// [`Play::load_again`] of the plugin at `at` of the book.
    fn load_again_at(&mut self, at: usize, live: bool, effects: &mut Vec<Effect>) {
        let plugs = &mut self.plugs;
        let old = plugs.list[at].clone();
        let state = match old.phase {
            // A state on its way in is not in the song yet, and its step never comes. One
            // that was never in the engine has the song's state.
            Phase::Ready if live && old.placed && !plugs.state_puts.putting_into(old.ticket) => {
                PlugState::Of(old.ticket)
            }
            // A stopped one waits for 「もう一度読みこむ」 while the engine that holds it runs;
            // into a new engine it is loaded anew, as the song has it.
            Phase::Stopped if live => return,
            Phase::Reloading | Phase::Failed => return,
            _ if old.plugin.state.is_empty() => PlugState::Fresh,
            _ => PlugState::Bytes(old.plugin.state.clone()),
        };
        let Some((bundle, _, host)) = plugs.known.get(&*old.plugin.key).cloned() else {
            return;
        };
        let ticket = plugs.ticket();
        if old.phase == Phase::Ready && !old.placed {
            effects.push(Effect::DropPlugin { ticket: old.ticket });
        }
        plugs.stopped.retain(|t| *t != old.ticket);
        if matches!(state, PlugState::Of(_)) {
            self.visit_moved(old.ticket, ticket);
        }
        let plugs = &mut self.plugs;
        let plug = &mut plugs.list[at];
        plug.ticket = ticket;
        plug.phase = Phase::Loading;
        plug.rate = plugs.rate;
        plug.told = wanted_outputs(old.spot, &old.plugin);
        effects.push(Effect::LoadPlugin {
            ticket,
            key: old.plugin.key.clone(),
            bundle,
            host,
            state,
            sample_rate: plugs.rate,
            outputs: plug.told.clone(),
            role: old.spot.role(),
        });
    }

    /// The stream runs at `rate`: a plugin is made for one rate, so every one is loaded
    /// again when it is another than before.
    pub fn set_plug_rate(&mut self, rate: u32, effects: &mut Vec<Effect>) {
        if rate != self.plugs.rate && rate > 0 {
            self.plugs.rate = rate;
            self.load_again(true, effects);
        }
    }

    /// The rate the plugins are loaded for: the one the engine runs at.
    pub(super) fn plug_rate(&self) -> u32 {
        self.plugs.rate
    }

    /// The engine was made anew, without the plugins the old one held.
    pub fn plugs_lost(&mut self, effects: &mut Vec<Effect>) {
        for plug in &mut self.plugs.list {
            plug.placed = false;
        }
        self.load_again(false, effects);
    }

    /// After every input: a plugin of the song that this PC did not have when its track was
    /// seated, and has now (the scan found it), is loaded.
    pub fn sync_plugs(&mut self, effects: &mut Vec<Effect>) {
        let trial_seat = self.trial_seat();
        let waiting: Vec<(usize, Arc<PluginRef>)> = (self.doc().tracks.iter())
            .filter_map(|t| match &t.instrument {
                InstrumentRef::Plugin(p) => Some((self.seats.of(t.id)?, p.clone())),
                _ => None,
            })
            .filter(|(seat, p)| {
                self.plugs.at(Spot::Seat(*seat)).is_none()
                    && self.has_plugin(&p.key)
                    && !self.seat_unloaded(*seat)
            })
            .collect();
        for (seat, plugin) in waiting {
            self.want_plug(Spot::Seat(seat), &plugin, None, effects);
            // The seat sounds as the sine wave until now. Under a trial the engine would
            // take a new instrument for the tried one; the sine wave then stays set aside.
            if trial_seat != Some(seat) {
                effects.push(Effect::Engine(EngineOp::Instrument {
                    seat,
                    instrument: InstrumentRef::Plugin(plugin),
                }));
            }
        }
    }

    fn strip_of(&self, strip: StripSeat) -> Option<StripId> {
        Some(match strip {
            StripSeat::Track(seat) => StripId::Track(self.track_on(seat)?),
            StripSeat::Return(bus) => StripId::Return(bus),
            StripSeat::Master => StripId::Master,
            StripSeat::Folder(seat) => StripId::Folder(self.mix_told.folder_on(seat)?),
        })
    }

    fn track_on(&self, seat: usize) -> Option<TrackId> {
        (self.seats.taken()).find_map(|(s, track, _)| (s == seat).then_some(track))
    }

    pub(super) fn strip_seat(&self, strip: StripId) -> Option<StripSeat> {
        Some(match strip {
            StripId::Track(track) => StripSeat::Track(self.seats.of(track)?),
            StripId::Return(bus) => StripSeat::Return(bus),
            StripId::Master => StripSeat::Master,
            StripId::Folder(id) => StripSeat::Folder(self.mix_told.folder_seat(id)?),
        })
    }

    pub(super) fn place_of(&self, spot: Spot) -> Option<PluginPlace> {
        match spot {
            Spot::Seat(seat) => Some(PluginPlace::Instrument(self.track_on(seat)?)),
            Spot::Insert(strip, slot) => Some(PluginPlace::Insert(self.strip_of(strip)?, slot)),
            Spot::Trial(_) | Spot::Sample => None,
        }
    }

    pub(super) fn spot_of(&self, place: PluginPlace) -> Option<Spot> {
        Some(match place {
            PluginPlace::Instrument(track) => Spot::Seat(self.seats.of(track)?),
            PluginPlace::Insert(strip, slot) => Spot::Insert(self.strip_seat(strip)?, slot),
        })
    }

    /// How the plugin at a place of the song is, for the screen.
    pub fn plugin_state(&self, place: PluginPlace) -> PluginState {
        let key = self.doc().plugin(place).map(|p| &p.key);
        let plug = self.spot_of(place).and_then(|spot| self.plugs.at(spot));
        match plug.filter(|p| Some(&p.plugin.key) == key) {
            Some(p) => match p.phase {
                Phase::Ready => PluginState::Ready,
                Phase::Loading | Phase::Reloading => PluginState::Loading,
                Phase::Stopped | Phase::Failed => PluginState::Stopped,
            },
            None if key.is_some_and(|key| self.has_plugin(key)) => PluginState::Loading,
            None => PluginState::Missing,
        }
    }

    /// The plugins of the song that sound, by the ticket each was loaded under: the ones
    /// whose state a save asks for.
    pub fn plugin_tickets(&self) -> Vec<(PluginPlace, u64)> {
        (self.plugs.list.iter())
            .filter(|p| p.phase == Phase::Ready && p.placed)
            .filter_map(|p| Some((self.place_of(p.spot)?, p.ticket)))
            .collect()
    }

    pub(super) fn slot_ref(place: PluginPlace) -> PluginSlotRef {
        match place {
            PluginPlace::Instrument(track) => PluginSlotRef::Instrument { track: track.0 },
            PluginPlace::Insert(strip, slot) => PluginSlotRef::Insert {
                insert: InsertRef {
                    strip: strip_ref(strip),
                    slot: slot as u8,
                },
            },
        }
    }

    pub(crate) fn slot_place(slot: PluginSlotRef) -> PluginPlace {
        match slot {
            PluginSlotRef::Instrument { track } => PluginPlace::Instrument(TrackId(track)),
            PluginSlotRef::Insert { insert } => {
                PluginPlace::Insert(strip_id(insert.strip), usize::from(insert.slot))
            }
        }
    }

    /// Every plugin of the song that has stopped and was not loaded again or removed since,
    /// in the order they stopped, with its name.
    pub fn stopped_plugins(&self) -> Vec<(PluginSlotRef, String)> {
        (self.plugs.stopped.iter())
            .filter_map(|ticket| {
                let plug = self.plugs.list.iter().find(|p| p.ticket == *ticket)?;
                let place = self.place_of(plug.spot)?;
                Some((Self::slot_ref(place), plug.plugin.name.to_string()))
            })
            .collect()
    }

    /// The plugin of the song that stopped last and was not loaded again or removed since,
    /// with its name.
    pub fn stopped_plugin(&self) -> Option<(PluginSlotRef, String)> {
        (self.plugs.stopped.iter().rev()).find_map(|ticket| {
            let plug = self.plugs.list.iter().find(|p| p.ticket == *ticket)?;
            let place = self.place_of(plug.spot)?;
            Some((Self::slot_ref(place), plug.plugin.name.to_string()))
        })
    }

    /// Whether the plugin in `slot` stopped, or did not load: 「もう一度読みこむ」 and 「外す」
    /// are for these.
    pub fn plugin_is_down(&self, slot: PluginSlotRef) -> bool {
        (self.spot_of(Self::slot_place(slot)))
            .and_then(|spot| self.plugs.at(spot))
            .is_some_and(|p| matches!(p.phase, Phase::Stopped | Phase::Failed))
    }

    /// 「もう一度読みこむ」: a stopped plugin goes into a new process with what was remembered
    /// of it; one that never loaded is loaded as the song has it.
    pub fn reload_plugin(&mut self, slot: PluginSlotRef, effects: &mut Vec<Effect>) {
        let Some(spot) = self.spot_of(Self::slot_place(slot)) else {
            return;
        };
        let sample_rate = self.plugs.rate;
        let Some(plug) = self.plugs.at_mut(spot) else {
            return;
        };
        match plug.phase {
            Phase::Stopped => {
                plug.phase = Phase::Reloading;
                plug.rate = sample_rate;
                let ticket = plug.ticket;
                effects.push(Effect::ReloadPlugin {
                    ticket,
                    sample_rate,
                });
            }
            Phase::Failed => {
                let plugin = plug.plugin.clone();
                self.drop_plug(spot, effects);
                // The seat sounds as the sine wave until now, and stays so when this PC does
                // not have the plugin any more.
                if self.want_plug(spot, &plugin, None, effects) == Want::Loading
                    && let Spot::Seat(seat) = spot
                    && self.trial_seat() != Some(seat)
                {
                    effects.push(Effect::Engine(EngineOp::Instrument {
                        seat,
                        instrument: InstrumentRef::Plugin(plugin),
                    }));
                }
            }
            Phase::Loading | Phase::Ready | Phase::Reloading => {}
        }
    }

    /// ▶ on a plugin's row: an instance of its own plays the phrase of `group` once it is
    /// loaded, with the sound the row has when it is the one tried now.
    pub(super) fn sample_plugin(
        &mut self,
        plugin: &Arc<PluginRef>,
        group: InstrumentGroup,
        effects: &mut Vec<Effect>,
    ) {
        let tried = (self.plugs.list.iter()).find(|p| {
            Self::is_trial_spot(p.spot) && p.phase == Phase::Ready && p.plugin.key == plugin.key
        });
        let from = tried.map(|p| p.ticket);
        self.plugs.sample_group = group;
        self.drop_plug(Spot::Sample, effects);
        self.want_plug(Spot::Sample, plugin, from, effects);
    }
}

#[cfg(test)]
mod output_tests;
#[cfg(test)]
pub(super) mod tests;
