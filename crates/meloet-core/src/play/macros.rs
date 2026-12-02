//! Macros made from the history (docs/architecture.md 27-29), as the song sees
//! them: beside each step that one intent made, what that intent is as a step of a macro
//! (`StepNotes::acts`, by the number of the step, so it goes and comes back with undo and
//! redo as the step does); what is selected now, which a macro is done to; keeping and
//! deleting, which change only the PC's macros.

use std::sync::Arc;

use meloet_model::{PluginRef, roll};
use meloet_protocol::{
    Command, EffectRef, EffectsCommand, INSERT_SLOTS, MacroNo, MacroOn, MixerCommand, NotesCommand,
    QuantizeAlign, ShelfCommand, SongCommand, StatusMessage, StripRef, TracksCommand,
    TransportCommand,
};

use super::Play;
use super::ai::AiPut;
use super::mixer::{strip_id, strip_ref};
use super::shelf::{Chosen, Mode};
use crate::added::effect_ref;
use crate::convert::{effect_kind, model_effect};
use crate::macros::{Act, Macros, Target, name_of, shape, shape_add_effect, shape_quantize};
use crate::state::Effect;

/// What is known of an intent before it is handled.
#[derive(Debug)]
pub(crate) struct Seen {
    /// How many steps were done.
    undo: usize,
    /// The intent as a step of a macro; `None` when it cannot be done to another selection.
    act: Option<Act>,
}

/// An intent that only lets a drag be heard: it makes no step, and comes every frame.
fn only_heard(command: &Command) -> bool {
    use Command as C;
    matches!(
        command,
        C::Mixer(MixerCommand::SetGain { commit: false, .. })
            | C::Mixer(MixerCommand::SetPan { commit: false, .. })
            | C::Mixer(MixerCommand::SetSend { commit: false, .. })
            | C::Effects(EffectsCommand::SetParam { commit: false, .. })
            | C::Effects(EffectsCommand::SetPluginParam { commit: false, .. })
            | C::Effects(EffectsCommand::SetEqBand { commit: false, .. })
            | C::Effects(EffectsCommand::SetSoundKnob { commit: false, .. })
            | C::Mixer(MixerCommand::SetVoiceStrength { commit: false, .. })
            | C::Tracks(TracksCommand::SetMonitorEffects { commit: false, .. })
            | C::Transport(TransportCommand::SetClick { commit: false, .. })
    )
}

impl Play {
    pub fn set_macros(&mut self, macros: Macros) {
        self.macros = macros;
    }

    pub fn macros(&self) -> &Macros {
        &self.macros
    }

    fn macros_changed(&self, effects: &mut Vec<Effect>) {
        effects.push(Effect::SaveMacros(Box::new(self.macros.clone())));
    }

    /// The settings of the quantize panel, as the intent that sets them.
    pub(crate) fn quantize_command(&self) -> Command {
        let q = self.song.session.roll.quantize;
        Command::Notes(NotesCommand::SetQuantize {
            division: q.grid.division(),
            triplet: q.grid.triplet,
            strength: q.strength(),
            swing: q.swing(),
            align: match q.align {
                roll::QuantizeAlign::Start => QuantizeAlign::Start,
                roll::QuantizeAlign::StartAndEnd => QuantizeAlign::StartAndEnd,
            },
        })
    }

    /// Before `command` is handled. `None` for what moves in the history or runs a macro:
    /// the step that follows is not that intent's own.
    pub(crate) fn macro_sees(&self, command: &Command) -> Option<Seen> {
        use Command as C;
        let act = match command {
            C::Song(SongCommand::Undo)
            | C::Song(SongCommand::Redo)
            | C::Song(SongCommand::HistoryJump { .. })
            | C::Song(SongCommand::RunMacro { .. }) => return None,
            _ if only_heard(command) => return None,
            C::Shelf(ShelfCommand::ShelfConfirm) => match (self.shelf.mode, &self.shelf.effect) {
                (Mode::InsertEffect(strip, slot), Some(chosen)) => {
                    let effect = match chosen {
                        Chosen::Builtin(kind) => effect_ref(effect_kind(*kind)),
                        Chosen::Plugin(p) => EffectRef::Plugin {
                            key: p.key.to_string(),
                        },
                    };
                    shape_add_effect(strip_ref(strip), slot as u8, effect)
                }
                _ => None,
            },
            C::Notes(NotesCommand::Quantize { .. }) => shape_quantize(self.quantize_command()),
            other => shape(other),
        };
        Some(Seen {
            undo: self.history.undo_count(),
            act,
        })
    }

    /// After the intent `seen` was taken of is handled: when it made exactly one step, the
    /// step is that intent's. A step that has its intent already keeps it (an intent
    /// handled inside another).
    pub(crate) fn macro_saw(&mut self, seen: Option<Seen>) {
        let Some(seen) = seen else {
            return;
        };
        if self.history.undo_count() == seen.undo + 1 && self.history.redo_count() == 0 {
            let step = self.history.version();
            self.step_notes.acts.entry(step).or_insert(seen.act);
        }
    }

    /// Why the step of the number `step` cannot be part of a macro.
    pub(super) fn macro_no(&self, step: u64) -> Option<MacroNo> {
        match self.step_notes.acts.get(&step) {
            None => Some(MacroNo::NoRecord),
            Some(None) => Some(MacroNo::OnlyHere),
            Some(Some(_)) => None,
        }
    }

    /// The newest step is the run of the macro `name`, `count` of whose steps changed
    /// something.
    pub(crate) fn note_macro_step(&mut self, name: &str, count: u32) {
        let step = self.history.version();
        (self.step_notes.macros).insert(step, (name.to_owned(), count));
    }

    /// What is selected now.
    pub(crate) fn macro_target(&self) -> Target {
        let shown = self.shown();
        // The selection is of the shown take, or empty (`fix_selection`).
        let notes = match shown {
            Some(c) if self.note_sel.clip == Some(c.id) => self.note_sel.notes.clone(),
            _ => Vec::new(),
        };
        Target {
            take: shown.map(|c| c.active_take().take.id.0),
            notes,
            clips: self.clips_sel.iter().map(|c| c.0).collect(),
            track: self.song.session.play_target.map(|t| t.0),
        }
    }

    /// Puts the effect into the first free insert slot of `strip`, as one step. Returns the
    /// slot; `None`, and nothing changes, when the strip has no free slot or is not there.
    /// `plugin`: the scanned plugin, for an effect that is one.
    pub(crate) fn macro_put_effect(
        &mut self,
        strip: StripRef,
        effect: &EffectRef,
        plugin: Option<Arc<PluginRef>>,
        effects: &mut Vec<Effect>,
    ) -> Option<u8> {
        let put = match (effect, plugin) {
            (EffectRef::Builtin { effect }, _) => AiPut::Builtin(model_effect(*effect)),
            (EffectRef::Plugin { .. }, Some(plugin)) => AiPut::Plugin(plugin),
            (EffectRef::Plugin { .. }, None) => return None,
        };
        let strip = strip_id(strip);
        let free = meloet_model::templates::free_slots(self.doc(), strip)?;
        let slot = free.into_iter().find(|&slot| slot < INSERT_SLOTS)?;
        self.ai_put_effect(strip, slot, put, false, effects).ok()?;
        Some(slot as u8)
    }

    /// `KeepMacro`: the steps of the history with the numbers `steps`, in the history's
    /// order. Returns the notice.
    pub fn keep_macro(
        &mut self,
        steps: &[u64],
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let name = name_of(name)?;
        let not_kept = |reason| Some(StatusMessage::MacroNotKept { reason });
        if self.macros.get(&name).is_some() {
            return Some(StatusMessage::MacroNameTaken { name });
        }
        let total = self.history.undo_count() + self.history.redo_count();
        let numbers: Vec<u64> = (0..total)
            .filter_map(|i| self.history.row(self.doc(), i))
            .map(|row| row.number)
            .filter(|n| steps.contains(n))
            .collect();
        let mut wanted = steps.to_vec();
        wanted.sort_unstable();
        wanted.dedup();
        if numbers.is_empty() || numbers.len() != wanted.len() {
            return not_kept(None);
        }
        let mut acts = Vec::with_capacity(numbers.len());
        for step in numbers {
            match self.step_notes.acts.get(&step) {
                Some(Some(act)) => acts.push(act.clone()),
                _ => return not_kept(self.macro_no(step)),
            }
        }
        let count = acts.len() as u32;
        if !self.macros.keep(name.clone(), acts) {
            return not_kept(None);
        }
        self.macros_changed(effects);
        Some(StatusMessage::MacroKept { name, steps: count })
    }

    /// `DeleteMacro`. Whether there was one of that name.
    pub fn delete_macro(&mut self, name: &str, effects: &mut Vec<Effect>) -> bool {
        let removed = self.macros.remove(name);
        if removed {
            self.macros_changed(effects);
        }
        removed
    }
}

impl Target {
    /// Whether what a step done to `on` needs is selected.
    pub fn has(&self, on: MacroOn) -> bool {
        match on {
            MacroOn::Notes => self.take.is_some() && !self.notes.is_empty(),
            MacroOn::Clips => !self.clips.is_empty(),
            MacroOn::Track => self.track.is_some(),
        }
    }
}
