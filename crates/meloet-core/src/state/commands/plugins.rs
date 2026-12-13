use meloet_protocol::PluginsCommand;

use super::*;

impl Model {
    pub(super) fn plugins_command(&mut self, command: PluginsCommand, effects: &mut Vec<Effect>) {
        match command {
            PluginsCommand::RescanPlugins => self.plugins.rescan(effects),
            PluginsCommand::RetryStoppedPlugin { path, id } => {
                self.plugins.retry(&path, id, effects)
            }
            PluginsCommand::AddPluginPlace => effects.push(Effect::PickPluginPlace),
            PluginsCommand::RemovePluginPlace { path } => {
                if self.plugins.remove_place(&path, self.now_us, effects) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            PluginsCommand::OpenScanStopped => self.plugins.open_stopped(),
            PluginsCommand::CloseScanStopped => {
                self.plugins.close_stopped();
            }
            PluginsCommand::OpenPluginPlaces => {
                self.plugins.close_stopped();
                self.plugins.unfold_places();
                match &mut self.dialog {
                    Some(dialog) => dialog.advanced_open = true,
                    None => {
                        self.dialog = Some(SettingsDialogView {
                            draft_output: self.chosen.clone(),
                            advanced_open: true,
                        });
                    }
                }
            }
            PluginsCommand::TogglePluginPlaces => self.plugins.toggle_places(),
            PluginsCommand::ReloadPlugin { slot } => self.play.reload_plugin(slot, effects),
            // The engine hands the plugin back when the step takes it out of the song, and
            // it is let go of then.
            PluginsCommand::RemovePlugin { slot } => {
                if self.play.plugin_is_down(slot)
                    && let Some(n) = self.play.remove_plugin(slot, effects)
                {
                    self.notice = Some(n);
                }
            }
            PluginsCommand::UsePluginFormat { key } => {
                if self.catalog.use_format(&key) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            PluginsCommand::OpenPluginWindow { slot } => {
                self.play.open_plugin_window(slot, effects)
            }
            PluginsCommand::ClosePluginWindow { slot } => {
                self.play.close_plugin_window(slot, effects)
            }
            PluginsCommand::RaisePluginWindows => self.play.raise_plugin_windows(effects),
            PluginsCommand::KeepPluginFavorite {
                slot,
                name,
                category,
            } => {
                let category = category.as_deref();
                self.notice = self.play.keep_favorite(slot, &name, category, effects);
            }
            PluginsCommand::ShelfChooseFavorite { id } => {
                if self.bands.side_is_open(SidePanel::Shelf) {
                    let favorite = self.play.plugin_favorites().get(id);
                    let plugin = favorite.and_then(|f| {
                        let found = self.catalog.plugin(&f.plugin.key, f.role)?;
                        Some(Arc::new(found.plugin.with_state(f.plugin.state.clone())))
                    });
                    if let Some(plugin) = plugin {
                        self.play.shelf_choose_favorite(id, plugin, effects);
                    }
                }
            }
            PluginsCommand::RenamePluginFavorite { id, name } => {
                self.play.rename_favorite(id, &name, effects);
            }
            PluginsCommand::SetPluginFavoriteCategory { id, category } => {
                (self.play).set_favorite_category(id, category.as_deref(), effects);
            }
            PluginsCommand::DeletePluginFavorite { id } => self.play.delete_favorite(id, effects),
            PluginsCommand::RenamePluginFavoriteCategory { from, to } => {
                (self.play).rename_favorite_category(&from, &to, effects);
            }
            PluginsCommand::PlacePluginDrop { drop, track, tick } => {
                self.place_plugin_drop(drop, track, tick, effects);
            }
            PluginsCommand::AddStartupCommand { line, wine, wait_s } => {
                if self.startup.add(&line, wine, wait_s) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            PluginsCommand::SetStartupCommand {
                id,
                line,
                wine,
                wait_s,
            } => {
                if self.startup.set(id, &line, wine, wait_s) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            PluginsCommand::RemoveStartupCommand { id } => {
                if self.startup.remove(id, effects) {
                    effects.push(Effect::SaveSettings(self.settings()));
                }
            }
            PluginsCommand::RunStartupCommand { id } => self.startup.run(id, effects),
        }
    }
}
