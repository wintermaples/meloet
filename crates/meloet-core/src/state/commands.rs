//! Where every intent is done: what comes before any of them, then one arm for each.

use super::*;

mod automation;
mod effects;
mod mixer;
mod plugins;
mod timeline;

impl Model {
    /// What every intent does first, whatever it is, in this order.
    fn before_command(&mut self, command: &Command) {
        // A resize is not something the user does to answer a notice, and neither is the sound
        // of the write tool, which comes and goes around the write that may give a notice, nor a
        // key of the PC keyboard, which is played as a keyboard's.
        if !matches!(
            command,
            Command::SetViewport { .. }
                | Command::Audition { .. }
                | Command::AuditionOff
                | Command::TypedKey { .. }
        ) {
            self.notice = None;
            self.new_song_unsaid = false;
        }
        self.audio_saw_command(command);
        self.export.saw_command(command);
    }

    /// Returns the node a test tone was asked on. Every intent comes through
    /// `Model::command` (`state/macros.rs`), which notes the step it makes.
    pub(super) fn command_now(
        &mut self,
        command: Command,
        effects: &mut Vec<Effect>,
    ) -> Option<String> {
        self.before_command(&command);
        let can_play = self.open.is_some() && !self.measuring();
        match command {
            Command::Export(c) => self.export_command(c, effects),
            Command::Automation(c) => self.automation_command(c, effects),
            Command::Timeline(c) => self.timeline_command(c, can_play, effects),
            Command::Mixer(c) => self.mixer_command(c, effects),
            Command::Effects(c) => self.effects_command(c, effects),
            Command::Plugins(c) => self.plugins_command(c, effects),
            Command::KeepPlayed => self.notice = self.play.keep_played(effects),
            Command::TypedKeys { on } => self.set_typed_keys(on),
            // Played by the service before it comes here (`service/typed.rs`).
            Command::TypedKey { .. } => {}
            Command::SetNoteGlow { on } if on == self.note_glow => {}
            Command::SetNoteGlow { on } => {
                self.note_glow = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::PlayPattern { id, track } => {
                let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                let latency_us = (ms * 1000.0) as u64;
                self.play
                    .play_pattern(&id, track, can_play, latency_us, effects);
            }
            Command::AddPattern { take, id, start } => {
                if let Some(p) = crate::patterns::find(&id) {
                    self.notice = self
                        .play
                        .add_pattern(take, p, start, &self.catalog, effects);
                }
            }
            Command::RepeatClips { clips, count } => {
                if let Some(n) = self.play.repeat_clips(&clips, count, effects) {
                    self.notice = Some(n);
                }
            }
            Command::SetViewport { width, height } => {
                if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
                    self.viewport = (width, height);
                    self.fit_window();
                }
            }
            Command::SetScale { percent } if !SCALES.contains(&percent) => {}
            Command::SetScale { percent } if percent == self.scale => {}
            Command::SetScale { percent } => {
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
            Command::SetTheme { theme } if theme == self.theme => {}
            Command::SetTheme { theme } => {
                self.theme = theme;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::ToggleBand {
                band: meloet_protocol::Band::PianoRoll,
            } if self.opens_on_vocal() => {
                self.play.show_selected_vocal();
                self.toggle_band(meloet_protocol::Band::PianoRoll);
            }
            Command::ToggleBand { band } => self.toggle_band(band),
            Command::GoArrange => self.bands.go_arrange(),
            Command::Back => {
                if !self.plugins.close_stopped()
                    && !self.cancel_remove_added()
                    && !self.cancel_midi_import()
                    && !self.cancel_song_dialog()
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
            Command::OpenSettings { advanced } => match &mut self.dialog {
                Some(dialog) => dialog.advanced_open |= advanced,
                None => {
                    self.dialog = Some(SettingsDialogView {
                        draft_output: self.chosen.clone(),
                        advanced_open: advanced,
                    });
                }
            },
            Command::SettingsSelectOutput { output } => {
                let choosable = self.choosable(&output).is_some();
                if let Some(dialog) = &mut self.dialog
                    && choosable
                {
                    dialog.draft_output = Some(output);
                }
            }
            Command::SettingsToggleAdvanced => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.advanced_open = !dialog.advanced_open;
                }
            }
            Command::SettingsApply => {
                if let Some(dialog) = self.dialog.take()
                    && let Some(draft) = dialog.draft_output
                    && self.chosen.as_ref() != Some(&draft)
                {
                    self.choose(draft, effects);
                }
            }
            Command::SettingsCancel => self.dialog = None,
            Command::ChooserMove { delta } => {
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
            Command::ChooserSelect { output } => {
                if self.chooser_shown() && self.choosable(&output).is_some() {
                    self.highlighted = Some(output);
                }
            }
            Command::ChooserConfirm => {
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
            Command::TestTone { output } => {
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
            Command::DismissHint => {
                if !self.dismiss_recovery() {
                    if self.hint.take().is_some() {
                        self.hint_dismissed = true;
                    } else if self.empty_hint() {
                        self.empty_dismissed = true;
                    }
                }
            }
            Command::PlayStop => self.play.play_stop(can_play, effects),
            Command::Record => {
                let input = self.open_input();
                let setup = input.map(|i| (i, self.sound.record_format, self.latency_x_us()));
                self.notice = self.play.record(can_play, setup, effects);
            }
            Command::GoToStart => self.play.go_to_start(effects),
            Command::Locate { tick } => self.play.locate(tick, effects),
            Command::SetCountIn { bars } => {
                if self.play.set_count_in(bars) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ToggleMetronome => {
                self.play.toggle_metronome(effects);
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::ToggleLoop => self.play.toggle_loop(effects),
            Command::TogglePunch => self.play.toggle_punch(),
            Command::SetPunchRange { start, end } => self.play.set_punch_range(start, end),
            Command::SetLoop { from_bar, to_bar } => self.play.set_loop(from_bar, to_bar, effects),
            Command::SelectClip { clip } => {
                let before = self.play.selected_vocal();
                self.play.select_clip(clip);
                self.no_input_if_vocal_selected(before);
            }
            Command::SelectTrack { track, from_arm } => {
                if let Some(n) = self.play.select_track(track, from_arm) {
                    self.notice = Some(n);
                }
                if self.play.selected_vocal().is_some() && !self.has_input() {
                    self.notice = Some(StatusMessage::NoInput);
                }
            }
            Command::DeleteTrack { track } => {
                if let Some(n) = self.play.delete_track(track, effects) {
                    self.notice = Some(n);
                }
            }
            Command::RenameTrack { track, name } => self.play.rename_track(track, &name, effects),
            Command::MoveTrack { track, to } => self.play.move_track(track, to, effects),
            Command::SetTrackColor { track, color } => {
                self.play.set_track_color(track, color, effects);
            }
            Command::ToggleFavorite { instrument } => {
                let favorite = instruments::builtin_of(instrument);
                if !self.favorites.contains(&favorite) {
                    self.favorites.push(favorite);
                } else {
                    self.favorites.retain(|&f| f != favorite);
                }
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::OpenShelf { mode } => {
                if self.play.open_shelf(mode, effects) {
                    self.bands.show_side(SidePanel::Shelf);
                }
            }
            Command::ShelfSelect { instrument } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    self.play.shelf_select(instrument, effects);
                }
            }
            Command::ShelfConfirm => {
                let lists_effects = matches!(
                    self.shelf_view(&self.library_view()).mode,
                    ShelfMode::InsertEffect { .. } | ShelfMode::ReplaceEffect { .. }
                );
                if let Some(n) = self.play.shelf_confirm(effects) {
                    self.notice = Some(n);
                    // An effect went in and is the selected insert now.
                    if lists_effects && self.play.selection_wants_panel() {
                        self.bands.show_side(SidePanel::Params);
                    }
                }
            }
            Command::ShelfSelectEffect { effect } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    self.play.shelf_select_effect(effect);
                }
            }
            // Vocal tracks, the input and the latency (`state/vocal.rs`).
            Command::AddVocalTrack => {
                let has_input = self.has_input();
                self.notice = self.play.add_vocal_track(has_input, effects);
            }
            Command::SetVocalInput { track, input } => {
                self.play
                    .set_vocal_input(track, super::model_vocal_input(input), effects);
            }
            Command::ToggleVocalArm { track } => {
                let has_input = self.has_input();
                self.notice = self.play.toggle_vocal_arm(track, has_input);
            }
            Command::ToggleKeysArm { track } => self.notice = self.play.toggle_keys_arm(track),
            Command::SetKeysFrom { track, keyboard } => self.play.set_keys_from(track, keyboard),
            Command::SetMonitorEffects {
                track,
                effects,
                commit,
            } => self.play.set_monitor_effects(track, effects, commit),
            Command::ToggleMonitor { track } => self.toggle_monitor(track),
            Command::SettingsSelectInput { input } => self.settings_select_input(input, effects),
            Command::SettingsSetBuffer { frames } => self.settings_set_buffer(frames, effects),
            Command::SettingsSetSampleRate { hz } => self.settings_set_sample_rate(hz, effects),
            Command::SettingsSetRecordFormat { format } => {
                self.settings_set_record_format(format, effects)
            }
            Command::SettingsSetManualLatency { ms } => {
                self.settings_set_manual_latency(ms, effects)
            }
            Command::OpenLatencyMeasure => self.open_latency_measure(),
            Command::StartLatencyMeasure => self.start_latency_measure(effects),
            Command::StopLatencyMeasure => self.stop_latency_measure(effects),
            Command::UseMeasuredLatency => self.use_measured_latency(effects),
            Command::CloseLatencyMeasure => self.close_latency_measure(effects),
            Command::SetTallTrack { track } => {
                let serial = self.play.serial();
                let vocal = |id: u32| {
                    (self.play.song().doc.track(meloet_model::TrackId(id)))
                        .is_some_and(|t| t.kind.is_vocal())
                };
                self.tall_track = track
                    .filter(|&id| vocal(id) && self.tall_track != Some((serial, id)))
                    .map(|id| (serial, id));
            }
            Command::DropAudio {
                drop,
                track,
                tick,
                mode,
            } => self.drop_audio(drop, track, tick, mode, effects),
            Command::SplitClips => self.split_clips(effects),
            Command::SplitClipAt { clip, tick } => {
                self.say(|p| p.split_clip_at(clip, tick, effects));
            }
            Command::JoinClips { clips } => self.join_clips(&clips, effects),
            Command::RenameClip { clip, name } => self.play.rename_clip(clip, &name, effects),
            Command::CreateClip { track, tick } => {
                if self.play.create_clip(track, tick, effects)
                    && !self.bands.bottom_is_open(BottomBand::PianoRoll)
                {
                    self.toggle_band(Band::PianoRoll);
                }
            }
            Command::OpenPianoRoll { track } => {
                if self.play.open_piano_roll(track)
                    && !self.bands.bottom_is_open(BottomBand::PianoRoll)
                {
                    self.toggle_band(Band::PianoRoll);
                }
            }
            Command::SetClipField { clip, field, value } => {
                if let Some(n) = self.play.set_clip_field(clip, field, value, effects) {
                    self.notice = Some(n);
                }
            }
            Command::ShiftClipGains { clips, by_db } => {
                (self.play).set_clip_gains(&clips, ClipGains::By(by_db), effects);
            }
            Command::SetClipGains { clips, db } => {
                (self.play).set_clip_gains(&clips, ClipGains::To(db), effects);
            }
            Command::SetClipsStretch { clips, change } => {
                self.play.set_clips_stretch(&clips, change, effects);
            }
            // Protocol 27: accepted, and nothing yet (docs/architecture.md 23-7).
            Command::FetchPack | Command::PackLater | Command::StopPackFetch => {
                self.pack_command(command, effects);
            }
            Command::ImportAudio { track } => self.import_audio(track, effects),
            Command::FindAudio { audio } => self.find_audio(audio, effects),
            Command::SetClipStretch { clip, change } => {
                self.play.set_clip_stretch(clip, change, effects);
            }
            Command::FindSourceTempo { clip } => {
                if let Some(n) = self.play.find_source_tempo(clip, effects) {
                    self.notice = Some(n);
                }
            }
            Command::ShelfCancel => {
                self.play.end_audition(effects);
                self.play.forget_unreadable();
                self.choose_material(None, effects);
            }
            Command::PlaySample { instrument } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                    let latency_us = (ms * 1000.0) as u64;
                    self.play
                        .play_sample(instrument, can_play, latency_us, effects);
                }
            }
            Command::StopSample => self.play.stop_sample(effects),
            Command::SelectClips { clips, mode } => {
                let before = self.play.selected_vocal();
                self.play.select_clips(clips, mode);
                self.no_input_if_vocal_selected(before);
            }
            Command::SelectAllClips => self.play.select_all_clips(),
            Command::CopyClips { clips } => self.play.copy_clips(&clips),
            Command::CutClips { clips } => self.play.cut_clips(&clips, effects),
            Command::PasteClips { to } => {
                if let Some(n) = self.play.paste_clips(to, effects) {
                    self.notice = Some(n);
                }
            }
            Command::SetOverdub { on } => {
                if self.play.overdub() != on {
                    self.play.set_overdub(on);
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::SetAiLink { on } => {
                if self.ai.set(on) {
                    effects.push(Effect::SaveSettings(self.settings()));
                    effects.push(Effect::AiLink(on));
                }
            }
            Command::SetVelocityFixed { on, value } => {
                let fixed = VelocityFixed {
                    on,
                    value: value.clamp(1, 127),
                };
                if fixed != self.velocity_fixed {
                    self.velocity_fixed = fixed;
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::SaveSongAs => self.save_song_as(effects),
            Command::Quit => self.close_requested(effects),
            Command::DeleteSelected => self.play.delete_selected(effects),
            Command::StepTake { delta } => self.notice = self.play.step_take(delta, effects),
            Command::DeleteTake { clip } => self.play.delete_take(clip, effects),
            Command::DeleteOtherTakes { clip } => self.play.delete_other_takes(clip, effects),
            Command::HistoryJump { index, step } => {
                self.commit_knobs(effects);
                self.notice = self.play.history_jump(index, step, effects);
            }
            Command::Undo => {
                self.commit_knobs(effects);
                self.notice = self.play.undo(effects);
            }
            Command::Redo => {
                self.commit_knobs(effects);
                self.notice = self.play.redo(effects);
            }
            Command::NewSong => self.new_song(effects),
            Command::OpenSong => self.open_song(effects),
            Command::SaveSong => self.save_song(effects),
            Command::AnswerSongDialog { dialog, answer } => {
                self.answer_song_dialog(dialog, answer, effects);
            }
            Command::SelectNotes { take, notes, mode } => {
                self.play.select_notes(take, notes, mode);
            }
            Command::SelectAllNotes => self.play.select_all_notes(),
            Command::ClearNoteSelection => self.play.clear_note_selection(),
            Command::AddNote {
                take,
                start,
                length,
                key,
                velocity,
            } => {
                let note = Note {
                    from: None,
                    start,
                    length,
                    key,
                    velocity,
                    made: meloet_model::Made::New,
                };
                self.notice = self.play.add_note(take, note, effects);
            }
            Command::MoveNotes {
                take,
                notes,
                ticks,
                keys,
                copy,
            } => {
                self.notice = self
                    .play
                    .move_notes(take, &notes, ticks, keys, copy, effects);
            }
            Command::ResizeNotes {
                take,
                notes,
                edge,
                ticks,
            } => {
                self.notice = self.play.resize_notes(take, &notes, edge, ticks, effects);
            }
            Command::DeleteNotes { take, notes } => self.play.delete_notes(take, &notes, effects),
            Command::ChangeVelocity { take, notes, delta } => {
                self.play.change_velocity(take, &notes, delta, effects);
            }
            Command::CopyNotes { take, notes } => self.play.copy_notes(take, &notes),
            Command::CutNotes { take, notes } => self.play.cut_notes(take, &notes, effects),
            Command::PasteNotes { at } => self.notice = self.play.paste_notes(at, effects),
            Command::AddNotes {
                take,
                start,
                length,
                keys,
                velocity,
            } => {
                self.notice = self
                    .play
                    .add_notes(take, (start, length), &keys, velocity, effects);
            }
            Command::SetGrid { division, triplet } => self.play.set_grid(division, triplet),
            Command::SetMusicalScale {
                root,
                mode,
                lock,
                highlight,
            } => {
                self.play.set_musical_scale(root, mode, lock, highlight);
            }
            Command::SetQuantize {
                division,
                triplet,
                strength,
                swing,
                align,
            } => self.play.set_quantize(QuantizeSettings {
                division,
                triplet,
                strength,
                swing,
                align,
            }),
            Command::Audition { keys, velocity } => {
                if can_play && !keys.is_empty() {
                    self.loading_said = self.play.target_loading();
                }
                self.play.audition(&keys, velocity, can_play, effects);
            }
            Command::AuditionOff => self.play.audition_off(can_play, effects),
            Command::Quantize { take, notes } => {
                if let Some(n) = self.play.quantize(take, &notes, effects) {
                    self.notice = Some(n);
                }
            }
            Command::Unquantize { take, notes } => self.play.unquantize(take, &notes, effects),
            Command::SetNotesField {
                take,
                notes,
                field,
                value,
            } => self
                .play
                .set_notes_field(take, &notes, field, value, effects),
            Command::MatchVelocity { take, notes, value } => {
                if let Some(n) = self.play.match_velocity(take, &notes, value, effects) {
                    self.notice = Some(n);
                }
            }
            Command::MatchLength { take, notes, value } => {
                if let Some(n) = self.play.match_length(take, &notes, value, effects) {
                    self.notice = Some(n);
                }
            }
            Command::SelectControls { take, points, mode } => {
                self.play.select_controls(take, points, mode);
            }
            Command::AddControl {
                take,
                tick,
                control,
                value,
            } => self.play.add_control(take, tick, control, value, effects),
            Command::MoveControls {
                take,
                points,
                ticks,
                value,
            } => self
                .play
                .move_controls(take, &points, ticks, value, effects),
            Command::DeleteControls { take, points } => {
                self.play.delete_controls(take, &points, effects);
            }
            Command::MoveClips {
                clips,
                ticks,
                tracks,
                copy,
            } => {
                if let Some(n) = self.play.move_clips(&clips, ticks, tracks, copy, effects) {
                    self.notice = Some(n);
                }
            }
            Command::DuplicateClips { clips } => {
                if let Some(n) = self.play.duplicate_clips(&clips, effects) {
                    self.notice = Some(n);
                }
            }
            Command::TrimClip { clip, edge, ticks } => {
                self.play.trim_clip(clip, edge, ticks, effects);
            }
            Command::RejectValue { field, kept, range } => {
                self.notice = Some(StatusMessage::ValueRejected { field, kept, range });
            }
            Command::ClampValue {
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
            Command::DiscardRecovered => self.discard_recovered(effects),
            Command::ShowRecoveryFile => self.show_recovery_file(effects),
            Command::ShelfSelectSound { sound } => match sound {
                Some(SoundRef::Builtin { instrument }) => {
                    let instrument = Some(instrument);
                    return self.command(Command::ShelfSelect { instrument }, effects);
                }
                Some(SoundRef::Sampler { id }) => {
                    if self.bands.side_is_open(SidePanel::Shelf) {
                        let found = self.play.sampler_by_id(id);
                        self.play.shelf_select_sound(found, effects);
                    }
                }
                Some(SoundRef::Outside { port }) => {
                    if self.bands.side_is_open(SidePanel::Shelf) {
                        let found = self.outside_instrument(&port);
                        self.play.shelf_select_sound(found, effects);
                    }
                }
                // A sound the shelf does not have is no row: as `ShelfCancel`.
                sound => {
                    if self.bands.side_is_open(SidePanel::Shelf) {
                        let found = sound.and_then(|s| self.catalog.instrument(&s));
                        (self.play).shelf_select_sound(found.map(|(i, _)| i), effects);
                    }
                }
            },
            Command::PlaySampleOf { sound } => match sound {
                SoundRef::Builtin { instrument } => {
                    return self.command(Command::PlaySample { instrument }, effects);
                }
                SoundRef::Outside { port } => {
                    if self.bands.side_is_open(SidePanel::Shelf)
                        && let Some(instrument) = self.outside_instrument(&port)
                    {
                        let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                        let latency_us = (ms * 1000.0) as u64;
                        let group = instrument.group();
                        (self.play)
                            .play_sample_of(instrument, group, can_play, latency_us, effects);
                    }
                }
                SoundRef::Sampler { id } => {
                    if self.bands.side_is_open(SidePanel::Shelf)
                        && let Some(instrument) = self.play.sampler_by_id(id)
                    {
                        let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                        let latency_us = (ms * 1000.0) as u64;
                        let group = instrument.group();
                        (self.play)
                            .play_sample_of(instrument, group, can_play, latency_us, effects);
                    }
                }
                sound => {
                    if self.bands.side_is_open(SidePanel::Shelf)
                        && let Some((instrument, group)) = self.catalog.instrument(&sound)
                    {
                        let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                        let latency_us = (ms * 1000.0) as u64;
                        (self.play)
                            .play_sample_of(instrument, group, can_play, latency_us, effects);
                    }
                }
            },
            Command::ToggleFavoriteSound { sound } => match sound {
                SoundRef::Builtin { instrument } => {
                    return self.command(Command::ToggleFavorite { instrument }, effects);
                }
                sound => {
                    if self.catalog.toggle_sound(sound) {
                        effects.push(Effect::SaveSettings(self.settings()));
                    }
                }
            },
            Command::ToggleFavoriteEffect { effect } => {
                if self.catalog.toggle_effect(effect) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ShelfChooseEffect { effect } => match effect {
                Some(EffectRef::Plugin { key }) => {
                    if self.bands.side_is_open(SidePanel::Shelf) {
                        let found = (self.catalog).plugin(&key, meloet_plugin::PluginRole::Effect);
                        self.play.shelf_choose_plugin(found.map(|f| f.plugin));
                    }
                }
                Some(EffectRef::Builtin { effect }) => {
                    let effect = Some(effect);
                    return self.command(Command::ShelfSelectEffect { effect }, effects);
                }
                None => return self.command(Command::ShelfSelectEffect { effect: None }, effects),
            },
            Command::AddSf2 => {
                if !self.play.busy() {
                    effects.push(Effect::PickSf2);
                }
            }
            Command::AddSfz => {
                if !self.play.busy() {
                    effects.push(Effect::PickSfz);
                }
            }
            Command::CancelFileDrop => {
                if self.file_drop.take().is_some() {
                    self.drop_cancelled = true;
                }
            }
            Command::RemoveMissing { missing } => {
                // Only what a notice names: what this PC has is taken out in the usual ways.
                let doc = &self.play.song().doc;
                let notices = added::missing(doc, &self.library_view(), self.plugins.home());
                let named = notices.iter().any(|notice| match (notice, &missing) {
                    (MissingView::Sf2 { file, .. }, MissingRef::Sf2 { file: f }) => file == f,
                    (MissingView::Plugin { key, .. }, MissingRef::Plugin { key: k }) => key == k,
                    (MissingView::Sfz { file, .. }, MissingRef::Sfz { file: f }) => file == f,
                    _ => false,
                });
                let missing = match &missing {
                    MissingRef::Sf2 { file } => Missing::Sf2(file),
                    MissingRef::Sfz { file } => Missing::Sfz(file),
                    MissingRef::Plugin { key } => Missing::Plugin(key),
                    MissingRef::Audio { audio } => {
                        self.remove_missing_audio(*audio, effects);
                        return None;
                    }
                };
                if named {
                    self.play.remove_missing(missing, effects);
                }
            }
            Command::SetClick {
                volume_db,
                sound,
                when,
                commit,
            } => {
                if self.play.set_click(volume_db, sound, when, commit, effects) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ScaleVelocity {
                take,
                notes,
                percent,
            } => {
                if let Some(n) = self.play.scale_velocity(take, &notes, percent, effects) {
                    self.notice = Some(n);
                }
            }
            Command::RampVelocity {
                take,
                notes,
                from,
                to,
            } => {
                if let Some(n) = self.play.ramp_velocity(take, &notes, from, to, effects) {
                    self.notice = Some(n);
                }
            }
            Command::RandomVelocity {
                take,
                notes,
                amount,
                seed,
            } => {
                if let Some(n) = self
                    .play
                    .random_velocity(take, &notes, amount, seed, effects)
                {
                    self.notice = Some(n);
                }
            }
            Command::ShapeNotes { take, notes, shape } => {
                self.play.shape_notes(take, &notes, shape, effects);
            }
            Command::Legato { take, notes } => {
                if let Some(n) = self.play.legato(take, &notes, effects) {
                    self.notice = Some(n);
                }
            }
            Command::AddNotesAt { take, notes } => {
                self.notice = self.play.add_notes_at(take, &notes, effects);
            }
            Command::DuplicateTrack { track } => {
                if let Some(n) = self.play.duplicate_track(track, effects) {
                    self.notice = Some(n);
                }
            }
            Command::OpenRecent { id } => self.open_recent(id, effects),
            Command::ClearRecent => self.clear_recent(effects),
            Command::NormalizeClips { clips } => self.ask_clip_work(&clips, false, effects),
            Command::ReverseClips { clips } => self.ask_clip_work(&clips, true, effects),
            Command::OpenUserGuide => {
                let url = match self.language() {
                    meloet_protocol::Language::Ja => USER_GUIDE_URL,
                    meloet_protocol::Language::En => USER_GUIDE_URL_EN,
                };
                effects.push(Effect::OpenUrl(url.to_string()));
            }
            Command::SetCheckUpdates { on } => self.set_check_updates(on, effects),
            Command::OpenReleasePage => self.open_release_page(effects),
            Command::DismissNewVersion => self.dismiss_new_version(),

            Command::SetArp { track, arp } => self.play.set_arp(track, arp, effects),

            Command::SetSpectrum { on } if on == self.spectrum => {}
            Command::SetSpectrum { on } => {
                self.spectrum = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }

            Command::SetMonoListen { on } if on == self.mono_listen => {}
            Command::SetMonoListen { on } => {
                self.mono_listen = on;
                effects.push(Effect::MonoListen(on));
                if on {
                    self.notice = Some(StatusMessage::MonoListening);
                }
            }

            Command::BounceToAudio { clips } => self.bounce_clips(&clips, effects),
            Command::BounceTrack { track } => self.bounce_whole_track(track, effects),
            Command::CancelBounce => self.cancel_bounce(effects),

            Command::SetComp { clip, span, pieces } => {
                self.play.set_comp(clip, span, &pieces, effects);
            }
            Command::ClearComp { clip } => self.play.clear_comp(clip, effects),
            Command::FixPitch {
                clip,
                take,
                blobs,
                change,
            } => self.play.fix_pitch(clip, take, &blobs, change, effects),
            Command::SetPitchMethod { clip, method } => {
                self.play.set_pitch_method(clip, method, effects)
            }

            // A setting, not a step; the screen loads itself again in the new language.
            Command::SetLanguage { language } => {
                if language != self.language() && !self.play.busy() {
                    self.language = Some(language);
                    self.play.set_names(crate::language::names(language), false);
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }

            Command::SetLyricsLane { on } if on == self.lyrics.lane => {}
            Command::SetLyricsLane { on } => {
                self.lyrics.lane = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::SetLyricsBig { on } if on == self.lyrics.big => {}
            Command::SetLyricsBig { on } => {
                self.lyrics.big = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::SetTuner { on } if on == self.tuner => {}
            Command::SetTuner { on } => {
                self.tuner = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::SetStepInput { on } => self.play.set_step_input(on),
            Command::StepPlayLine { forward } => self.play.step_play_line(forward, effects),
            Command::LearnKnob { target } => self.learn_knob(target, effects),
            Command::CancelKnobLearn => self.cancel_knob_learn(),
            Command::RemoveKnobTie { channel, cc } => {
                self.play.remove_knob_tie(channel, cc, effects);
            }
            Command::GroupTracks { tracks } => self.play.group_tracks(&tracks, effects),
            Command::UngroupFolder { folder } => self.play.ungroup_folder(folder, effects),
            Command::PlaceTrack { track, to, folder } => {
                self.play.place_track(track, to, folder, effects);
            }
            Command::RenameFolder { folder, name } => {
                self.play.rename_folder(folder, &name, effects);
            }
            Command::FoldFolder { folder, folded } => self.play.fold_folder(folder, folded),
            Command::ToggleFolderMute { folder } => self.play.toggle_folder_mute(folder, effects),
            Command::ToggleFolderSolo { folder } => self.play.toggle_folder_solo(folder),
            Command::ExportSettings => self.export_settings(effects),
            Command::ImportSettings => self.import_settings(effects),
            Command::ImportMidi => self.import_midi(effects),
            Command::AnswerMidiImport { ask, take_timeline } => {
                self.answer_midi_import(ask, take_timeline, effects);
            }
            Command::CancelMidiImport => {
                self.cancel_midi_import();
            }
            Command::SetBandSizes { sizes } => {
                let mut changed = false;
                for size in sizes {
                    changed |= (self.bands).choose(band_of(size.band), size.size.map(f64::from));
                }
                if changed {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::SetChordsLane { on } if on == self.chords_lane => {}
            Command::SetChordsLane { on } => {
                self.chords_lane = on;
                effects.push(Effect::SaveSettings(self.settings()));
            }
            Command::SetShortcut { id, key } => {
                if self.shortcuts.set(&id, key.as_deref()) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ResetShortcuts => {
                if self.shortcuts.reset() {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ShowWarp { on } => self.play.show_warp(on),
            Command::MoveWarpMarker {
                clip,
                take,
                onset,
                tick,
            } => self.play.move_warp_marker(clip, take, onset, tick, effects),
            Command::SnapOnsets { clip, take, grid } => {
                self.play.snap_onsets(clip, take, grid, effects)
            }
            Command::ClearWarp { clip, take } => self.play.clear_warp(clip, take, effects),
            Command::MoveVoiceBlobs {
                clip,
                take,
                blobs,
                part,
                anchor,
                tick,
            } => (self.play).move_voice_blobs(clip, take, &blobs, part, anchor, tick, effects),
            Command::SnapVoiceBlobs {
                clip,
                take,
                blobs,
                grid,
            } => (self.play).snap_voice_blobs(clip, take, &blobs, grid, effects),
            Command::AlignVoiceBlobs { clip, take, blobs } => {
                self.play.align_voice_blobs(clip, take, &blobs, effects)
            }
            Command::SetVoiceLead { track } => self.play.set_voice_lead(track),
            Command::HearProposal { proposal, parts } => {
                self.play.hear_proposal(proposal, &parts);
            }
            Command::HearProposalSong => self.play.hear_proposal_song(),
            Command::EndHearProposal => {
                self.play.end_hear_proposal();
            }
            Command::AcceptProposal { proposal, parts } => {
                // The one place where parts of an AI's proposal become a step (made as the
                // AI link's, inside). What comes back names the proposal, the parts and the
                // song before the step.
                let _taken = self.play.accept_proposal(proposal, &parts, effects);
            }
            Command::DropProposals { proposal } => self.play.drop_proposals(proposal),
            Command::SetReplay { on } => {
                if self.play.replay() != on && self.play.set_replay(on) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::ReplayPlayed => self.notice = self.play.replay_played(effects),
            Command::SetFrozen { track, on } => self.set_frozen(track, on, effects),
            Command::EndStandIn { track } => self.play.end_stand_in(track),
            Command::AddMaterialFolder => self.add_material_folder(effects),
            Command::RemoveMaterialFolder { folder } => {
                self.remove_material_folder(folder, effects);
            }
            Command::RescanMaterials => self.rescan_materials(effects),
            Command::SelectMaterial { material } => self.choose_material(material, effects),
            Command::StopMaterial => self.stop_material(effects),
            Command::PlaceMaterial { material, at } => self.place_material(material, at, effects),
            Command::ToggleMaterialStar { material } => {
                self.toggle_material_star(material, effects);
            }
            Command::AddLevelPoint { clip, tick, db } => {
                self.play.add_level_point(clip, tick, db, effects);
            }
            Command::MoveLevelPoint {
                clip,
                from,
                tick,
                db,
            } => self.play.move_level_point(clip, from, tick, db, effects),
            Command::DeleteLevelPoint { clip, tick } => {
                self.play.delete_level_point(clip, tick, effects);
            }
            Command::ClearLevel { clip } => self.play.clear_level(clip, effects),
            Command::EvenLevel { clip, ask } => self.even_level(clip, ask, effects),
            Command::MakeSampler { clip, layout } => {
                let (said, made) = self.play.make_sampler_of_clip(clip, layout, effects);
                self.sampler_answer(said, made, effects);
            }
            Command::MakeSamplerFromFile { layout } => {
                self.make_sampler_from_file(layout, effects);
            }
            Command::SetSamplerLayout { track, layout } => {
                self.say(|p| p.set_sampler_layout(track, layout, effects));
            }
            Command::SetSamplerKeys { track, keys } => {
                self.play.set_sampler_keys(track, &keys, effects);
            }
            Command::MakeHarmony { clip, take, kind } => {
                self.say(|p| p.make_harmony(clip, take, kind, effects));
            }
            Command::SetEqSpectrum { on } => {
                if on != self.eq_spectrum {
                    self.eq_spectrum = on;
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            Command::RemoveAddedFile { file } => self.remove_added(file, effects),
            Command::ConfirmRemoveAddedFile { file } => self.confirm_remove_added(file, effects),
            Command::CancelRemoveAddedFile => {
                self.cancel_remove_added();
            }
            Command::KeepTemplate { from, name } => {
                self.say(|p| p.keep_template(from, &name, effects));
            }
            Command::AddTrackFromTemplate { id } => self.say(|p| p.add_track_from(id, effects)),
            Command::PutEffectChain { id, strip } => {
                self.say(|p| p.put_effect_chain(id, strip, effects));
            }
            Command::NewSongFromTemplate { id } => self.new_song_from(id, effects),
            Command::DeleteTemplate { id } => self.play.delete_template(id, effects),
            Command::CompareTake { clip, number } => {
                self.play.compare_take(clip, number);
            }
            Command::TakeFromTake {
                take,
                other,
                mine,
                theirs,
            } => self
                .play
                .take_from_take(take, other, &mine, &theirs, effects),
            Command::MedianTake { take, numbers } => {
                self.play.median_take(take, &numbers, effects);
            }
            Command::SetGroove { choice, velocity } => self.play.set_groove(choice, velocity),
            Command::ExtractGroove { clip } => self.play.extract_groove(clip, effects),
            Command::DeleteGroove { id } => self.play.delete_groove(id, effects),
            Command::SetGrooveParent { track } => self.play.set_groove_parent(track, effects),
            Command::OpenAiRecord => self.open_ai_record(),
            Command::CloseAiRecord => self.close_ai_record(),
            Command::SetAiNoteOnExport { on } => self.set_ai_note_on_export(on),
            Command::SetSingGuide { guide } => self.play.set_sing_guide(guide),
            Command::OpenRetakeList { track } => self.play.open_retake_list(track),
            Command::CloseRetakeList => self.play.close_retake_list(),
            Command::RetakeLine { line, record } => {
                self.retake_line(line, record, can_play, effects)
            }
            Command::SetKeepHabit { keep } => self.play.set_keep_habit(keep),
            Command::KeepMacro { steps, name } => {
                self.notice = self.play.keep_macro(&steps, &name, effects);
            }
            Command::RunMacro { name } => self.run_macro(&name, effects),
            Command::DeleteMacro { name } => self.delete_macro(&name, effects),
            Command::OpenTakeTable { clip } => self.play.open_take_table(clip),
            Command::CloseTakeTable => {
                self.play.close_take_table(effects);
            }
            Command::HearTakeLine { clip, from, take } => {
                self.play
                    .hear_take_line(clip, from, take, can_play, effects);
            }
            Command::FixPedal { take, spots } => self.play.fix_pedal(take, &spots, effects),
            Command::SetEarCopy { on } => self.set_ear_copy(on),
            Command::SetEarSource { source } => self.set_ear_source(source),
            Command::SetEarSpeed { percent } => self.set_ear_speed(percent),
            Command::SetEarFocus { focus } => self.set_ear_focus(focus),
            Command::PlayEarCopy { on } => self.play_ear_copy(on, can_play),
            Command::SetOutside {
                track,
                channel,
                early_ms,
            } => self.play.set_outside(track, channel, early_ms, effects),
            Command::SetMidiClock { port } => self.set_midi_clock(port, effects),
            Command::PrepareOutsideRecording { track } => {
                if let Some(said) = self.play.prepare_outside_recording(track, effects) {
                    self.notice = Some(said);
                }
            }
            Command::PointForAi { note } => self.point_for_ai(&note),
            Command::ClearAiPoint => self.clear_ai_point(),
        }
        None
    }
}
