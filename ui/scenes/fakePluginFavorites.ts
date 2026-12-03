// For the fake: plugins kept with their settings as favorites, as Rust's `play/plugin_favorites.rs` and
// `crates/meloet-core/src/plugin_favorites.rs` keep them (the fake keeps them for as long as the page lives, with no state:
// it has no plugins). None of the intents is a step.

import type { FakeState } from "./fake";
import { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX } from "../src/bridge/types";
import type { Change, Command, PluginFavoriteView, PluginFavoritesView, PluginRole, PluginSlotRef, ShelfView, StatusMessage } from "../src/bridge/types";

/** As Rust's `plugin_favorites::name_of`. */
function textOf(text: string, max: number): string | null {
  const name = [...text.trim()].slice(0, max).join("").trimEnd();
  return name === "" ? null : name;
}

/** The categories in the order made, only the ones a favorite is in. */
function pruned(view: PluginFavoritesView): PluginFavoritesView {
  return { ...view, categories: view.categories.filter((c) => view.list.some((f) => f.category === c)) };
}

function made(view: PluginFavoritesView, category: string | null): PluginFavoritesView {
  return category === null || view.categories.includes(category) ? view : { ...view, categories: [...view.categories, category] };
}

type FakePlugin = { key: string; name: string; vendor: string; role: PluginRole; there: boolean };

function withFavorite(before: PluginFavoritesView, name: string, category: string | null, plugin: FakePlugin): PluginFavoritesView {
  const view = made(before, category);
  const id = Math.max(0, ...view.list.map((f) => f.id)) + 1;
  const format = plugin.key.startsWith("vst3:") ? "vst3" : plugin.key.startsWith("lv2:") ? "lv2" : null;
  const favorite: PluginFavoriteView = { id, name, category, role: plugin.role, key: plugin.key, format, plugin: plugin.name, vendor: plugin.vendor, there: plugin.there };
  return { ...view, list: [...view.list, favorite] };
}

/** For scenes: a favorite of a plugin of the library, or of one this PC does not have. */
export function fakeFavorite(state: FakeState, name: string, category: string | null, plugin: FakePlugin): void {
  state.library.favorites = withFavorite(state.library.favorites, name, category, plugin);
}

/** The plugin in the slot: its key, name and role. */
function slotPlugin(state: FakeState, slot: PluginSlotRef): { key: string; name: string; role: PluginRole } | null {
  if (slot.kind === "instrument") {
    const sound = state.song.tracks.find((t) => t.id === slot.track)?.sound;
    return sound?.kind === "plugin" ? { key: sound.key, name: sound.name, role: "instrument" } : null;
  }
  const strip = slot.insert.strip;
  const slots =
    strip.kind === "track"
      ? state.song.tracks.find((t) => t.id === strip.id)?.slots
      : strip.kind === "return"
        ? state.song.returns.find((r) => r.bus === strip.bus)?.slots
        : state.song.master.slots;
  const effect = slots?.[slot.insert.slot]?.effect;
  return effect?.kind === "plugin" ? { key: effect.key, name: effect.name, role: "effect" } : null;
}

/** What the commands that pick another row of the shelf do to the chosen favorite: it is no longer the chosen one. */
export function forgetPickedFavorite(command: Command, shelf: ShelfView): void {
  const picks = ["shelfSelect", "shelfSelectSound", "shelfChooseEffect", "shelfSelectEffect", "shelfCancel", "shelfConfirm", "openShelf"];
  if (picks.includes(command.type)) shelf.pickedFavorite = null;
}

/** The six intents of plugin favorites. null: not one of them. */
export function reduceP11(state: FakeState, command: Command): Change[] | null {
  let view = state.library.favorites;
  let notice: StatusMessage | null = null;
  let shelf: ShelfView | null = null;
  switch (command.type) {
    case "keepPluginFavorite": {
      const plugin = slotPlugin(state, command.slot);
      const name = textOf(command.name, PLUGIN_FAVORITE_NAME_MAX);
      if (!plugin || name === null) return [];
      const category = command.category === null ? null : textOf(command.category, PLUGIN_FAVORITE_CATEGORY_MAX);
      const library = state.library.plugins.find((r) => r.formats.some((f) => f.key === plugin.key));
      view = withFavorite(view, name, category, { ...plugin, vendor: library?.vendor ?? "", there: library !== undefined });
      notice = { id: "pluginFavoriteKept", name };
      break;
    }
    case "renamePluginFavorite": {
      const name = textOf(command.name, PLUGIN_FAVORITE_NAME_MAX);
      if (name === null) return [];
      view = { ...view, list: view.list.map((f) => (f.id === command.id ? { ...f, name } : f)) };
      break;
    }
    case "setPluginFavoriteCategory": {
      const category = command.category === null ? null : textOf(command.category, PLUGIN_FAVORITE_CATEGORY_MAX);
      view = made(view, category);
      view = pruned({ ...view, list: view.list.map((f) => (f.id === command.id ? { ...f, category } : f)) });
      break;
    }
    case "renamePluginFavoriteCategory": {
      const { from } = command;
      const to = textOf(command.to, PLUGIN_FAVORITE_CATEGORY_MAX);
      if (to === null || to === from || !view.categories.includes(from)) return [];
      if (view.categories.includes(to)) {
        const moved = view.list.filter((f) => f.category === from).map((f) => ({ ...f, category: to }));
        view = { categories: view.categories.filter((c) => c !== from), list: [...view.list.filter((f) => f.category !== from), ...moved] };
      } else {
        view = { categories: view.categories.map((c) => (c === from ? to : c)), list: view.list.map((f) => (f.category === from ? { ...f, category: to } : f)) };
      }
      break;
    }
    case "deletePluginFavorite":
      view = pruned({ ...view, list: view.list.filter((f) => f.id !== command.id) });
      break;
    case "shelfChooseFavorite": {
      const f = view.list.find((x) => x.id === command.id);
      const mode = state.shelf.mode.kind;
      const effects = mode === "insertEffect" || mode === "replaceEffect";
      if (!f?.there || (f.role === "effect") !== effects) return [];
      const ref = { kind: "plugin" as const, key: f.key };
      shelf = structuredClone(state.shelf);
      if (effects) Object.assign(shelf, { chosenEffect: ref, selectedEffect: null });
      else Object.assign(shelf, { selectedSound: ref, selected: null, loading: null, loadingSound: null, unreadable: null });
      shelf.pickedFavorite = f.id;
      break;
    }
    default:
      return null;
  }
  const changes: Change[] = [];
  if (JSON.stringify(view) !== JSON.stringify(state.library.favorites)) changes.push({ section: "library", value: { ...state.library, favorites: view } });
  if (shelf) changes.push({ section: "shelf", value: shelf });
  if (notice) changes.push({ section: "status", value: { message: notice } });
  return changes;
}
