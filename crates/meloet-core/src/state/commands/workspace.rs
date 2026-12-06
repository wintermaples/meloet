use meloet_protocol::WorkspaceCommand;

use super::*;

impl Model {
    /// Returns the node `TestTone` was asked on, which `command_now` returns.
    pub(super) fn workspace_command(
        &mut self,
        command: WorkspaceCommand,
        effects: &mut Vec<Effect>,
    ) -> Option<String> {
        match command {
            WorkspaceCommand::SetNoteGlow { on } if on == self.note_glow => {}
            WorkspaceCommand::SetNoteGlow { on } => {
                self.note_glow = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::SetViewport { width, height } => {
                if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
                    self.viewport = (width, height);
                    self.fit_window();
                }
            }
            WorkspaceCommand::SetScale { percent } if !SCALES.contains(&percent) => {}
            WorkspaceCommand::SetScale { percent } if percent == self.scale => {}
            WorkspaceCommand::SetScale { percent } => {
                if !self.scale_fits(percent) {
                    self.notice = Some(StatusMessage::ScaleDoesNotFit {
                        requested: percent,
                        kept: self.scale,
                    });
                } else {
                    self.scale = percent;
                    // The shell grows a window that is smaller than the smallest one at this
                    // zoom; the bands are laid out for that size right away.
                    let min = layout::min_window(percent);
                    let grown = (
                        self.viewport.0.max(min.width as f32),
                        self.viewport.1.max(min.height as f32),
                    );
                    if grown != self.viewport {
                        self.viewport = grown;
                        self.notice = Some(StatusMessage::ScaleWindowGrown { scale: percent });
                    }
                    if let Some(band) = self.fit_bands() {
                        self.notice = Some(StatusMessage::BandFoldedScale {
                            scale: percent,
                            band,
                        });
                    }
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            WorkspaceCommand::SetTheme { theme } if theme == self.theme => {}
            WorkspaceCommand::SetTheme { theme } => {
                self.theme = theme;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::ToggleBand {
                band: meloet_protocol::Band::PianoRoll,
            } if self.opens_on_vocal() => {
                self.play.show_selected_vocal();
                self.toggle_band(meloet_protocol::Band::PianoRoll);
            }
            WorkspaceCommand::ToggleBand { band } => self.toggle_band(band),
            WorkspaceCommand::GoArrange => self.bands.go_arrange(),
            // Each panel's closing work runs after the input, as for `ToggleBand`.
            WorkspaceCommand::FoldRightPanels => self.bands.fold_sides(),
            WorkspaceCommand::Back => {
                if !self.plugins.close_stopped()
                    && !self.cancel_remove_added()
                    && !self.cancel_midi_import()
                    && !self.cancel_song_dialog(effects)
                    && !self.settings_back()
                    && !self.play.end_audition(effects)
                    && !self.play.end_compare()
                    && !self.play.end_listen_mix()
                    && !self.play.end_hear_proposal()
                    && !self.play.close_take_table(effects)
                {
                    self.bands.back();
                }
            }
            WorkspaceCommand::OpenSettings { advanced } => match &mut self.dialog {
                Some(dialog) => dialog.advanced_open |= advanced,
                None => {
                    self.dialog = Some(SettingsDialogView {
                        draft_output: self.chosen.clone(),
                        advanced_open: advanced,
                    });
                }
            },
            WorkspaceCommand::SettingsSelectOutput { output } => {
                let choosable = self.choosable(&output).is_some();
                if let Some(dialog) = &mut self.dialog
                    && choosable
                {
                    dialog.draft_output = Some(output);
                }
            }
            WorkspaceCommand::SettingsToggleAdvanced => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.advanced_open = !dialog.advanced_open;
                }
            }
            WorkspaceCommand::SettingsApply => {
                if let Some(dialog) = self.dialog.take()
                    && let Some(draft) = dialog.draft_output
                    && self.chosen.as_ref() != Some(&draft)
                {
                    self.choose(draft, effects);
                }
            }
            WorkspaceCommand::SettingsCancel => self.dialog = None,
            WorkspaceCommand::ChooserMove { delta } => {
                if self.chooser_shown() {
                    let ids: Vec<&String> = self
                        .outputs()
                        .iter()
                        .filter(|e| is_choosable(e))
                        .map(|e| &e.id)
                        .collect();
                    let at = ids
                        .iter()
                        .position(|id| Some(*id) == self.highlighted.as_ref());
                    if let (Some(at), false) = (at, ids.is_empty()) {
                        let last = ids.len() as i64 - 1;
                        let to = (at as i64 + i64::from(delta)).clamp(0, last) as usize;
                        self.highlighted = Some(ids[to].clone());
                    }
                }
            }
            WorkspaceCommand::ChooserSelect { output } => {
                if self.chooser_shown() && self.choosable(&output).is_some() {
                    self.highlighted = Some(output);
                }
            }
            WorkspaceCommand::ChooserConfirm => {
                if self.chooser_shown()
                    && let Some(output) = self.highlighted.clone()
                    && self.choosable(&output).is_some()
                {
                    self.choose(output.clone(), effects);
                    self.hint_armed = true;
                    let output = self.endpoint(&output).map_or(output, |e| e.name.clone());
                    self.notice = Some(StatusMessage::OutputChosen {
                        output,
                        track: self.play.record_target(),
                    });
                }
            }
            WorkspaceCommand::TestTone { output } => {
                let node = self.choosable(&output)?.node_name.clone()?;
                if self.wanted.as_ref() != Some(&node) {
                    if !(self.chooser_shown() || self.dialog.is_some()) {
                        return None;
                    }
                    self.preview = Some(output);
                    if self.failed.as_ref() == Some(&node) {
                        self.failed = None;
                        self.audio_gave_up = false;
                    }
                }
                return Some(node);
            }
            WorkspaceCommand::DismissHint => {
                if !self.dismiss_recovery(effects) {
                    if self.hint.take().is_some() {
                        self.hint_dismissed = true;
                    } else if self.empty_hint() {
                        self.empty_dismissed = true;
                    }
                }
            }
            // Vocal tracks, the input and the latency (`state/vocal.rs`).
            WorkspaceCommand::SettingsSelectInput { input } => {
                self.settings_select_input(input, effects)
            }
            WorkspaceCommand::SettingsSetBuffer { frames } => {
                self.settings_set_buffer(frames, effects)
            }
            WorkspaceCommand::SettingsSetSampleRate { hz } => {
                self.settings_set_sample_rate(hz, effects)
            }
            WorkspaceCommand::SettingsSetRecordFormat { format } => {
                self.settings_set_record_format(format, effects)
            }
            WorkspaceCommand::SettingsSetManualLatency { ms } => {
                self.settings_set_manual_latency(ms, effects)
            }
            WorkspaceCommand::OpenLatencyMeasure => self.open_latency_measure(),
            WorkspaceCommand::StartLatencyMeasure => self.start_latency_measure(effects),
            WorkspaceCommand::StopLatencyMeasure => self.stop_latency_measure(effects),
            WorkspaceCommand::UseMeasuredLatency => self.use_measured_latency(effects),
            WorkspaceCommand::CloseLatencyMeasure => self.close_latency_measure(effects),
            WorkspaceCommand::RejectValue { field, kept, range } => {
                self.notice = Some(StatusMessage::ValueRejected { field, kept, range });
            }
            WorkspaceCommand::ClampValue {
                field,
                value,
                range,
            } => {
                self.notice = Some(StatusMessage::ValueClamped {
                    field,
                    value,
                    range,
                });
            }
            WorkspaceCommand::CancelFileDrop => {
                if self.file_drop.take().is_some() {
                    self.drop_cancelled = true;
                }
            }
            WorkspaceCommand::OpenUserGuide => {
                let url = match self.language() {
                    meloet_protocol::Language::Ja => USER_GUIDE_URL,
                    meloet_protocol::Language::En => USER_GUIDE_URL_EN,
                };
                effects.push(Effect::OpenUrl(url.to_string()));
            }
            WorkspaceCommand::SetCheckUpdates { on } => self.set_check_updates(on, effects),
            WorkspaceCommand::OpenReleasePage => self.open_release_page(effects),
            WorkspaceCommand::DismissNewVersion => self.dismiss_new_version(),
            WorkspaceCommand::SetSpectrum { on } if on == self.spectrum => {}
            WorkspaceCommand::SetSpectrum { on } => {
                self.spectrum = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::SetMonoListen { on } if on == self.mono_listen => {}
            WorkspaceCommand::SetMonoListen { on } => {
                self.mono_listen = on;
                effects.push(Effect::MonoListen(on));
                if on {
                    self.notice = Some(StatusMessage::MonoListening);
                }
            }
            // A setting, not a step; the screen loads itself again in the new language.
            WorkspaceCommand::SetLanguage { language } => {
                if language != self.language() && !self.play.busy() {
                    self.language = Some(language);
                    self.play.set_names(crate::language::names(language), false);
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            WorkspaceCommand::SetLyricsLane { on } if on == self.lyrics.lane => {}
            WorkspaceCommand::SetLyricsLane { on } => {
                self.lyrics.lane = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::SetLyricsBig { on } if on == self.lyrics.big => {}
            WorkspaceCommand::SetLyricsBig { on } => {
                self.lyrics.big = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::SetTuner { on } if on == self.tuner => {}
            WorkspaceCommand::SetTuner { on } => {
                self.tuner = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::ExportSettings => self.export_settings(effects),
            WorkspaceCommand::ImportSettings => self.import_settings(effects),
            WorkspaceCommand::SetBandSizes { sizes } => {
                let mut changed = false;
                for size in sizes {
                    changed |= (self.bands).choose(band_of(size.band), size.size.map(f64::from));
                }
                if changed {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            WorkspaceCommand::SetChordsLane { on } if on == self.chords_lane => {}
            WorkspaceCommand::SetChordsLane { on } => {
                self.chords_lane = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            WorkspaceCommand::SetShortcut { id, key } => {
                if self.shortcuts.set(&id, key.as_deref()) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            WorkspaceCommand::ResetShortcuts => {
                if self.shortcuts.reset() {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            WorkspaceCommand::SetEqSpectrum { on } => {
                if on != self.eq_spectrum {
                    self.eq_spectrum = on;
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
        }
        None
    }
}
