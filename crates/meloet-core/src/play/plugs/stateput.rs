//! The whole state of a plugin of the song, read and put in by the AI link
//! (docs/architecture.md 24-14).
//!
//! A read asks the plugin and keeps its answer until the AI link takes it. A put goes to the
//! plugin first; only when the plugin has taken the state does the song get it, as one step
//! (the step of a visit to the plugin's window: what the history band already names). A
//! plugin that refuses the state gets the song's state back. One whose process stops while it
//! takes the state is loaded again with what was known of it before, and so are the other
//! plugins of that process, which stopped with it.
//!
//! Some plugins take a state in a while after they were given it and say the one they had
//! until then (UJAM Virtual Pianist: tens of milliseconds, whether its blocks run or not). So
//! a plugin that answers a put with the state the song has, or with the one it said right
//! before the put, is asked again for a while before that counts as "no change"
//! ([`LATE_US`]).

use std::collections::HashMap;
use std::sync::Arc;

use meloet_model::{Author, InstrumentRef, PluginChange, PluginPlace};

use super::{Phase, Want};
use crate::ai::{AiOutcome, AiPluginState, AiPutEnd, AiRefusal, AiState, AiStatePut};
use crate::feed::{EngineOp, Spot};
use crate::play::Play;
use crate::plugins::hosts::HostError;
use crate::state::{Effect, PluginAsk, StateAsk};

/// How long a state a plugin said for the AI link waits for it to take it.
const KEEP_US: u64 = 1_000_000;
/// How long a state asked for the AI link is waited for before it is asked again.
const ASK_AGAIN_US: u64 = 2_000_000;
/// How long after a put stopped a plugin's process its other plugins, told as stopped, are
/// loaded again too.
const REVIVE_US: u64 = 2_000_000;
/// How many ends of puts are kept for the AI link to learn.
const ENDS_KEPT: usize = 32;
/// How long a plugin that answered a put with the state the song has (or the one it had
/// before the put) is asked again before the put counts as no change.
const LATE_US: u64 = 2_000_000;
/// How long after such an answer the plugin is asked again.
const LATE_ASK_US: u64 = 50_000;

/// A state a plugin said (`None`: it could not), and when it came.
type Said = (Option<Arc<[u8]>>, u64);

#[derive(Debug, Default)]
pub(super) struct StatePuts {
    /// What plugins said for the AI link, by their tickets, and when it came.
    said: HashMap<u64, Said>,
    /// The plugins asked for their state for the AI link, and when.
    asked: Vec<(u64, u64)>,
    putting: Vec<Putting>,
    /// How puts ended, under the AI link's tickets, until the rules hand them on.
    ended: Vec<(u64, AiOutcome)>,
    /// How the last puts ended, under the AI link's tickets, the newest last.
    ends: Vec<(u64, AiStatePut)>,
    /// The key of the plugins that are loaded again when told as stopped, and until when.
    revive: Option<(Arc<str>, u64)>,
    /// Plugins a put stopped after an undo or a redo gave them another state, which their
    /// process never took: they are loaded anew with the song's state, not with what `Hosts`
    /// remembers.
    from_song: Vec<u64>,
}

impl StatePuts {
    /// A state is on its way into the plugin of this ticket.
    pub(super) fn putting_into(&self, ticket: u64) -> bool {
        self.putting.iter().any(|p| p.ticket == ticket)
    }
}

/// A state on its way into a plugin.
#[derive(Debug)]
struct Putting {
    ticket: u64,
    /// The AI link's ticket.
    asker: u64,
    /// `Plug::puts` when it was sent: a state put back after it (undo, redo) overtakes it.
    puts: u32,
    place: PluginPlace,
    given: Arc<[u8]>,
    before: Before,
    /// Since the plugin answered with the state the song has, or the one it had before.
    late: Option<Late>,
}

impl Putting {
    /// Whether `state` is what the plugin said it had right before the put.
    fn had(&self, state: &Arc<[u8]>) -> bool {
        matches!(&self.before, Before::Said(Some(before)) if before == state)
    }
}

/// The plugin's state right before a put, asked for with `StateAsk::Put` just ahead of it:
/// a plugin that has not taken the given state in says it, and it need not be the song's (a
/// lane moved a value, a plugin just loaded says the song's sound in other bytes).
#[derive(Debug)]
enum Before {
    /// The answer is on its way; it comes before the put's.
    Asked,
    /// `None`: the plugin could not say.
    Said(Option<Arc<[u8]>>),
    /// The put's answer came first (inputs held for a batch can be let go out of order): the
    /// read's answer is passed over when it comes, not taken as one asked again.
    Passed,
}

/// A put the plugin may not have taken in yet.
#[derive(Debug)]
struct Late {
    /// When the plugin is asked for its state again; `None` while that answer is on its way.
    ask_at: Option<u64>,
    until: u64,
    /// Another state than the song's, said once: the step is made of it when the plugin says
    /// it again, so not of a state half taken in.
    seen: Option<Arc<[u8]>>,
}

/// What a plugin made of a state put into it: with that state in the song, the same put
/// changes nothing.
#[derive(Debug, Clone)]
pub(in crate::play) struct PutMade {
    given: Arc<[u8]>,
    /// The plugin's state in the song since.
    made: Arc<[u8]>,
}

impl Play {
    /// The ticket of the plugin at `place`, when it is loaded and sounds.
    fn loaded_ticket(&self, place: PluginPlace) -> Result<u64, AiRefusal> {
        self.doc().plugin(place).ok_or(AiRefusal::NoSuchPlugin)?;
        (self.plugin_tickets().into_iter())
            .find(|(p, _)| *p == place)
            .map(|(_, ticket)| ticket)
            .ok_or_else(|| self.ai_not_loaded(place))
    }

    /// The AI link reads the whole state of the plugin at `place`: what the plugin said since
    /// it was asked, or the plugin is asked now.
    pub(crate) fn read_plugin_state(
        &mut self,
        place: PluginPlace,
        effects: &mut Vec<Effect>,
    ) -> Result<AiState, AiRefusal> {
        let ticket = self.loaded_ticket(place)?;
        let now = self.now_us;
        let state_puts = &mut self.plugs.state_puts;
        state_puts
            .said
            .retain(|_, (_, at)| now.saturating_sub(*at) <= KEEP_US);
        if let Some((state, _)) = state_puts.said.remove(&ticket) {
            let bytes = state.ok_or(AiRefusal::PluginNotLoaded)?;
            let plugin = self.doc().plugin(place).ok_or(AiRefusal::NoSuchPlugin)?;
            return Ok(AiState::Got(AiPluginState {
                plugin: plugin.clone(),
                bytes,
            }));
        }
        state_puts
            .asked
            .retain(|(_, at)| now.saturating_sub(*at) < ASK_AGAIN_US);
        if !state_puts.asked.iter().any(|(t, _)| *t == ticket) {
            state_puts.asked.push((ticket, now));
            effects.push(Effect::AskPlugin {
                ticket,
                ask: PluginAsk::State(StateAsk::Read),
            });
        }
        Ok(AiState::Waiting)
    }

    /// The plugin said its state for the AI link.
    pub(in crate::play) fn state_read_said(&mut self, ticket: u64, state: Option<Arc<[u8]>>) {
        let now = self.now_us;
        let state_puts = &mut self.plugs.state_puts;
        state_puts.asked.retain(|(t, _)| *t != ticket);
        state_puts
            .said
            .retain(|_, (_, at)| now.saturating_sub(*at) <= KEEP_US);
        state_puts.said.insert(ticket, (state, now));
    }

    /// The AI link puts a whole state into the plugin at `place`, under its ticket `asker`. The
    /// step comes when the plugin has taken it.
    pub(crate) fn put_plugin_state(
        &mut self,
        place: PluginPlace,
        state: Arc<[u8]>,
        asker: u64,
        effects: &mut Vec<Effect>,
    ) -> Result<(), AiRefusal> {
        self.ai_plugin_door(place)?;
        let ticket = self.loaded_ticket(place)?;
        if (self.plugs.state_puts.putting.iter()).any(|p| p.ticket == ticket) {
            return Err(AiRefusal::PluginBusy);
        }
        let plug = self.plugs.of(ticket).ok_or(AiRefusal::PluginNotLoaded)?;
        if state.is_empty() {
            return Err(AiRefusal::Cannot("the state is empty".into()));
        }
        let made_before = (plug.put_made.as_ref())
            .is_some_and(|put| put.given == state && put.made == plug.plugin.state);
        if plug.plugin.state == state || made_before {
            return Err(AiRefusal::Unchanged);
        }
        // As before the parameters panel changes a plugin: a drag is over, what the window
        // changed until now is a step of its own, and a plugin the song has "as it starts"
        // says what that is, for undo.
        self.cancel_plugin_drags(effects);
        self.want_base(ticket, effects);
        let visiting = self.end_visit(ticket, effects);
        let puts = self.plugs.of(ticket).map_or(0, |plug| plug.puts);
        self.plugs.state_puts.putting.push(Putting {
            ticket,
            asker,
            puts,
            place,
            given: state.clone(),
            before: Before::Asked,
            late: None,
        });
        effects.push(Effect::AskPlugin {
            ticket,
            ask: PluginAsk::State(StateAsk::Put(asker)),
        });
        effects.push(Effect::AskPlugin {
            ticket,
            ask: PluginAsk::PutState { state },
        });
        // A visit under way goes on from the state put in.
        if visiting {
            self.start_visit(ticket, effects);
        }
        Ok(())
    }

    /// The plugin took a state the AI link put into it, refused it, or its process is gone.
    pub(in crate::play) fn state_put_said(
        &mut self,
        ticket: u64,
        put: Result<Arc<[u8]>, HostError>,
        effects: &mut Vec<Effect>,
    ) {
        let putting = &mut self.plugs.state_puts.putting;
        let Some(at) = putting.iter().position(|p| p.ticket == ticket) else {
            return;
        };
        if matches!(putting[at].before, Before::Asked) {
            putting[at].before = Before::Passed;
        }
        if let Ok(now) = &put
            && self.put_waits(at, now)
        {
            return;
        }
        let going = self.plugs.state_puts.putting.remove(at);
        let end = match put {
            Ok(now) => self.put_state_taken(&going, now, effects),
            Err(HostError::Refused(why)) => {
                self.put_song_state_back(ticket, effects);
                AiPutEnd::Refused(why)
            }
            Err(HostError::Gone) => {
                let restored = (self.plugs.of(ticket)).is_some_and(|p| p.puts != going.puts);
                self.revive(ticket, restored, effects);
                AiPutEnd::Stopped
            }
            Err(other) => AiPutEnd::Failed(other.to_string()),
        };
        self.put_ended(&going, end);
    }

    /// The put ended: the AI link learns how.
    fn put_ended(&mut self, going: &Putting, end: AiPutEnd) {
        let outcome = match &end {
            AiPutEnd::Step(_) | AiPutEnd::Same => AiOutcome::Done(None),
            AiPutEnd::Refused(why) => AiOutcome::Failed(format!(
                "the plugin refused the state ({why}); it has the song's state again, and no \
                 step was made"
            )),
            AiPutEnd::Frozen(frozen) => AiOutcome::Failed(format!(
                "track {} ({}) is frozen; the plugin has the song's state again, and no step \
                 was made",
                frozen.track, frozen.name
            )),
            AiPutEnd::Stopped => AiOutcome::Failed(
                "the plugin's process stopped while it took the state (the state may be \
                 broken); it is loaded again with the state it had before the put (with the \
                 song's state when an undo or a redo came meanwhile), and no step was made"
                    .into(),
            ),
            AiPutEnd::Overtaken => AiOutcome::Failed(
                "an undo or a redo changed the plugin meanwhile, or it was loaded again with the \
                 song's state; no step was made"
                    .into(),
            ),
            AiPutEnd::Gone => AiOutcome::Failed(
                "the plugin was taken out of the song meanwhile; no step was made".into(),
            ),
            AiPutEnd::Failed(why) => AiOutcome::Failed(format!(
                "the plugin could not take the state ({why}); no step was made"
            )),
        };
        self.plugs.state_puts.ended.push((going.asker, outcome));
        let undo_count = self.undo_count();
        let ends = &mut self.plugs.state_puts.ends;
        if ends.len() == ENDS_KEPT {
            ends.remove(0);
        }
        ends.push((going.asker, AiStatePut { end, undo_count }));
    }

    /// Whether the answer `now` to the put at `at` of `putting` is waited over: the plugin
    /// says the state the song has or the one it had right before the put, which it also says
    /// while it has not taken the given one in yet; or, after that, it says another one for
    /// the first time.
    fn put_waits(&mut self, at: usize, now: &Arc<[u8]>) -> bool {
        let now_us = self.now_us;
        let going = &self.plugs.state_puts.putting[at];
        let Some(plug) = (self.plugs.of(going.ticket)).filter(|p| p.puts == going.puts) else {
            return false;
        };
        if going.given == *now {
            return false;
        }
        let old = plug.plugin.state == *now
            || (plug.plugin.state.is_empty() && plug.base.as_ref() == Some(now))
            || going.had(now);
        let going = &mut self.plugs.state_puts.putting[at];
        if going.late.is_none() && !old {
            return false;
        }
        let late = going.late.get_or_insert(Late {
            ask_at: None,
            until: now_us + LATE_US,
            seen: None,
        });
        if now_us >= late.until || (!old && late.seen.as_ref() == Some(now)) {
            return false;
        }
        late.seen = (!old).then(|| now.clone());
        late.ask_at = Some(now_us + LATE_ASK_US);
        true
    }

    /// How the put ends when its plugin is not the one the state went into any more.
    fn put_overtaken(&self, going: &Putting) -> Option<AiPutEnd> {
        match self.plugs.of(going.ticket) {
            // Loaded anew meanwhile (another sample rate), with the song's state; or taken out.
            None => Some(match self.doc().plugin(going.place) {
                Some(_) => AiPutEnd::Overtaken,
                None => AiPutEnd::Gone,
            }),
            Some(plug) if plug.puts != going.puts => Some(AiPutEnd::Overtaken),
            Some(_) => None,
        }
    }

    /// After every input: a plugin whose answer to a put is waited over is asked for its
    /// state again when it is time. A put whose plugin was given another state or is gone
    /// meanwhile ends.
    pub fn sync_state_puts(&mut self, effects: &mut Vec<Effect>) {
        let now_us = self.now_us;
        let mut at = 0;
        while let Some(going) = self.plugs.state_puts.putting.get(at) {
            match self.put_overtaken(going).filter(|_| going.late.is_some()) {
                Some(end) => {
                    let going = self.plugs.state_puts.putting.remove(at);
                    self.put_ended(&going, end);
                }
                None => at += 1,
            }
        }
        for going in &mut self.plugs.state_puts.putting {
            if let Some(late) = &mut going.late
                && late.ask_at.is_some_and(|at| at <= now_us)
            {
                late.ask_at = None;
                effects.push(Effect::AskPlugin {
                    ticket: going.ticket,
                    ask: PluginAsk::State(StateAsk::Put(going.asker)),
                });
            }
        }
    }

    /// When a plugin is next asked again for its state after a put.
    pub(in crate::play) fn puts_wake_us(&self) -> Option<u64> {
        (self.plugs.state_puts.putting.iter())
            .filter_map(|going| going.late.as_ref()?.ask_at)
            .min()
    }

    /// The plugin said its state for the put of `asker`, right before it or again after it,
    /// or could not.
    pub(in crate::play) fn put_state_said_again(
        &mut self,
        ticket: u64,
        asker: u64,
        state: Option<Arc<[u8]>>,
        effects: &mut Vec<Effect>,
    ) {
        let putting = &mut self.plugs.state_puts.putting;
        let going = (putting.iter_mut()).find(|p| (p.ticket, p.asker) == (ticket, asker));
        if let Some(going) = going.filter(|p| !matches!(p.before, Before::Said(_))) {
            going.before = match going.before {
                Before::Asked => Before::Said(state),
                _ => Before::Said(None),
            };
            return;
        }
        let waited = (self.plugs.state_puts.putting.iter()).any(|p| {
            (p.ticket, p.asker) == (ticket, asker)
                && p.late.as_ref().is_some_and(|late| late.ask_at.is_none())
        });
        if waited {
            self.state_put_said(ticket, state.ok_or(HostError::Gone), effects);
        }
    }

    /// How the AI link's put of `asker` ended, or `Waiting` while the plugin takes it.
    pub(crate) fn state_put_end(&self, asker: u64) -> Result<AiState, AiRefusal> {
        let state_puts = &self.plugs.state_puts;
        if state_puts.putting.iter().any(|p| p.asker == asker) {
            return Ok(AiState::Waiting);
        }
        (state_puts.ends.iter())
            .find(|(t, _)| *t == asker)
            .map(|(_, put)| AiState::Put(put.clone()))
            .ok_or_else(|| AiRefusal::Cannot("that put of a state is not known any more".into()))
    }

    /// The step of a state the plugin took: what the plugin says its state is since, as for
    /// every step of a plugin. A plugin that passed over what it was given says the state it
    /// had, which is no step, also when that is not the song's.
    fn put_state_taken(
        &mut self,
        going: &Putting,
        now: Arc<[u8]>,
        effects: &mut Vec<Effect>,
    ) -> AiPutEnd {
        let ticket = going.ticket;
        if let Some(end) = self.put_overtaken(going) {
            return end;
        }
        let Some(plug) = self.plugs.of(ticket) else {
            return AiPutEnd::Gone;
        };
        let spot = plug.spot;
        let same = plug.plugin.state == now
            || (plug.plugin.state.is_empty() && plug.base.as_ref() == Some(&now));
        let kept = going.had(&now) && going.given != now;
        let edit = match kept {
            true => None,
            false => self.plugin_state_edit(ticket, now.clone(), PluginChange::Window),
        };
        let end = match edit {
            Some(edit) => {
                if self.refuses(&edit) {
                    self.put_song_state_back(ticket, effects);
                    return match self.frozen_refusal() {
                        Some(track) => AiPutEnd::Frozen(self.ai_frozen(track)),
                        None => AiPutEnd::Overtaken,
                    };
                }
                if let Some(place) = self.place_of(spot)
                    && let Some(now) = edit.doc.plugin(place).cloned()
                    && let Some(plug) = self.plugs.of_mut(ticket)
                {
                    plug.plugin = now;
                }
                // A visit that began while the plugin still said its old state goes on from
                // the one it took.
                if going.late.is_some() {
                    self.visit_goes_on_from(ticket, &now);
                }
                match self.by(Author::Ai, |play| play.apply_own(edit, effects)) {
                    true => {
                        let now = self.undo_count();
                        AiPutEnd::Step(self.history_rows(now, now).pop().map(Box::new))
                    }
                    false => AiPutEnd::Same,
                }
            }
            None if same || kept => AiPutEnd::Same,
            None => {
                self.put_song_state_back(ticket, effects);
                return AiPutEnd::Gone;
            }
        };
        // Only of a step: a plugin that still says the song's state may be later than
        // meloet waits, and the same put again is how that is found.
        if let (AiPutEnd::Step(_), Some(plug)) = (&end, self.plugs.of_mut(ticket)) {
            plug.put_made = Some(PutMade {
                given: going.given.clone(),
                made: plug.plugin.state.clone(),
            });
        }
        // Its parameters may all have other values now.
        self.table_stale(ticket);
        self.lanes_anew(spot, effects);
        end
    }

    /// The plugin gets the song's state again: it may have taken part of one it refused, or
    /// it holds a change the song did not take.
    pub(in crate::play) fn put_song_state_back(&mut self, ticket: u64, effects: &mut Vec<Effect>) {
        let Some(plug) = self
            .plugs
            .of_mut(ticket)
            .filter(|p| p.phase == Phase::Ready)
        else {
            return;
        };
        let state = match plug.plugin.state.is_empty() {
            true => plug.base.clone(),
            false => Some(plug.plugin.state.clone()),
        };
        let Some(state) = state else {
            // What it started with is not known: it starts anew.
            let spot = plug.spot;
            self.load_from_song(spot, effects);
            return;
        };
        plug.puts += 1;
        let spot = plug.spot;
        effects.push(Effect::SetPluginState { ticket, state });
        self.table_stale(ticket);
        self.visit_overtaken(ticket, effects);
        self.lanes_anew(spot, effects);
    }

    /// The process of the plugin stopped while it took a state, or before: it is loaded
    /// again, and so are the plugins of the song with its key that are told as stopped soon
    /// after (they shared its process), with what was known of them (`Hosts` keeps the state
    /// from before). `from_song`: an undo or a redo gave it another state meanwhile.
    fn revive(&mut self, ticket: u64, from_song: bool, effects: &mut Vec<Effect>) {
        let Some(plug) = self.plugs.of(ticket) else {
            return;
        };
        let (key, spot) = (plug.plugin.key.clone(), plug.spot);
        if from_song {
            self.plugs.state_puts.from_song.push(ticket);
        }
        self.plugs.state_puts.revive = Some((key, self.now_us + REVIVE_US));
        self.reload_at(spot, effects);
    }

    /// A plugin of the song was told as stopped.
    pub(super) fn revive_stopped(&mut self, ticket: u64, effects: &mut Vec<Effect>) {
        let Some((key, until)) = &self.plugs.state_puts.revive else {
            return;
        };
        if self.now_us > *until {
            self.plugs.state_puts.revive = None;
            return;
        }
        let spot = (self.plugs.of(ticket))
            .filter(|p| p.phase == Phase::Stopped && p.plugin.key == *key)
            .map(|p| p.spot);
        if let Some(spot) = spot {
            self.reload_at(spot, effects);
        }
    }

    /// The stopped plugin at `spot` goes into a new process.
    fn reload_at(&mut self, spot: Spot, effects: &mut Vec<Effect>) {
        let Some(plug) = (self.plugs.at_mut(spot)).filter(|p| p.phase == Phase::Stopped) else {
            return;
        };
        let ticket = plug.ticket;
        let from_song = &mut self.plugs.state_puts.from_song;
        if let Some(at) = from_song.iter().position(|t| *t == ticket) {
            from_song.remove(at);
            self.load_from_song(spot, effects);
            return;
        }
        let sample_rate = self.plugs.rate;
        if let Some(plug) = self.plugs.at_mut(spot) {
            plug.phase = Phase::Reloading;
            plug.rate = sample_rate;
        }
        effects.push(Effect::ReloadPlugin {
            ticket,
            sample_rate,
        });
    }

    /// The plugin at `spot` is let go of and loaded anew with the state the song has.
    fn load_from_song(&mut self, spot: Spot, effects: &mut Vec<Effect>) {
        let plugin = (self.place_of(spot)).and_then(|place| self.doc().plugin(place).cloned());
        let Some(plugin) = plugin else {
            return;
        };
        self.drop_plug(spot, effects);
        if self.want_plug(spot, &plugin, None, effects) == Want::Loading
            && let Spot::Seat(seat) = spot
            && self.trial_seat() != Some(seat)
        {
            // Silent until it is loaded.
            effects.push(Effect::Engine(EngineOp::Instrument {
                seat,
                instrument: InstrumentRef::Plugin(plugin),
            }));
        }
    }

    /// How the puts of the AI link ended since this was last asked, under its tickets.
    pub(crate) fn take_puts_ended(&mut self) -> Vec<(u64, AiOutcome)> {
        std::mem::take(&mut self.plugs.state_puts.ended)
    }
}

#[cfg(test)]
mod tests;
