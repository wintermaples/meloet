//! Keyboard knobs: tying and untying them, the ties as the screen names them,
//! and what a knob at a value asks for. The rest time and the learning are the model's
//! (`state/ties.rs`); the MIDI side is `service/ties.rs`.

use meloet_model::ties::{self, KnobTarget, KnobTie};
use meloet_model::{
    Doc, EditError, Gain, InstrumentRef, Pan, PluginPlace, SoundKnob, StripId, TrackId,
};
use meloet_protocol::{
    Command, EffectsCommand, InsertRef, KnobTarget as KnobTargetView, KnobTieName, KnobTieView,
    LaneName, MixerCommand, StripName, TrackRef,
};

use super::Play;
use super::automation::LetGo;
use super::mixer::knob_view;
use super::mixer::{strip_id, strip_ref};
use crate::convert::effect_kind;
use crate::instruments::kind_of;
use crate::state::{Effect, PluginAsk};

/// What a knob at a value asks for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum KnobMove {
    /// The command of a drag at that value; `commit` is the caller's.
    Command(Command),
    /// A parameter of a plugin, 0.0..=1.0.
    Plugin {
        place: PluginPlace,
        param: u32,
        value: f64,
    },
}

use super::mixer::{bus_of, send_bus};

/// The target as the screen names it.
pub(crate) fn target_view(target: KnobTarget) -> KnobTargetView {
    match target {
        KnobTarget::Gain(strip) => KnobTargetView::Gain {
            strip: strip_ref(strip),
        },
        KnobTarget::Pan(strip) => KnobTargetView::Pan {
            strip: strip_ref(strip),
        },
        KnobTarget::Send(track, bus) => KnobTargetView::Send {
            track: track.0,
            bus: send_bus(bus),
        },
        KnobTarget::Insert {
            strip,
            insert,
            param,
        } => KnobTargetView::Insert {
            strip: strip_ref(strip),
            insert: insert.0,
            param,
        },
        KnobTarget::Instrument { track, param } => KnobTargetView::Instrument {
            track: track.0,
            param,
        },
    }
}

/// The target the screen names.
pub(crate) fn target_of(target: KnobTargetView) -> KnobTarget {
    match target {
        KnobTargetView::Gain { strip } => KnobTarget::Gain(strip_id(strip)),
        KnobTargetView::Pan { strip } => KnobTarget::Pan(strip_id(strip)),
        KnobTargetView::Send { track, bus } => KnobTarget::Send(TrackId(track), bus_of(bus)),
        KnobTargetView::Insert {
            strip,
            insert,
            param,
        } => KnobTarget::Insert {
            strip: strip_id(strip),
            insert: meloet_model::InsertId(insert),
            param,
        },
        KnobTargetView::Instrument { track, param } => KnobTarget::Instrument {
            track: TrackId(track),
            param,
        },
    }
}

fn track_ref(doc: &Doc, id: TrackId) -> Option<TrackRef> {
    let index = doc.tracks.iter().position(|t| t.id == id)?;
    Some(TrackRef {
        number: index as u32 + 1,
        name: doc.tracks[index].name.clone(),
    })
}

/// 「CC 21 → 2 歌 の音量」 as `doc` has the target. `param_name`: the name of a plugin's
/// parameter, when it is known.
pub(crate) fn tie_name(
    doc: &Doc,
    tie: &KnobTie,
    param_name: impl Fn(PluginPlace, u32) -> Option<String>,
) -> Option<KnobTieName> {
    let strip = match tie.target {
        KnobTarget::Gain(strip) | KnobTarget::Pan(strip) | KnobTarget::Insert { strip, .. } => {
            strip
        }
        KnobTarget::Send(track, _) | KnobTarget::Instrument { track, .. } => StripId::Track(track),
    };
    let strip_name = match strip {
        StripId::Track(track) => StripName::Track {
            track: track_ref(doc, track)?,
        },
        StripId::Return(bus) => StripName::Return { bus: send_bus(bus) },
        StripId::Master => StripName::Master,
        StripId::Folder(id) => StripName::Folder {
            folder: meloet_protocol::FolderRef {
                name: doc.folder(id)?.name.clone(),
            },
        },
    };
    let what = match tie.target {
        KnobTarget::Gain(_) => LaneName::Volume,
        KnobTarget::Pan(_) => LaneName::Pan,
        KnobTarget::Send(_, bus) => LaneName::Send { bus: send_bus(bus) },
        KnobTarget::Insert { insert, param, .. } => {
            let channel = doc.channel(strip)?;
            let slot = (channel.inserts.iter())
                .position(|i| i.as_ref().is_some_and(|i| i.id == insert))?;
            let held = channel.inserts[slot].as_ref()?;
            match (held.kind(), held.plugin_ref()) {
                (Some(kind), _) => LaneName::Builtin {
                    effect: effect_kind(kind),
                    param,
                },
                (None, Some(p)) => LaneName::Plugin {
                    plugin: p.name.to_string(),
                    param: param_name(PluginPlace::Insert(strip, slot), param),
                },
                (None, None) => return None,
            }
        }
        KnobTarget::Instrument { track, param } => match &doc.track(track)?.instrument {
            InstrumentRef::Plugin(p) => LaneName::Plugin {
                plugin: p.name.to_string(),
                param: param_name(PluginPlace::Instrument(track), param),
            },
            _ => LaneName::Knob {
                knob: knob_view(SoundKnob::from_index(param)?),
            },
        },
    };
    Some(KnobTieName {
        channel: tie.channel,
        cc: tie.cc,
        strip: strip_name,
        what,
    })
}

/// The pan of a knob at `value`: 64 is the middle, 0 all left, 127 all right.
fn knob_pan(value: u8) -> i32 {
    let off = f32::from(value.min(127)) - 64.0;
    let full = if off < 0.0 { 64.0 } else { 63.0 };
    (off / full * 100.0).round() as i32
}

impl Play {
    /// The ties of the song, named.
    pub fn knob_ties_view(&self) -> Vec<KnobTieView> {
        let doc = self.doc();
        let name = |place, param| self.plugin_param_name(place, param);
        (doc.knob_ties.iter())
            .filter_map(|tie| {
                Some(KnobTieView {
                    name: tie_name(doc, tie, name)?,
                    target: target_view(tie.target),
                })
            })
            .collect()
    }

    /// Whether the song has what `target` moves.
    pub fn has_knob_target(&self, target: KnobTarget) -> bool {
        self.doc().has_knob_target(target)
    }

    /// The tie of the knob `cc` on `channel`.
    pub fn knob_tie(&self, channel: u8, cc: u8) -> Option<KnobTie> {
        self.doc().knob_tie(channel, cc).copied()
    }

    /// 「つまみを割り当てる」, one step. Returns the tie's name when the knob moves the target
    /// now (also when it did already); `None` while counting in or recording, or when the
    /// song does not have the target.
    pub fn assign_knob_tie(
        &mut self,
        tie: KnobTie,
        effects: &mut Vec<Effect>,
    ) -> Option<KnobTieName> {
        if self.busy() {
            return None;
        }
        match ties::assign_knob(self.doc(), tie) {
            Ok(e) => {
                if !self.apply(e, effects) {
                    return None;
                }
            }
            Err(EditError::Unchanged) => {}
            Err(_) => return None,
        }
        let name = |place, param| self.plugin_param_name(place, param);
        tie_name(self.doc(), &tie, name)
    }

    /// 「外す」 of a row of 「つまみ：3 つ ▾」, one step.
    pub fn remove_knob_tie(&mut self, channel: u8, cc: u8, effects: &mut Vec<Effect>) {
        if self.busy() {
            return;
        }
        if let Ok(e) = ties::remove_knob(self.doc(), channel, cc) {
            let _made = self.apply(e, effects);
        }
    }

    /// What the knob of `target` at `value` (0..=127) asks for; `None` when the song does
    /// not have the target.
    pub(crate) fn knob_move(
        &self,
        target: KnobTarget,
        value: u8,
        commit: bool,
    ) -> Option<KnobMove> {
        let place = f32::from(value.min(127)) / 127.0;
        let db = |place| Gain::from_position(place).db().map(|db| db as f32);
        let command = match target {
            KnobTarget::Gain(strip) => Command::Mixer(MixerCommand::SetGain {
                strip: strip_ref(strip),
                db: db(place),
                commit,
            }),
            KnobTarget::Pan(strip) => Command::Mixer(MixerCommand::SetPan {
                strip: strip_ref(strip),
                pan: i32::from(Pan::new(knob_pan(value)).get()),
                commit,
            }),
            KnobTarget::Send(track, bus) => Command::Mixer(MixerCommand::SetSend {
                track: track.0,
                bus: send_bus(bus),
                db: db(place),
                commit,
            }),
            KnobTarget::Insert {
                strip,
                insert,
                param,
            } => {
                let channel = self.doc().channel(strip)?;
                let slot = (channel.inserts.iter())
                    .position(|i| i.as_ref().is_some_and(|i| i.id == insert))?;
                match channel.inserts[slot].as_ref()?.kind() {
                    Some(kind) => Command::Effects(EffectsCommand::SetParam {
                        insert: InsertRef {
                            strip: strip_ref(strip),
                            slot: slot as u8,
                        },
                        effect: effect_kind(kind),
                        param,
                        value: kind.param(param)?.value_at(place),
                        commit,
                    }),
                    None => {
                        return Some(KnobMove::Plugin {
                            place: PluginPlace::Insert(strip, slot),
                            param,
                            value: f64::from(place),
                        });
                    }
                }
            }
            KnobTarget::Instrument { track, param } => match &self.doc().track(track)?.instrument {
                InstrumentRef::Builtin(sound) => Command::Effects(EffectsCommand::SetSoundKnob {
                    track: track.0,
                    instrument: kind_of(*sound),
                    knob: knob_view(SoundKnob::from_index(param)?),
                    value: place * 100.0,
                    commit,
                }),
                InstrumentRef::Plugin(_) => {
                    return Some(KnobMove::Plugin {
                        place: PluginPlace::Instrument(track),
                        param,
                        value: f64::from(place),
                    });
                }
                InstrumentRef::Sf2(_)
                | InstrumentRef::Sampler(_)
                | InstrumentRef::Sfz(_)
                | InstrumentRef::Outside(_) => {
                    return None;
                }
            },
        };
        Some(KnobMove::Command(command))
    }

    /// A knob moves a parameter of the plugin at `place`, as the panel's drag does but for any
    /// plugin, shown or not: the plugin hears the value; with `commit` the plugin's state is
    /// asked for, and its answer makes the step (「（パラメータ）を変える」). `first`: the
    /// knob was at rest before this value. A lane of the parameter follows the mixer's rule.
    pub(crate) fn knob_plugin_param(
        &mut self,
        place: PluginPlace,
        param: u32,
        value: f64,
        (first, commit): (bool, bool),
        effects: &mut Vec<Effect>,
    ) {
        let ticket =
            (self.plugin_tickets().into_iter()).find_map(|(p, t)| (p == place).then_some(t));
        let Some(ticket) = ticket.filter(|&t| self.plugs.of(t).is_some_and(|p| p.sounds())) else {
            return;
        };
        if self.frozen_plugin(place) {
            return;
        }
        let value = value.clamp(0.0, 1.0);
        if first {
            self.before_param(ticket, effects);
        }
        let ask = PluginAsk::SetParam { param, value };
        effects.push(Effect::AskPlugin { ticket, ask });
        let lane = self.ticket_lane(ticket, param);
        if !commit {
            if let Some(key) = lane {
                self.hand_moved(key, value as f32, effects);
            }
            return;
        }
        let let_go = match lane {
            Some(key) => self.hand_let_go(key, value as f32, false, effects),
            None => LetGo::Free,
        };
        match let_go {
            LetGo::Written | LetGo::Nothing => {}
            LetGo::Rest(key) => {
                self.rest_with_plugin_state(ticket, param, key);
                self.param_set(ticket, param, effects);
            }
            LetGo::Free => self.param_set(ticket, param, effects),
        }
    }

    /// The plugins' parameters that knobs move: the plugin's key and its own number for the
    /// parameter, for their names (as the lanes' are gathered).
    pub(super) fn knob_plugin_params(&self) -> impl Iterator<Item = (&std::sync::Arc<str>, u32)> {
        let doc = self.doc();
        doc.knob_ties.iter().filter_map(move |tie| {
            let (place, param) = match tie.target {
                KnobTarget::Insert {
                    strip,
                    insert,
                    param,
                } => {
                    let channel = doc.channel(strip)?;
                    let slot = (channel.inserts.iter())
                        .position(|i| i.as_ref().is_some_and(|i| i.id == insert))?;
                    (PluginPlace::Insert(strip, slot), param)
                }
                KnobTarget::Instrument { track, param } => (PluginPlace::Instrument(track), param),
                _ => return None,
            };
            Some((&doc.plugin(place)?.key, param))
        })
    }
}
