//! The shelf of instruments: trying one out with the keys before it is in the song, adding a
//! track with it, and giving a track another one.

use std::path::Path;
use std::sync::Arc;

use meloet_model::effects::EffectKind as ModelEffect;
use meloet_model::mixer::moved_slot;
use meloet_model::{INSERT_SLOTS, Insert, InstrumentRef, PluginRef, StripId, TrackId, edit};
use meloet_protocol::{
    EffectKind, EffectRef, InsertRef, InstrumentKind, LibraryView, SamplePlaying, ShelfMode,
    ShelfView, SoundRef, SoundSampleView, StatusMessage,
};

use super::mixer::{effect_name, strip_id, strip_ref};
use crate::convert::{effect_kind, model_effect};

use super::Play;
use super::plugs::Want;
use super::seats::{AUDITION_SEAT, MAX_TRACKS};
use super::sounds::{SAMPLE_US, Sample, SampleWaiting};
use crate::added::{effect_ref, missing, sound_name, sound_ref};
use crate::feed::{EngineOp, Spot};
use crate::instruments;
use crate::state::Effect;

/// What Enter does in the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    NewTrack,
    Replace(TrackId),
    /// The shelf lists the effects; Enter puts the chosen one into this empty slot.
    InsertEffect(StripId, usize),
    /// The shelf lists the effects; Enter puts the chosen one in place of what this slot
    /// holds.
    ReplaceEffect(StripId, usize),
}

impl Mode {
    /// The shelf lists the effects, not the instruments.
    fn lists_effects(self) -> bool {
        matches!(self, Mode::InsertEffect(..) | Mode::ReplaceEffect(..))
    }
}

/// The chosen row of the shelf's effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Chosen {
    Builtin(ModelEffect),
    Plugin(Arc<PluginRef>),
}

#[derive(Debug, Default)]
pub(super) struct Shelf {
    pub(super) mode: Mode,
    /// The row that is auditioned. `NewTrack`: it is on the audition seat. `Replace`: it is
    /// on the track's seat, with the track's own instrument set aside.
    pub(super) trial: Option<InstrumentRef>,
    /// The row auditioned before this one, while the shelf is open: its samples stay in
    /// memory, so that going back to it sounds at once.
    pub(super) before: Option<InstrumentRef>,
    pub(super) sample: Option<Sample>,
    pub(super) sample_waiting: Option<SampleWaiting>,
    /// `InsertEffect` and `ReplaceEffect`: the chosen row.
    pub(super) effect: Option<Chosen>,
    /// The plugin selected last did not load.
    pub(super) unreadable: Option<SoundRef>,
    /// The favorite with settings chosen last, and its plugin as it was tried or chosen.
    pub(super) favorite: Option<(u32, Arc<PluginRef>)>,
}

fn builtin(instrument: &InstrumentRef) -> Option<InstrumentKind> {
    match instrument {
        InstrumentRef::Builtin(b) => Some(instruments::kind_of(*b)),
        InstrumentRef::Plugin(_)
        | InstrumentRef::Sf2(_)
        | InstrumentRef::Sampler(_)
        | InstrumentRef::Sfz(_)
        | InstrumentRef::Outside(_) => None,
    }
}

fn builtin_sound(instrument: InstrumentKind) -> SoundRef {
    SoundRef::Builtin { instrument }
}

/// What a slot holds, as the shelf names its rows.
fn held_ref(insert: &Insert) -> EffectRef {
    match (insert.kind(), insert.plugin_ref()) {
        (Some(kind), _) => effect_ref(effect_kind(kind)),
        (None, Some(plugin)) => EffectRef::Plugin {
            key: plugin.key.to_string(),
        },
        (None, None) => unreachable!("an insert is an effect of meloet or a plugin"),
    }
}

impl Play {
    /// While the shelf auditions, the keys sound with the row and nothing is recorded.
    pub fn auditioning(&self) -> bool {
        self.shelf.trial.is_some()
    }

    /// The seat the keys play while the shelf auditions.
    pub(super) fn audition_seat(&self) -> Option<usize> {
        self.shelf.trial.as_ref()?;
        match self.shelf.mode {
            Mode::NewTrack => Some(AUDITION_SEAT),
            Mode::Replace(track) => self.seats.of(track),
            Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => None,
        }
    }

    /// Where in the engine the row that is auditioned is.
    pub(super) fn trial_spot(&self) -> Option<Spot> {
        self.shelf.trial.as_ref()?;
        match self.shelf.mode {
            Mode::NewTrack => Some(Spot::Seat(AUDITION_SEAT)),
            Mode::Replace(track) => self.seats.of(track).map(Spot::Trial),
            Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => None,
        }
    }

    /// The row that is auditioned is still being read: the keys do not sound with it yet.
    fn trial_loading(&self) -> bool {
        match (&self.shelf.trial, self.trial_spot()) {
            (Some(trial), Some(spot)) => !self.sounds_now(trial, spot),
            _ => false,
        }
    }

    /// `OpenShelf`. Returns whether the shelf is to be shown. While counting in or recording
    /// only for an effect: instruments are not tried then.
    pub fn open_shelf(&mut self, mode: ShelfMode, effects: &mut Vec<Effect>) -> bool {
        let for_effect = matches!(
            mode,
            ShelfMode::InsertEffect { .. } | ShelfMode::ReplaceEffect { .. }
        );
        if self.busy() && !for_effect {
            return false;
        }
        let mode = match mode {
            ShelfMode::NewTrack => Mode::NewTrack,
            ShelfMode::Replace { track } if self.doc().track(TrackId(track)).is_some() => {
                Mode::Replace(TrackId(track))
            }
            ShelfMode::Replace { .. } => return false,
            ShelfMode::InsertEffect { strip, slot } => {
                let (strip, slot) = (strip_id(strip), usize::from(slot));
                if !self.slot_is_empty(strip, slot) {
                    return false;
                }
                Mode::InsertEffect(strip, slot)
            }
            ShelfMode::ReplaceEffect { strip, slot } => {
                let (strip, slot) = (strip_id(strip), usize::from(slot));
                if self.doc().insert(strip, slot).is_none() {
                    return false;
                }
                Mode::ReplaceEffect(strip, slot)
            }
        };
        self.end_audition(effects);
        self.shelf.mode = mode;
        self.shelf.effect = None;
        self.shelf.unreadable = None;
        self.shelf.favorite = None;
        true
    }

    fn slot_is_empty(&self, strip: StripId, slot: usize) -> bool {
        slot < INSERT_SLOTS
            && (self.doc().channel(strip)).is_some_and(|c| c.inserts[slot].is_none())
    }

    /// `ShelfSelectEffect`: only while the shelf lists the effects.
    pub fn shelf_select_effect(&mut self, effect: Option<EffectKind>) {
        if self.shelf.mode.lists_effects() {
            self.shelf.effect = effect.map(|kind| Chosen::Builtin(model_effect(kind)));
            self.shelf.favorite = None;
        }
    }

    /// `ShelfChooseEffect` with a plugin, as the shelf has it.
    pub fn shelf_choose_plugin(&mut self, plugin: Option<Arc<PluginRef>>) {
        if self.shelf.mode.lists_effects() {
            self.shelf.effect = plugin.map(Chosen::Plugin);
            self.shelf.favorite = None;
        }
    }

    /// `ShelfSelect`: the keys sound with `instrument` from now on.
    pub fn shelf_select(&mut self, instrument: Option<InstrumentKind>, effects: &mut Vec<Effect>) {
        let instrument = instrument
            .map(instruments::builtin_of)
            .filter(|b| self.sounds.available().contains(b))
            .map(InstrumentRef::Builtin);
        self.shelf_select_sound(instrument, effects);
    }

    /// `ShelfSelectSound`: the keys sound with `instrument`, a sound the shelf has, from now
    /// on; a plugin once it is loaded.
    pub fn shelf_select_sound(
        &mut self,
        instrument: Option<InstrumentRef>,
        effects: &mut Vec<Effect>,
    ) {
        if self.busy() || self.shelf.mode.lists_effects() {
            return;
        }
        self.shelf.favorite = None;
        let Some(instrument) = instrument else {
            self.end_audition(effects);
            return;
        };
        self.shelf.unreadable = None;
        if self.shelf.trial.as_ref() == Some(&instrument) {
            return;
        }
        match self.shelf.mode {
            Mode::NewTrack => self.seat_instrument(AUDITION_SEAT, &instrument, effects),
            Mode::Replace(track) => {
                let Some(seat) = self.seats.of(track) else {
                    return;
                };
                match &instrument {
                    InstrumentRef::Plugin(p) => {
                        match self.want_plug(Spot::Trial(seat), p, None, effects) {
                            Want::Kept => {}
                            Want::Loading => {
                                effects.push(Effect::Engine(EngineOp::TryInstrument {
                                    seat,
                                    instrument: instrument.clone(),
                                }))
                            }
                            Want::Missing => return,
                        }
                    }
                    other => {
                        self.drop_plug(Spot::Trial(seat), effects);
                        effects.push(Effect::Engine(EngineOp::TryInstrument {
                            seat,
                            instrument: other.clone(),
                        }));
                    }
                }
            }
            Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => return,
        }
        if let Some(before) = self.shelf.trial.replace(instrument) {
            self.shelf.before = Some(before);
        }
        self.sync_target(effects);
    }

    /// `ShelfConfirm`. Returns the notice to show.
    pub fn shelf_confirm(&mut self, effects: &mut Vec<Effect>) -> Option<StatusMessage> {
        if let Mode::InsertEffect(strip, slot) | Mode::ReplaceEffect(strip, slot) = self.shelf.mode
        {
            let chosen = self.shelf.effect.clone()?;
            let replaces = matches!(self.shelf.mode, Mode::ReplaceEffect(..));
            let lanes = self.lane_count();
            let went_in = match &chosen {
                _ if replaces => self.replace_effect(strip, slot, &chosen, effects),
                Chosen::Builtin(kind) => self.add_effect(strip, slot, *kind, effects),
                Chosen::Plugin(plugin) => {
                    self.add_plugin_effect(strip, slot, plugin.clone(), effects)
                }
            };
            if !went_in {
                return None;
            }
            self.shelf.mode = Mode::NewTrack;
            self.shelf.effect = None;
            let insert = InsertRef {
                strip: strip_ref(strip),
                slot: slot as u8,
            };
            let effect = effect_name(self.doc().insert(strip, slot)?);
            return Some(if replaces {
                StatusMessage::InsertReplaced {
                    insert,
                    effect,
                    lanes_removed: lanes.saturating_sub(self.lane_count()),
                }
            } else {
                StatusMessage::EffectInserted { insert, effect }
            });
        }
        // A plugin that is still being read may yet not load: no track is made for it.
        if self.busy() || self.trial_loading() && self.trial_is_plugin() {
            return None;
        }
        let instrument = self.shelf.trial.clone()?;
        match self.shelf.mode {
            Mode::NewTrack => {
                if self.doc().tracks.len() >= MAX_TRACKS {
                    return Some(StatusMessage::TooManyTracks);
                }
                let below = self.song.session.play_target;
                let (e, id) =
                    edit::add_track(self.doc(), below, instrument.clone(), self.names).ok()?;
                if self.refuses(&e) {
                    return None;
                }
                let seat = self.seats.take(id, instrument)?;
                self.shelf.trial = None;
                self.song.session.play_target = Some(id);
                self.move_plug(Spot::Seat(AUDITION_SEAT), Spot::Seat(seat), effects);
                let _made = self.apply(e, effects);
                self.ask_confirm_state(id, effects);
                self.selected_track_changed(below);
                // The instrument that was auditioned becomes the track's, as it sounds. After
                // the step, which gives the still empty seat its fader and sends at once: the
                // sound then does not change as the instrument moves.
                effects.push(Effect::Engine(EngineOp::MoveInstrument {
                    from: AUDITION_SEAT,
                    to: seat,
                }));
                self.sync_target(effects);
                Some(StatusMessage::TrackAdded {
                    track: self.track_ref(id)?,
                })
            }
            Mode::Replace(track) => {
                let Ok(e) = edit::set_instrument(self.doc(), track, instrument.clone()) else {
                    self.end_audition(effects);
                    return None;
                };
                // Before the seat and the engine take what was tried for the track's own.
                if self.refuses(&e) {
                    self.end_audition(effects);
                    return None;
                }
                self.shelf.trial = None;
                if let Some(seat) = self.seats.of(track) {
                    self.seats.set_instrument(seat, instrument.clone());
                    effects.push(Effect::Engine(EngineOp::EndTrial { seat, keep: true }));
                    // What was tried is the seat's own now; the engine hands back what was.
                    self.drop_plug(Spot::Seat(seat), effects);
                    self.move_plug(Spot::Trial(seat), Spot::Seat(seat), effects);
                }
                let lanes = self.lane_count();
                let _made = self.apply(e, effects);
                self.ask_confirm_state(track, effects);
                let lanes_removed = lanes.saturating_sub(self.lane_count());
                let track = self.track_ref(track)?;
                Some(match builtin(&instrument) {
                    Some(instrument) => StatusMessage::InstrumentReplaced {
                        track,
                        instrument,
                        lanes_removed,
                    },
                    None => StatusMessage::InstrumentReplacedSound {
                        track,
                        sound: sound_name(&instrument),
                        lanes_removed,
                    },
                })
            }
            Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => None,
        }
    }

    fn trial_is_plugin(&self) -> bool {
        matches!(self.shelf.trial, Some(InstrumentRef::Plugin(_)))
    }

    /// `ShelfCancel`: the keys sound on the selected track again, and a track that was tried
    /// with another instrument has its own back. Returns whether a row was auditioned.
    pub fn end_audition(&mut self, effects: &mut Vec<Effect>) -> bool {
        let seat = self.audition_seat();
        let Some(tried) = self.shelf.trial.take() else {
            return false;
        };
        let plugin_tried = matches!(tried, InstrumentRef::Plugin(_));
        self.shelf.before = Some(tried);
        self.sync_target(effects);
        match (self.shelf.mode, seat) {
            (Mode::NewTrack, _) => self.clear_seat(AUDITION_SEAT, effects),
            (Mode::Replace(_), Some(seat)) => {
                self.drop_plug(Spot::Trial(seat), effects);
                effects.push(Effect::Engine(EngineOp::EndTrial { seat, keep: false }));
                match self.seats.instrument(seat) {
                    // Its samples may have come while the plugin was tried.
                    Some(own) if plugin_tried && !matches!(own, InstrumentRef::Plugin(_)) => {
                        effects.push(Effect::Engine(EngineOp::Instrument {
                            seat,
                            instrument: own.clone(),
                        }));
                    }
                    _ => self.place_waiting(seat, effects),
                }
            }
            (Mode::Replace(_), None)
            | (Mode::InsertEffect(..), _)
            | (Mode::ReplaceEffect(..), _) => {}
        }
        true
    }

    /// `ShelfCancel` also puts away the notice of a row that could not be loaded.
    pub fn forget_unreadable(&mut self) {
        self.shelf.unreadable = None;
    }

    /// The shelf is not open (any more). A drum pattern of the piano roll plays on.
    pub fn shelf_closed(&mut self, effects: &mut Vec<Effect>) {
        self.end_audition(effects);
        if !self.plays_pattern() {
            self.stop_sample(effects);
        }
        self.shelf.before = None;
        self.shelf.mode = Mode::NewTrack;
        self.shelf.effect = None;
        self.shelf.unreadable = None;
        self.shelf.favorite = None;
    }

    /// The `Doc` changed under the shelf: a trial on a track that is gone, or whose own
    /// instrument is another one now (undo), ends; "入れかえる" of a track that is gone
    /// becomes "新しいトラック".
    pub(super) fn end_stale_audition(&mut self, effects: &mut Vec<Effect>) {
        let stale = match self.shelf.mode {
            Mode::InsertEffect(strip, slot) => !self.slot_is_empty(strip, slot),
            Mode::ReplaceEffect(strip, slot) => self.doc().insert(strip, slot).is_none(),
            Mode::NewTrack | Mode::Replace(_) => false,
        };
        if stale {
            self.shelf.mode = Mode::NewTrack;
            self.shelf.effect = None;
        }
        let Mode::Replace(track) = self.shelf.mode else {
            return;
        };
        let own = self
            .seats
            .of(track)
            .and_then(|seat| self.seats.instrument(seat));
        let there = self.doc().track(track);
        if there.map(|t| &t.instrument) != own {
            self.end_audition(effects);
        }
        if self.doc().track(track).is_none() {
            self.shelf.mode = Mode::NewTrack;
        }
    }

    /// An insert moved inside its strip: the slot the shelf is open for stays the same one.
    pub(super) fn shelf_follows(&mut self, strip: StripId, from: usize, to: usize) {
        match &mut self.shelf.mode {
            Mode::InsertEffect(s, slot) | Mode::ReplaceEffect(s, slot) if *s == strip => {
                *slot = moved_slot(*slot, from, to);
            }
            _ => {}
        }
    }

    /// `favorites`: the starred instruments of meloet, a setting. `stars`: the other starred
    /// sounds, and the starred effects. `library`: what the shelf has of SF2 files and
    /// plugins; `home`: the home folder, shown as "~". `material`: the material chosen.
    pub fn shelf_view(
        &self,
        favorites: Vec<InstrumentKind>,
        stars: (Vec<SoundRef>, Vec<EffectRef>),
        library: &LibraryView,
        home: Option<&Path>,
        material: Option<meloet_protocol::MaterialPickView>,
    ) -> ShelfView {
        let current = match self.shelf.mode {
            Mode::NewTrack | Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => None,
            Mode::Replace(track) => self.doc().track(track).map(|t| &t.instrument),
        };
        let current_effect = match self.shelf.mode {
            Mode::ReplaceEffect(strip, slot) => self.doc().insert(strip, slot).map(held_ref),
            _ => None,
        };
        let trial = self.shelf.trial.as_ref();
        let loading = trial.filter(|_| self.trial_loading());
        let sound = self.shelf.sample.as_ref().filter(|s| s.pattern.is_none());
        let playing = sound.map(|s| SoundSampleView {
            sound: sound_ref(&s.instrument),
            playing: Some(SamplePlaying {
                started_us: s.started_us,
                length_us: SAMPLE_US,
            }),
        });
        let waiting = self.shelf.sample_waiting.as_ref();
        let waiting = waiting
            .filter(|w| w.pattern.is_none())
            .map(|w| SoundSampleView {
                sound: sound_ref(&w.instrument),
                playing: None,
            });
        let chosen_effect = self.shelf.effect.as_ref().map(|chosen| match chosen {
            Chosen::Builtin(kind) => effect_ref(effect_kind(*kind)),
            Chosen::Plugin(p) => EffectRef::Plugin {
                key: p.key.to_string(),
            },
        });
        let (starred_sounds, favorite_effects) = stars;
        ShelfView {
            selected_sound: trial.map(sound_ref),
            current_sound: current.map(sound_ref),
            loading_sound: loading.map(sound_ref),
            sound_sample: playing.or(waiting),
            chosen_effect,
            current_effect,
            unreadable: self.shelf.unreadable.clone(),
            favorite_sounds: (favorites.iter().copied().map(builtin_sound))
                .chain(starred_sounds)
                .collect(),
            favorite_effects,
            missing: missing(self.doc(), library, home),
            not_yet: (self.sounds.not_yet().into_iter())
                .map(instruments::kind_of)
                .collect(),
            mode: match self.shelf.mode {
                Mode::NewTrack => ShelfMode::NewTrack,
                Mode::Replace(track) => ShelfMode::Replace { track: track.0 },
                Mode::InsertEffect(strip, slot) => ShelfMode::InsertEffect {
                    strip: strip_ref(strip),
                    slot: slot as u8,
                },
                Mode::ReplaceEffect(strip, slot) => ShelfMode::ReplaceEffect {
                    strip: strip_ref(strip),
                    slot: slot as u8,
                },
            },
            available: (self.sounds.shelf_rows().into_iter())
                .map(instruments::kind_of)
                .collect(),
            picked_favorite: self.picked_favorite(),
            material,
            samplers: self.samplers_view(),
            unadd: Default::default(),
        }
    }

    /// The status line while a row is auditioned.
    pub fn audition_status(&self) -> Option<StatusMessage> {
        let trial = self.shelf.trial.as_ref()?;
        if let (InstrumentRef::Plugin(p), true) = (trial, self.trial_loading()) {
            return Some(StatusMessage::PluginLoading {
                name: p.name.to_string(),
            });
        }
        Some(match self.shelf.mode {
            Mode::NewTrack => match builtin(trial) {
                Some(instrument) => StatusMessage::AuditionNewTrack { instrument },
                None => StatusMessage::AuditionNewTrackSound {
                    sound: sound_name(trial),
                },
            },
            Mode::Replace(track) => {
                let current = &self.doc().track(track)?.instrument;
                let track = self.track_ref(track)?;
                match (builtin(trial), builtin(current)) {
                    (Some(instrument), Some(current)) => StatusMessage::AuditionReplace {
                        instrument,
                        track,
                        current,
                    },
                    _ => StatusMessage::AuditionReplaceSound {
                        sound: sound_name(trial),
                        track,
                        current: sound_name(current),
                    },
                }
            }
            Mode::InsertEffect(..) | Mode::ReplaceEffect(..) => return None,
        })
    }
}

#[cfg(test)]
mod tests;
