//! 「設定ごとお気に入りに…」 of a plugin in a slot, and the rows of the shelf that bring it
//! back (round 13, P11). Keeping asks the plugin for the state it has now (what its window
//! changed may not be in the song yet); one that cannot say is kept with the song's state.
//! Choosing a row is choosing the plugin's own row with the kept state: the plugin is loaded
//! with it, so the state is in before the plugin sounds. Nothing here changes the song.

use std::sync::Arc;

use meloet_model::{InstrumentRef, PluginPlace, PluginRef};
use meloet_plugin::PluginRole;
use meloet_protocol::{PluginSlotRef, SoundRef, StatusMessage};

use super::Play;
use super::shelf::Chosen;
use crate::plugin_favorites::{PluginFavorites, category_of, name_of};
use crate::state::{Effect, PluginAsk, StateAsk};

#[derive(Debug, Default)]
pub(super) struct Favorites {
    kept: PluginFavorites,
    serial: u64,
    /// Plugins asked for their state, to be kept once they answer.
    waiting: Vec<Waiting>,
}

#[derive(Debug)]
struct Waiting {
    serial: u64,
    ticket: u64,
    name: String,
    category: Option<String>,
    role: PluginRole,
    /// With the state the song has for it: what is kept when the plugin cannot say.
    plugin: Arc<PluginRef>,
}

impl Play {
    pub fn set_plugin_favorites(&mut self, kept: PluginFavorites) {
        self.favorites.kept = kept;
    }

    pub fn plugin_favorites(&self) -> &PluginFavorites {
        &self.favorites.kept
    }

    fn favorites_changed(&self, effects: &mut Vec<Effect>) {
        effects.push(Effect::SavePluginFavorites(Box::new(
            self.favorites.kept.clone(),
        )));
    }

    /// `KeepPluginFavorite`. Returns the notice when it is kept at once; a plugin that
    /// sounds says its state first, and [`Play::favorite_state_said`] keeps it.
    pub fn keep_favorite(
        &mut self,
        slot: PluginSlotRef,
        name: &str,
        category: Option<&str>,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let name = name_of(name)?;
        let category = category.and_then(category_of);
        let place = Self::slot_place(slot);
        let song = self.doc().plugin(place)?;
        let role = match place {
            PluginPlace::Instrument(_) => PluginRole::Instrument,
            PluginPlace::Insert(..) => PluginRole::Effect,
        };
        let plugin = Arc::new(
            PluginRef::new(&song.key, &song.name, &song.vendor, &song.path)
                .with_state(song.state.clone()),
        );
        let ticket = (self.spot_of(place).and_then(|spot| self.plugs.at(spot)))
            .filter(|plug| plug.sounds() && plug.plugin.key == plugin.key)
            .map(|plug| plug.ticket);
        let Some(ticket) = ticket else {
            return Some(self.keep_now(name, category, role, plugin, effects));
        };
        self.favorites.serial += 1;
        let serial = self.favorites.serial;
        self.favorites.waiting.push(Waiting {
            serial,
            ticket,
            name,
            category,
            role,
            plugin,
        });
        effects.push(Effect::AskPlugin {
            ticket,
            ask: PluginAsk::State(StateAsk::Favorite(serial)),
        });
        None
    }

    /// The answer to the ask of [`Play::keep_favorite`]: the state is kept.
    pub(super) fn favorite_state_said(
        &mut self,
        ticket: u64,
        serial: u64,
        state: Option<Arc<[u8]>>,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let waiting = &mut self.favorites.waiting;
        let at = (waiting.iter()).position(|w| w.serial == serial && w.ticket == ticket)?;
        let w = waiting.remove(at);
        let plugin = match state {
            Some(state) => Arc::new(w.plugin.with_state(state)),
            None => w.plugin,
        };
        Some(self.keep_now(w.name, w.category, w.role, plugin, effects))
    }

    fn keep_now(
        &mut self,
        name: String,
        category: Option<String>,
        role: PluginRole,
        plugin: Arc<PluginRef>,
        effects: &mut Vec<Effect>,
    ) -> StatusMessage {
        self.favorites
            .kept
            .add(name.clone(), category, role, plugin);
        self.favorites_changed(effects);
        StatusMessage::PluginFavoriteKept { name }
    }

    /// `RenamePluginFavorite`.
    pub fn rename_favorite(&mut self, id: u32, name: &str, effects: &mut Vec<Effect>) {
        if let Some(name) = name_of(name)
            && self.favorites.kept.rename(id, name)
        {
            self.favorites_changed(effects);
        }
    }

    /// `SetPluginFavoriteCategory`.
    pub fn set_favorite_category(
        &mut self,
        id: u32,
        category: Option<&str>,
        effects: &mut Vec<Effect>,
    ) {
        let category = category.and_then(category_of);
        if self.favorites.kept.set_category(id, category) {
            self.favorites_changed(effects);
        }
    }

    /// `RenamePluginFavoriteCategory`.
    pub fn rename_favorite_category(&mut self, from: &str, to: &str, effects: &mut Vec<Effect>) {
        if let Some(to) = category_of(to)
            && self.favorites.kept.rename_category(from, to)
        {
            self.favorites_changed(effects);
        }
    }

    /// `DeletePluginFavorite`. A row that was chosen stays tried or chosen, as its plugin.
    pub fn delete_favorite(&mut self, id: u32, effects: &mut Vec<Effect>) {
        if self.favorites.kept.remove(id) {
            self.favorites_changed(effects);
        }
    }

    /// `ShelfChooseFavorite`, with `plugin` as the shelf has it and the kept state: tried as
    /// its row would be among the instruments, or chosen among the effects.
    pub fn shelf_choose_favorite(
        &mut self,
        id: u32,
        plugin: Arc<PluginRef>,
        effects: &mut Vec<Effect>,
    ) {
        let Some(role) = self.favorites.kept.get(id).map(|f| f.role) else {
            return;
        };
        match role {
            PluginRole::Instrument => {
                let instrument = InstrumentRef::Plugin(plugin.clone());
                self.shelf_select_sound(Some(instrument), effects);
            }
            PluginRole::Effect => self.shelf_choose_plugin(Some(plugin.clone())),
        }
        self.shelf.favorite = Some((id, plugin));
    }

    /// The favorite whose row is the chosen one: its plugin is the one tried, chosen, or
    /// that could not be loaded.
    pub(super) fn picked_favorite(&self) -> Option<u32> {
        let (id, plugin) = self.shelf.favorite.as_ref()?;
        self.favorites.kept.get(*id)?;
        let picked = match (&self.shelf.trial, &self.shelf.effect) {
            (Some(InstrumentRef::Plugin(p)), _) => Arc::ptr_eq(p, plugin),
            (Some(_), _) | (None, Some(Chosen::Builtin(_))) => false,
            (None, Some(Chosen::Plugin(p))) => Arc::ptr_eq(p, plugin),
            (None, None) => (self.shelf.unreadable.as_ref())
                .is_some_and(|u| matches!(u, SoundRef::Plugin { key } if **key == *plugin.key)),
        };
        picked.then_some(*id)
    }
}

#[cfg(test)]
mod tests;
