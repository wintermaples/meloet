use meloet_protocol::ShelfCommand;

use super::*;

impl Model {
    pub(super) fn shelf_command(
        &mut self,
        command: ShelfCommand,
        can_play: bool,
        effects: &mut Vec<Effect>,
    ) {
        match command {
            ShelfCommand::ToggleFavorite { instrument } => {
                let favorite = instruments::builtin_of(instrument);
                if !self.favorites.contains(&favorite) {
                    self.favorites.push(favorite);
                } else {
                    self.favorites.retain(|&f| f != favorite);
                }
                effects.push(Effect::SaveSettings(self.settings()));
            }
            ShelfCommand::OpenShelf { mode } => {
                if self.play.open_shelf(mode, effects) {
                    self.bands.show_side(SidePanel::Shelf);
                }
            }
            ShelfCommand::ShelfSelect { instrument } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    self.play.shelf_select(instrument, effects);
                }
            }
            ShelfCommand::ShelfConfirm => {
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
            ShelfCommand::ShelfSelectEffect { effect } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    self.play.shelf_select_effect(effect);
                }
            }
            // Protocol 27: accepted, and nothing yet (docs/architecture.md 23-7).
            ShelfCommand::FetchPack | ShelfCommand::PackLater | ShelfCommand::StopPackFetch => {
                self.pack_command(command, effects);
            }
            ShelfCommand::ShelfCancel => {
                self.play.end_audition(effects);
                self.play.forget_unreadable();
                self.choose_material(None, effects);
            }
            ShelfCommand::PlaySample { instrument } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    let ms = self.audio_view().latency_ms.unwrap_or(0.0);
                    let latency_us = (ms * 1000.0) as u64;
                    self.play
                        .play_sample(instrument, can_play, latency_us, effects);
                }
            }
            ShelfCommand::StopSample => self.play.stop_sample(effects),
            ShelfCommand::ShelfSelectSound { sound } => match sound {
                Some(SoundRef::Builtin { instrument }) => {
                    let instrument = Some(instrument);
                    self.command(
                        Command::Shelf(ShelfCommand::ShelfSelect { instrument }),
                        effects,
                    );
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
            ShelfCommand::PlaySampleOf { sound } => match sound {
                SoundRef::Builtin { instrument } => {
                    self.command(
                        Command::Shelf(ShelfCommand::PlaySample { instrument }),
                        effects,
                    );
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
            ShelfCommand::ToggleFavoriteSound { sound } => match sound {
                SoundRef::Builtin { instrument } => {
                    self.command(
                        Command::Shelf(ShelfCommand::ToggleFavorite { instrument }),
                        effects,
                    );
                }
                sound => {
                    if self.catalog.toggle_sound(sound) {
                        effects.push(Effect::SaveSettings(self.settings()));
                    }
                }
            },
            ShelfCommand::ToggleFavoriteEffect { effect } => {
                if self.catalog.toggle_effect(effect) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            ShelfCommand::ShelfChooseEffect { effect } => match effect {
                Some(EffectRef::Plugin { key }) => {
                    if self.bands.side_is_open(SidePanel::Shelf) {
                        let found = (self.catalog).plugin(&key, meloet_plugin::PluginRole::Effect);
                        self.play.shelf_choose_plugin(found.map(|f| f.plugin));
                    }
                }
                Some(EffectRef::Builtin { effect }) => {
                    let effect = Some(effect);
                    self.command(
                        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
                        effects,
                    );
                }
                None => {
                    self.command(
                        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect: None }),
                        effects,
                    );
                }
            },
            ShelfCommand::AddSf2 => {
                if !self.play.busy() {
                    effects.push(Effect::PickSf2);
                }
            }
            ShelfCommand::AddSfz => {
                if !self.play.busy() {
                    effects.push(Effect::PickSfz);
                }
            }
            ShelfCommand::AddMaterialFolder => self.add_material_folder(effects),
            ShelfCommand::RemoveMaterialFolder { folder } => {
                self.remove_material_folder(folder, effects);
            }
            ShelfCommand::RescanMaterials => self.rescan_materials(effects),
            ShelfCommand::SelectMaterial { material } => self.choose_material(material, effects),
            ShelfCommand::StopMaterial => self.stop_material(effects),
            ShelfCommand::PlaceMaterial { material, at } => {
                self.place_material(material, at, effects)
            }
            ShelfCommand::ToggleMaterialStar { material } => {
                self.toggle_material_star(material, effects);
            }
            ShelfCommand::MakeSampler { clip, layout } => {
                let (said, made) = self.play.make_sampler_of_clip(clip, layout, effects);
                self.sampler_answer(said, made, effects);
            }
            ShelfCommand::MakeSamplerFromFile { layout } => {
                self.make_sampler_from_file(layout, effects);
            }
            ShelfCommand::SetSamplerLayout { track, layout } => {
                self.say(|p| p.set_sampler_layout(track, layout, effects));
            }
            ShelfCommand::SetSamplerKeys { track, keys } => {
                self.play.set_sampler_keys(track, &keys, effects);
            }
            ShelfCommand::RemoveAddedFile { file } => self.remove_added(file, effects),
            ShelfCommand::ConfirmRemoveAddedFile { file } => {
                self.confirm_remove_added(file, effects)
            }
            ShelfCommand::CancelRemoveAddedFile => {
                self.cancel_remove_added();
            }
        }
    }
}
