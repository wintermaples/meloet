// Plugins kept with their settings as favorites (spec 3). Core keeps them
// (`LibraryView.favorites`) next to the settings; the screen keeps only whether the small window of 「設定ごとお気に入りに…」 or a
// name box (「名前を変える」, a new category) is open. None of the intents is a step.

import { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX, type Command, type PluginFavoriteView, type PluginFavoritesView, type PluginSlotRef } from "../../bridge";
import { t } from "../../text";
import type { MenuEntry } from "../../parts/menu/contextMenuState.svelte";
import type { BoxAt } from "../../parts/place";

/** As Rust's `plugin_favorites::name_of`: the spaces at the ends taken off, at most `max` characters; null when nothing is left. */
export function favoriteText(draft: string, max: number = PLUGIN_FAVORITE_NAME_MAX): string | null {
  const name = [...draft.trim()].slice(0, max).join("").trimEnd();
  return name === "" ? null : name;
}

/** 「（プラグイン） ・ 1」 with the first number no favorite is named with; the plugin's name is cut so the whole fits PLUGIN_FAVORITE_NAME_MAX. */
export function defaultFavoriteName(plugin: string, favorites: readonly PluginFavoriteView[]): string {
  const taken = new Set(favorites.map((f) => f.name));
  for (let number = 1; ; number++) {
    const suffix = t("favorite.defaultName", { plugin: "", number });
    const room = Math.max(0, PLUGIN_FAVORITE_NAME_MAX - [...suffix].length);
    const name = t("favorite.defaultName", { plugin: [...plugin].slice(0, room).join(""), number });
    if (!taken.has(name)) return name;
  }
}

export type FavoriteBoxKind =
  /** 「設定ごとお気に入りに…」 of the plugin in `slot`, named `plugin`, whose key is `key` (the window closes once another is there). */
  | { kind: "keep"; slot: PluginSlotRef; plugin: string; key: string }
  /** 「名前を変える」 of a favorite's row. */
  | { kind: "rename"; id: number; from: string }
  /** 「新しく作る…」 of 「カテゴリを変える ▸」. */
  | { kind: "category"; id: number }
  /** 「カテゴリの名前を変える」 of a category heading of the shelf, over the heading. */
  | { kind: "renameCategory"; from: string };

export const favoriteBox = $state({ open: null as (FavoriteBoxKind & { at: BoxAt }) | null });

export function openFavoriteBox(kind: FavoriteBoxKind, at: BoxAt): void {
  favoriteBox.open = { ...kind, at };
}

/** true if it closed (it was open). */
export function closeFavoriteBox(): boolean {
  if (!favoriteBox.open) return false;
  favoriteBox.open = null;
  return true;
}

/** The intent of 「残す」 (Enter) of the small window; null while the name is no name. `category` null is 「カテゴリなし」. */
export function keepCommand(slot: PluginSlotRef, name: string, category: string | null): Command | null {
  const kept = favoriteText(name);
  if (kept === null) return null;
  const made = category === null ? null : favoriteText(category, PLUGIN_FAVORITE_CATEGORY_MAX);
  return { type: "keepPluginFavorite", slot, name: kept, category: made };
}

/**
 * The row 「設定ごとお気に入りに…」 of the right-click menu of a plugin in a slot. The window opens where the menu was opened.
 * For a track's instrument it is the operation favorite.keep (on the selected track's instrument).
 */
export function keepFavoriteRow(slot: PluginSlotRef, plugin: { name: string; key: string }, usable: boolean, at: BoxAt): MenuEntry {
  const run = () => openFavoriteBox({ kind: "keep", slot, plugin: plugin.name, key: plugin.key }, at);
  return slot.kind === "instrument" ? { kind: "row", label: "favorite.keep", op: "favorite.keep", usable, run } : { kind: "row", label: "favorite.keep", usable, run };
}

/** The right-click menu of a favorite's row: 「名前を変える」, 「カテゴリを変える ▸」 (the categories, 「カテゴリなし」, 「新しく作る…」), 「消す」. */
export function favoriteRowMenu(favorite: PluginFavoriteView, view: PluginFavoritesView, send: (c: Command) => void, at: BoxAt): MenuEntry[] {
  const id = favorite.id;
  const move = (category: string | null): MenuEntry => ({
    kind: "row",
    label: category === null ? "favorite.noCategory" : "favorite.category",
    text: category ?? undefined,
    checked: favorite.category === category,
    usable: true,
    run: () => {
      if (favorite.category !== category) send({ type: "setPluginFavoriteCategory", id, category });
    },
  });
  const categories: MenuEntry[] = [
    ...view.categories.map(move),
    move(null),
    { kind: "separator" },
    { kind: "row", label: "favorite.newCategory", usable: true, run: () => openFavoriteBox({ kind: "category", id }, at) },
  ];
  return [
    { kind: "row", label: "favorite.rename", usable: true, run: () => openFavoriteBox({ kind: "rename", id, from: favorite.name }, at) },
    { kind: "row", label: "favorite.changeCategory", usable: true, sub: categories, run: () => {} },
    { kind: "separator" },
    { kind: "row", label: "favorite.delete", usable: true, run: () => send({ type: "deletePluginFavorite", id }) },
  ];
}

/** The intent of Enter in the name box of 「カテゴリの名前を変える」; null for no name or the name it has. */
export function renameCategoryCommand(from: string, draft: string): Command | null {
  const to = favoriteText(draft, PLUGIN_FAVORITE_CATEGORY_MAX);
  return to === null || to === from ? null : { type: "renamePluginFavoriteCategory", from, to };
}

/** The right-click menu of a category heading of the shelf's 「お気に入り」: 「カテゴリの名前を変える」, disabled on 「カテゴリなし」 (null).
 * `box`: where the name box opens (over the heading). */
export function categoryHeadingMenu(category: string | null, box: BoxAt): MenuEntry[] {
  return [
    {
      kind: "row",
      label: "favorite.renameCategory",
      usable: category !== null,
      run: () => {
        if (category !== null) openFavoriteBox({ kind: "renameCategory", from: category }, box);
      },
    },
  ];
}
