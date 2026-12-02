//! Macros made from the history (docs/architecture.md 27-29): every intent
//! comes through [`Model::command`], which notes the step it makes; a macro runs its steps
//! as the intents of the screen they were, aimed at what is selected then, and the steps
//! they make become one (as a batch of the AI link does).

use meloet_protocol::{Command, EffectRef, NotesCommand, StatusMessage};

use super::{Effect, Model};
use crate::macros::{Act, Slots, aim, aim_strip};

impl Model {
    /// Handles an intent. When it made exactly one step, the step is noted as that intent's,
    /// for 「型にする」. Returns the node a test tone was asked on.
    pub(super) fn command(
        &mut self,
        command: Command,
        effects: &mut Vec<Effect>,
    ) -> Option<String> {
        let seen = self.play.macro_sees(&command);
        let tone = self.command_now(command, effects);
        self.play.macro_saw(seen);
        tone
    }

    /// `RunMacro`. The rules:
    /// - Nothing while counting in or recording, or for a name no macro has.
    /// - Before anything is done: each kind of thing the macro is done to has to be
    ///   selected, else `MacroNeeds` and nothing.
    /// - Each step is done to what is selected when its turn comes (a copy made by the step
    ///   before is selected by then, as it is when a person does it).
    /// - A step that makes no step of the history is passed over, and the notice counts the
    ///   others; but when it is one that makes what the next are done to
    ///   ([`Act::makes`]), everything done so far is taken back and nothing is kept to
    ///   redo (`MacroStopped`).
    /// - What was done is one step of the history, named by the macro.
    pub(super) fn run_macro(&mut self, name: &str, effects: &mut Vec<Effect>) {
        if self.play.busy() {
            return;
        }
        let Some(kept) = self.play.macros().get(name).cloned() else {
            return;
        };
        let name = kept.name.clone();
        let steps = kept.acts.len() as u32;
        let target = self.play.macro_target();
        if let Some(on) = kept.needs().into_iter().find(|on| !target.has(*on)) {
            self.notice = Some(StatusMessage::MacroNeeds { name, on });
            return;
        }
        let mark = self.play.mark_batch();
        let mut slots = Slots::new();
        let mut done = 0;
        for (at, act) in kept.acts.iter().enumerate() {
            let before = self.play.undo_count();
            let target = self.play.macro_target();
            match act {
                Act::Intent { on, intent } => {
                    for command in aim(*on, intent, &target, &slots) {
                        self.command_now(command, effects);
                    }
                }
                Act::Quantize { settings } => {
                    if let Some(take) = target.take.filter(|_| !target.notes.is_empty()) {
                        let panel = self.play.quantize_command();
                        self.command_now(settings.clone(), effects);
                        let notes = target.notes.clone();
                        self.command_now(
                            Command::Notes(NotesCommand::Quantize { take, notes }),
                            effects,
                        );
                        self.command_now(panel, effects);
                    }
                }
                Act::AddEffect {
                    strip,
                    slot,
                    effect,
                } => {
                    let plugin = match effect {
                        EffectRef::Plugin { key } => (self.catalog)
                            .plugin(key, meloet_plugin::PluginRole::Effect)
                            .map(|found| found.plugin),
                        EffectRef::Builtin { .. } => None,
                    };
                    if let Some(to) = aim_strip(*strip, &target)
                        && let Some(went) =
                            (self.play).macro_put_effect(to, effect, plugin, effects)
                    {
                        slots.push((*strip, *slot, went));
                    }
                }
            }
            if self.play.undo_count() > before {
                done += 1;
            } else if act.makes() {
                let end = self.play.song_place();
                self.play.rewind_batch(mark, end, effects);
                let at = at as u32 + 1;
                self.notice = Some(StatusMessage::MacroStopped { name, at, steps });
                return;
            }
        }
        if done == 0 {
            self.notice = Some(StatusMessage::MacroDidNothing { name, steps });
            return;
        }
        let end = self.play.song_place();
        self.play.merge_batch(&mark, end);
        self.play.note_macro_step(&name, done);
        self.notice = Some(StatusMessage::MacroRan { name, steps, done });
    }

    /// `DeleteMacro`: the key the person set for it goes with it.
    pub(super) fn delete_macro(&mut self, name: &str, effects: &mut Vec<Effect>) {
        if !self.play.delete_macro(name, effects) {
            return;
        }
        if self.shortcuts.set(&format!("macro:{name}"), None) {
            effects.push(Effect::SaveSettings(self.settings()));
        }
    }
}

#[cfg(test)]
mod tests;
