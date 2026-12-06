//! 「設定を書き出す…」 and 「設定を読み込む…」 (the owner's decision) as the rules see
//! them. The settings belong to the PC: none of it is a step of the song.

use std::path::PathBuf;

use meloet_protocol::{
    AiCommand, Command, KeysCommand, StatusMessage, TransportCommand, WorkspaceCommand,
};

use super::{Effect, Model};
use crate::settings_file::{self, SettingsFile};

impl Model {
    pub(super) fn export_settings(&mut self, effects: &mut Vec<Effect>) {
        effects.push(Effect::PickSettingsExport { again: None });
    }

    /// Nothing while counting in or recording: a part of the settings would not be taken.
    pub(super) fn import_settings(&mut self, effects: &mut Vec<Effect>) {
        if !self.play.busy() {
            effects.push(Effect::PickSettingsImport);
        }
    }

    pub(super) fn settings_export_picked(
        &mut self,
        path: Option<PathBuf>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(mut path) = path else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(settings_file::EXTENSION);
            // The window asked only about writing over the name typed.
            if path.exists() {
                effects.push(Effect::PickSettingsExport { again: Some(path) });
                return;
            }
        }
        let text = settings_file::to_text(
            &self.settings(),
            self.play.plugin_favorites(),
            self.play.user_presets(),
            self.play.templates(),
            self.play.macros(),
        );
        match text {
            Ok(text) => effects.push(Effect::WriteSettingsFile { path, text }),
            Err(_) => self.notice = Some(StatusMessage::SettingsNotExported),
        }
    }

    pub(super) fn settings_export_written(&mut self, written: bool) {
        self.notice = Some(if written {
            StatusMessage::SettingsExported
        } else {
            StatusMessage::SettingsNotExported
        });
    }

    pub(super) fn settings_import_picked(
        &mut self,
        path: Option<PathBuf>,
        effects: &mut Vec<Effect>,
    ) {
        if let Some(path) = path {
            effects.push(Effect::ReadSettingsFile(path));
        }
    }

    pub(super) fn settings_file_read(
        &mut self,
        file: Option<Box<SettingsFile>>,
        effects: &mut Vec<Effect>,
    ) {
        match file {
            Some(file) if !self.play.busy() => {
                self.take_settings(*file, effects);
                self.notice = Some(StatusMessage::SettingsImported);
            }
            Some(_) => {}
            None => self.notice = Some(StatusMessage::SettingsUnreadable),
        }
    }

    /// Each setting goes as the command that changes it by hand would, so that what follows
    /// from it (the stream opened again, the AI link, the scan of a new place) follows; the
    /// settings are then kept once, before anything else is done.
    fn take_settings(&mut self, file: SettingsFile, effects: &mut Vec<Effect>) {
        let from = effects.len();
        if let Some(s) = file.settings {
            let commands = [
                Command::Workspace(WorkspaceCommand::SetScale { percent: s.scale }),
                Command::Workspace(WorkspaceCommand::SetTheme { theme: s.theme }),
                Command::Workspace(WorkspaceCommand::SetNoteGlow { on: s.note_glow }),
                Command::Workspace(WorkspaceCommand::SetSpectrum { on: s.spectrum }),
                Command::Workspace(WorkspaceCommand::SetLyricsLane { on: s.lyrics.lane }),
                Command::Workspace(WorkspaceCommand::SetLyricsBig { on: s.lyrics.big }),
                Command::Transport(TransportCommand::SetClick {
                    volume_db: Some(s.click.volume_db),
                    sound: Some(s.click.sound),
                    when: Some(s.click.when),
                    commit: true,
                }),
                Command::Transport(TransportCommand::SetCountIn {
                    bars: s.count_in_bars,
                }),
                Command::Keys(KeysCommand::SetVelocityFixed {
                    on: s.velocity_fixed,
                    value: s.fixed_velocity,
                }),
                Command::Transport(TransportCommand::SetOverdub { on: s.overdub }),
                Command::Ai(AiCommand::SetAiLink { on: s.ai_link }),
                Command::Workspace(WorkspaceCommand::SetCheckUpdates {
                    on: s.check_updates,
                }),
                Command::Workspace(WorkspaceCommand::SettingsSetRecordFormat {
                    format: s.sound.record_format,
                }),
                Command::Workspace(WorkspaceCommand::SetTuner { on: s.tuner }),
            ];
            for command in commands {
                self.command(command, effects);
            }
            if self.play.metronome() != s.metronome {
                self.command(
                    Command::Transport(TransportCommand::ToggleMetronome),
                    effects,
                );
            }
            if self.language != s.language {
                let before = self.language();
                self.language = s.language;
                if self.language() != before {
                    (self.play).set_names(crate::language::names(self.language()), false);
                }
            }
            self.export = std::mem::take(&mut self.export).with_artist(s.export_artist);
            self.favorites = s.favorites;
            self.shortcuts = s.shortcuts;
            self.bands = self.bands.clone().with_chosen(s.panes);
            self.catalog.set_settings(s.shelf);
            self.sound.manual_latency_us = s.sound.manual_latency_us;
            if (self.sound.buffer, self.sound.sample_rate) != (s.sound.buffer, s.sound.sample_rate)
            {
                self.sound.buffer = s.sound.buffer;
                self.sound.sample_rate = s.sound.sample_rate;
                self.reopen_output(effects);
            }
            self.take_plugin_places(s.plugin_places, effects);
            self.take_material_settings(s.materials, effects);
            self.take_midi_clock(s.midi_clock, effects);
        }
        effects.retain_mut({
            let mut at = 0;
            move |e| {
                at += 1;
                at <= from || !matches!(e, Effect::SaveSettings(_))
            }
        });
        effects.insert(from, Effect::SaveSettings(self.settings()));
        if let Some(favorites) = file.plugin_favorites {
            self.play.set_plugin_favorites(favorites);
            effects.push(Effect::SavePluginFavorites(Box::new(
                self.play.plugin_favorites().clone(),
            )));
        }
        if let Some(presets) = file.presets {
            self.play.set_user_presets(presets);
            effects.push(Effect::SavePresets(Box::new(
                self.play.user_presets().clone(),
            )));
        }
        if let Some(templates) = file.templates {
            self.play.set_templates(templates);
            let templates = self.play.templates().clone();
            effects.push(Effect::SaveTemplates(Box::new(templates)));
        }
        if let Some(macros) = file.macros {
            self.play.set_macros(macros);
            let macros = self.play.macros().clone();
            effects.push(Effect::SaveMacros(Box::new(macros)));
        }
    }

    /// The places the person added become `places`: one that goes is taken away as
    /// 「外す」 does, one that comes is scanned as 「場所を足す…」 does.
    fn take_plugin_places(&mut self, places: Vec<PathBuf>, effects: &mut Vec<Effect>) {
        let gone: Vec<PathBuf> = (self.plugins.added_places().iter())
            .filter(|p| !places.contains(p))
            .cloned()
            .collect();
        for place in gone {
            if let Some(path) = place.to_str() {
                self.plugins.remove_place(path, self.now_us, effects);
            }
        }
        for place in places {
            self.plugins.place_picked(place, effects);
        }
    }
}

#[cfg(test)]
mod tests;
