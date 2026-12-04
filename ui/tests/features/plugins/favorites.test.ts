// Plugins kept with their settings as favorites (spec 3). The name the small window starts
// with, the rows and headings of the shelf's 「お気に入り」, choosing one, the right-click menus, the small window, and the fake.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, InsertRef, PluginFavoriteView } from "../../../src/bridge";
import { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { lv2Key } from "../../../scenes";
import { reduceP11 } from "../../../scenes";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { insertMenu } from "../../../src/features/mixer/insertMenu";
import { pluginAt } from "../../../src/model/params";
import FavoriteBox from "../../../src/features/plugins/FavoriteBox.svelte";
import {
  categoryHeadingMenu,
  closeFavoriteBox,
  defaultFavoriteName,
  favoriteBox,
  favoriteRowMenu,
  favoriteText,
  keepCommand,
  openFavoriteBox,
  renameCategoryCommand,
} from "../../../src/features/plugins/favorites.svelte";
import RightRail from "../../../src/shell/RightRail.svelte";
import { favoriteCount, shelfModel, type ShelfLook } from "../../../src/features/shelf/shelfList";
import { pickCommand, pickedRow, shelfFavoriteCommand, shelfSampleCommand, shelfUi } from "../../../src/features/shelf/shelfUi.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state as FakeState;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const look = (over: Partial<ShelfLook> = {}): ShelfLook => ({ query: "", favoritesOnly: true, open: {}, searchOpen: {}, searchFor: "", ...over });

const favorite = (id: number, name: string, over: Partial<PluginFavoriteView> = {}): PluginFavoriteView => ({
  id,
  name,
  category: null,
  role: "instrument",
  key: lv2Key("Surge XT"),
  format: "lv2",
  plugin: "Surge XT",
  vendor: "Surge Synth Team",
  there: true,
  ...over,
});

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  closeFavoriteBox();
  Object.assign(shelfUi, { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "", keys: false, view: "instruments" });
});
function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}

describe("the name and the category of the small window", () => {
  it("starts as 「（プラグイン） ・ 1」 with the first number no favorite has", () => {
    expect(defaultFavoriteName("Surge XT", [])).toBe("Surge XT ・ 1");
    const taken = [favorite(1, "Surge XT ・ 1"), favorite(2, "Surge XT ・ 3"), favorite(3, "Dexed ・ 2")];
    expect(defaultFavoriteName("Surge XT", taken)).toBe("Surge XT ・ 2");
    expect(defaultFavoriteName("Dexed", taken)).toBe("Dexed ・ 1");
  });

  it("cuts a long plugin name so the whole is at most 40 characters, the number kept", () => {
    const name = defaultFavoriteName("あ".repeat(60), []);
    expect([...name]).toHaveLength(PLUGIN_FAVORITE_NAME_MAX);
    expect(name.endsWith(" ・ 1")).toBe(true);
  });

  it("names are trimmed as Rust trims them; no name and no category are null", () => {
    expect(favoriteText("  太いベース ")).toBe("太いベース");
    expect(favoriteText("   ")).toBeNull();
    expect([...favoriteText("b".repeat(50))!]).toHaveLength(PLUGIN_FAVORITE_NAME_MAX);
    const slot = { kind: "instrument", track: 3 } as const;
    expect(keepCommand(slot, " a ", null)).toEqual({ type: "keepPluginFavorite", slot, name: "a", category: null });
    expect(keepCommand(slot, "a", "  ")).toEqual({ type: "keepPluginFavorite", slot, name: "a", category: null });
    expect(keepCommand(slot, "a", " ベース ")).toEqual({ type: "keepPluginFavorite", slot, name: "a", category: "ベース" });
    expect(keepCommand(slot, "  ", "ベース")).toBeNull();
  });
});

describe("the shelf's 「お気に入り」", () => {
  it("lists them first, under the categories in the order made and 「カテゴリなし」 last; one this PC does not have cannot be chosen", () => {
    const s = scene("r13P11");
    const model = shelfModel("instruments", s.shelf, s.library, look());
    const firstRows = model.entries.slice(0, 9).map((e) => (e.kind === "heading" ? `# ${e.label}` : e.kind === "row" ? e.name : e.kind));
    expect(firstRows).toEqual(["# ベース", "Surge XT ・ 1", "太いベース", "# パッド", "やわらかいパッド", "# カテゴリなし", "Vital ・ 1", "古いシンセ", "# 最初から入っているもの"]);
    const rows = model.rows.filter((r) => r.favorite).map((r) => r.name);
    expect(rows).toEqual(["Surge XT ・ 1", "太いベース", "やわらかいパッド", "Vital ・ 1"]);
    // 「歌」 holds only an effect.
    const effects = shelfModel("effects", s.shelf, s.library, look());
    expect(effects.entries.slice(0, 2).map((e) => (e.kind === "heading" ? e.label : e.kind === "row" ? e.name : e.kind))).toEqual(["歌", "歌のホール"]);
    // Not in 「すべて」.
    expect(shelfModel("instruments", s.shelf, s.library, look({ favoritesOnly: false })).entries.some((e) => e.kind === "row" && e.favorite)).toBe(false);
  });

  it("are counted in 「お気に入り」 when this PC has them, and searched by name, plugin and category", () => {
    const s = scene("r13P11");
    const without = { ...s.library, favorites: { categories: [], list: [] } };
    expect(favoriteCount("instruments", s.shelf, s.library) - favoriteCount("instruments", s.shelf, without)).toBe(4);
    expect(favoriteCount("effects", s.shelf, s.library) - favoriteCount("effects", s.shelf, without)).toBe(1);
    const names = (query: string) =>
      shelfModel("instruments", s.shelf, s.library, look({ query })).entries.flatMap((e) => (e.kind === "row" && e.favorite ? [e.name] : []));
    expect(names("太い")).toEqual(["太いベース"]);
    expect(names("dexed")).toEqual(["やわらかいパッド"]);
    expect(names("ベース")).toEqual(["Surge XT ・ 1", "太いベース"]);
  });

  it("choosing a row sends ShelfChooseFavorite; the chosen one is its own row, and the plugin's row is another choice", () => {
    const s = scene("r13P11");
    shelfUi.favoritesOnly = true;
    const { rows } = shelfModel("instruments", s.shelf, s.library, look());
    const picked = pickedRow(s, rows);
    expect(picked?.favorite?.id).toBe(2);
    const first = rows.find((r) => r.favorite?.id === 1)!;
    expect(pickCommand(s, first)).toEqual({ type: "shelfChooseFavorite", id: 1 });
    expect(pickCommand(s, picked!)).toBeNull();
    const all = shelfModel("instruments", s.shelf, s.library, look({ favoritesOnly: false, open: { "c:instrument:synth": true } })).rows;
    const surge = all.find((r) => r.plugin?.name === "Surge XT")!;
    expect(pickCommand(s, surge)).toEqual({ type: "shelfSelectSound", sound: surge.sound });
    expect(pickedRow(s, all)?.id, "where its row is not shown, the plugin's").toBe(surge.id);
    expect(shelfFavoriteCommand(s)).toBeNull();
    expect(shelfSampleCommand(s)).toBeNull();
  });

  it("shows the rows: no star, the plugin and its format; gray with 「このパソコンにありません」 when missing; the audition box under the chosen one", () => {
    shelfUi.favoritesOnly = true;
    show(RightRail, scene("r13P11"));
    const rows = [...target.querySelectorAll("[data-test=shelf-favorite-row]")];
    expect(rows.map((r) => text(r.querySelector(".name")))).toEqual(["Surge XT ・ 1", "太いベース", "やわらかいパッド", "Vital ・ 1", "古いシンセ"]);
    expect(rows[0]!.querySelector("[data-test=shelf-star]")).toBeNull();
    expect(text(rows[0]!.querySelector(".vendor"))).toBe("Surge XT");
    expect(text(rows[3]!.querySelector(".mark"))).toBe("VST3");
    expect(rows[4]!.querySelector(".name")!.classList.contains("gone")).toBe(true);
    expect(text(rows[4]!.querySelector("[data-test=shelf-favorite-missing]"))).toBe("このパソコンにありません");
    expect(rows[1]!.classList.contains("selected")).toBe(true);
    expect(rows[1]!.nextElementSibling?.querySelector("[data-test=shelf-audition]")).not.toBeNull();
    (rows[0] as HTMLElement).click();
    (rows[4] as HTMLElement).click();
    expect(app.sent).toEqual([{ type: "shelfChooseFavorite", id: 1 }]);
  });

  it("right-click: 「名前を変える」, 「カテゴリを変える ▸」 (the categories, 「カテゴリなし」, 「新しく作る…」), 「消す」", () => {
    const s = scene("r13P11");
    const f = s.library.favorites.list[1]!;
    const sent: unknown[] = [];
    const rows = favoriteRowMenu(f, s.library.favorites, (c) => sent.push(c), { x: 10, y: 20 });
    expect(rows.map((r) => (r.kind === "row" ? r.label : "-"))).toEqual(["favorite.rename", "favorite.changeCategory", "-", "favorite.delete"]);
    const sub = (rows[1] as MenuRow).sub!;
    expect(sub.map((r) => (r.kind === "row" ? [r.text ?? r.label, r.checked ?? false] : "-"))).toEqual([
      ["ベース", true],
      ["パッド", false],
      ["歌", false],
      ["favorite.noCategory", false],
      "-",
      ["favorite.newCategory", false],
    ]);
    (sub[0] as MenuRow).run();
    (sub[1] as MenuRow).run();
    (sub[3] as MenuRow).run();
    (rows[3] as MenuRow).run();
    expect(sent).toEqual([
      { type: "setPluginFavoriteCategory", id: f.id, category: "パッド" },
      { type: "setPluginFavoriteCategory", id: f.id, category: null },
      { type: "deletePluginFavorite", id: f.id },
    ]);
    (sub[5] as MenuRow).run();
    expect(favoriteBox.open).toEqual({ kind: "category", id: f.id, at: { x: 10, y: 20 } });
    (rows[0] as MenuRow).run();
    expect(favoriteBox.open).toEqual({ kind: "rename", id: f.id, from: "太いベース", at: { x: 10, y: 20 } });
  });
});

describe("「設定ごとお気に入りに…」 of a slot", () => {
  it("is in the menu of an insert slot that holds a plugin, not of a built-in effect; disabled for a plugin this PC does not have", () => {
    const insert: InsertRef = { strip: { kind: "track", id: 5 }, slot: 0 };
    const plugin = { id: 1, effect: { kind: "plugin" as const, key: lv2Key("MVerb"), name: "MVerb", format: "lv2" as const, state: "ready" as const }, bypassed: false, key: null };
    const labels = (rows: ReturnType<typeof insertMenu>) => rows.map((r) => (r.kind === "row" ? r.label : "-"));
    const rows = insertMenu(insert, plugin, () => {}, { x: 3, y: 4 });
    expect(labels(rows)).toEqual(["insert.replace", "insert.moveUp", "insert.moveDown", "params.bypass", "insert.compare", "-", "favorite.keep", "-", "mixer.removeEffect"]);
    (rows[6] as MenuRow).run();
    expect(favoriteBox.open).toEqual({ kind: "keep", slot: { kind: "insert", insert }, plugin: "MVerb", key: lv2Key("MVerb"), at: { x: 3, y: 4 } });
    const builtin = { id: 2, effect: { kind: "builtin" as const, effect: "reverb" as const }, bypassed: false, key: null };
    expect(labels(insertMenu(insert, builtin, () => {}))).not.toContain("favorite.keep");
    const missing = { ...plugin, effect: { ...plugin.effect, state: "missing" as const } };
    expect((insertMenu(insert, missing, () => {})[6] as MenuRow).usable).toBe(false);
  });

  it("the small window starts with the name and 「カテゴリなし」, and 「残す」 sends one intent with the category chosen", () => {
    const s = scene("r13P11");
    show(FavoriteBox, s);
    const slot = { kind: "insert", insert: { strip: { kind: "track", id: s.song.tracks[4]!.id }, slot: 0 } } as const;
    openFavoriteBox({ kind: "keep", slot, plugin: "Calf Reverb", key: pluginAt(s.song, slot)!.key }, { x: 40, y: 50 });
    flushSync();
    const box = document.querySelector("[data-test=favorite-keep]")!;
    const name = box.querySelector<HTMLInputElement>("[data-test=favorite-name]")!;
    expect(name.value).toBe("Calf Reverb ・ 1");
    expect(text(box.querySelector("[data-test=favorite-category]"))).toBe("カテゴリなし▾");
    box.querySelector<HTMLButtonElement>("[data-test=favorite-category]")!.click();
    flushSync();
    const choices = (contextMenu.open!.entries as MenuRow[]).filter((r) => r.kind === "row");
    expect(choices.map((r) => r.text ?? r.label)).toEqual(["ベース", "パッド", "歌", "favorite.noCategory", "favorite.newCategory"]);
    choices[2]!.run();
    flushSync();
    expect(text(box.querySelector("[data-test=favorite-category]"))).toBe("歌▾");
    name.value = "  リバーブ 2 ";
    name.dispatchEvent(new Event("input"));
    flushSync();
    name.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "keepPluginFavorite", slot, name: "リバーブ 2", category: "歌" }]);
    expect(favoriteBox.open).toBeNull();
  });

  it("「新しく作る…」 turns the row into a field for the new name; Esc closes without sending", () => {
    const s = scene("r13P11");
    show(FavoriteBox, s);
    const slot = { kind: "instrument", track: s.song.tracks[4]!.id } as const;
    openFavoriteBox({ kind: "keep", slot, plugin: "Surge XT", key: pluginAt(s.song, slot)!.key }, { x: 0, y: 0 });
    flushSync();
    expect(document.querySelector<HTMLInputElement>("[data-test=favorite-name]")!.value).toBe("Surge XT ・ 2");
    document.querySelector<HTMLButtonElement>("[data-test=favorite-category]")!.click();
    flushSync();
    (contextMenu.open!.entries.at(-1) as MenuRow).run();
    flushSync();
    const field = document.querySelector<HTMLInputElement>("[data-test=favorite-new-category]")!;
    field.value = "リード";
    field.dispatchEvent(new Event("input"));
    flushSync();
    document.querySelector<HTMLButtonElement>("[data-test=favorite-keep-confirm]")!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "keepPluginFavorite", slot, name: "Surge XT ・ 2", category: "リード" }]);

    openFavoriteBox({ kind: "keep", slot, plugin: "Surge XT", key: pluginAt(s.song, slot)!.key }, { x: 0, y: 0 });
    flushSync();
    document.querySelector("[data-test=favorite-name]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    flushSync();
    expect(favoriteBox.open).toBeNull();
    expect(app.sent).toHaveLength(1);
  });

  it("closes without sending once another plugin is in the slot (undo, the AI link)", () => {
    const s = scene("r13P11");
    show(FavoriteBox, s);
    const slot = { kind: "instrument", track: s.song.tracks[4]!.id } as const;
    openFavoriteBox({ kind: "keep", slot, plugin: "Surge XT", key: pluginAt(s.song, slot)!.key }, { x: 0, y: 0 });
    flushSync();
    const name = document.querySelector<HTMLInputElement>("[data-test=favorite-name]")!;
    const next = structuredClone(s);
    const sound = next.song.tracks[4]!.sound;
    if (sound.kind === "plugin") Object.assign(sound, { key: lv2Key("Other Synth"), name: "Other Synth" });
    app.setState(next);
    flushSync();
    expect(favoriteBox.open).toBeNull();
    name.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([]);
  });

  it("the name box of 「名前を変える」 sends a new name only", () => {
    const s = scene("r13P11");
    show(FavoriteBox, s);
    openFavoriteBox({ kind: "rename", id: 2, from: "太いベース" }, { x: 0, y: 0 });
    flushSync();
    const field = document.querySelector<HTMLInputElement>("[data-test=favorite-rename]")!;
    expect(field.value).toBe("太いベース");
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([]);
    openFavoriteBox({ kind: "rename", id: 2, from: "太いベース" }, { x: 0, y: 0 });
    flushSync();
    const again = document.querySelector<HTMLInputElement>("[data-test=favorite-rename]")!;
    again.value = "もっと太いベース";
    again.dispatchEvent(new Event("input"));
    again.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "renamePluginFavorite", id: 2, name: "もっと太いベース" }]);
  });

  it("the name boxes stop at as many characters as Rust keeps, also for characters of two UTF-16 units", () => {
    show(FavoriteBox, scene("r13P11"));
    openFavoriteBox({ kind: "rename", id: 2, from: "太いベース" }, { x: 0, y: 0 });
    flushSync();
    const field = document.querySelector<HTMLInputElement>("[data-test=favorite-rename]")!;
    expect(field.hasAttribute("maxlength")).toBe(false);
    field.value = "𠮷".repeat(PLUGIN_FAVORITE_NAME_MAX + 5);
    field.dispatchEvent(new Event("input"));
    flushSync();
    expect(field.value).toBe("𠮷".repeat(PLUGIN_FAVORITE_NAME_MAX));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "renamePluginFavorite", id: 2, name: "𠮷".repeat(PLUGIN_FAVORITE_NAME_MAX) }]);
  });
});

describe("「カテゴリの名前を変える」 of a category heading", () => {
  it("the headings of the kept plugins carry their category; the others none", () => {
    const s = scene("r13P11");
    const headings = shelfModel("instruments", s.shelf, s.library, look()).entries.flatMap((e) => (e.kind === "heading" ? [[e.label, e.category]] : []));
    expect(headings.slice(0, 4)).toEqual([
      ["ベース", "ベース"],
      ["パッド", "パッド"],
      ["カテゴリなし", null],
      ["最初から入っているもの", undefined],
    ]);
  });

  it("the menu has the one row, disabled on 「カテゴリなし」; it opens the name box over the heading", () => {
    const rows = categoryHeadingMenu("パッド", { x: 5, y: 6 });
    expect(rows.map((r) => (r.kind === "row" ? [r.label, r.usable] : "-"))).toEqual([["favorite.renameCategory", true]]);
    (rows[0] as MenuRow).run();
    expect(favoriteBox.open).toEqual({ kind: "renameCategory", from: "パッド", at: { x: 5, y: 6 } });
    closeFavoriteBox();
    const none = categoryHeadingMenu(null, { x: 5, y: 6 });
    expect((none[0] as MenuRow).usable).toBe(false);
    (none[0] as MenuRow).run();
    expect(favoriteBox.open).toBeNull();
  });

  it("a right-click on a category heading of the shelf opens it; not on the other headings", () => {
    shelfUi.favoritesOnly = true;
    show(RightRail, scene("r13P11"));
    const heading = (label: string) => [...target.querySelectorAll("[data-test=shelf-heading]")].find((h) => text(h.querySelector(".group-name")) === label)!;
    const click = (el: Element) => el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: 30, clientY: 40 }));
    // Read through a function, so the assignments to null below do not narrow the type.
    const menuNow = () => contextMenu.open;
    click(heading("パッド"));
    flushSync();
    expect(contextMenu.open?.entries.map((r) => (r.kind === "row" ? [r.label, r.usable] : "-"))).toEqual([["favorite.renameCategory", true]]);
    contextMenu.open = null;
    click(heading("カテゴリなし"));
    flushSync();
    expect(menuNow()?.entries.map((r) => (r.kind === "row" ? [r.label, r.usable] : "-"))).toEqual([["favorite.renameCategory", false]]);
    contextMenu.open = null;
    click(heading("最初から入っているもの"));
    flushSync();
    expect(menuNow()).toBeNull();
  });

  it("the new name as Rust takes it: trimmed, at most 40 characters; no name or the name it has is nothing", () => {
    expect(renameCategoryCommand("パッド", " 広がる音 ")).toEqual({ type: "renamePluginFavoriteCategory", from: "パッド", to: "広がる音" });
    expect(renameCategoryCommand("パッド", "   ")).toBeNull();
    expect(renameCategoryCommand("パッド", " パッド")).toBeNull();
    const long = renameCategoryCommand("パッド", "あ".repeat(50));
    expect(long?.type === "renamePluginFavoriteCategory" && [...long.to]).toHaveLength(PLUGIN_FAVORITE_CATEGORY_MAX);
  });

  it("the name box starts with the name; Enter keeps a new one, Esc puts it back", () => {
    show(FavoriteBox, scene("r13P11"));
    openFavoriteBox({ kind: "renameCategory", from: "パッド" }, { x: 0, y: 0 });
    flushSync();
    const field = document.querySelector<HTMLInputElement>("[data-test=favorite-category-rename]")!;
    expect(field.value).toBe("パッド");
    field.value = "パッド".repeat(PLUGIN_FAVORITE_CATEGORY_MAX);
    field.dispatchEvent(new Event("input"));
    flushSync();
    expect([...field.value].length).toBe(PLUGIN_FAVORITE_CATEGORY_MAX);
    field.value = "パッド";
    field.dispatchEvent(new Event("input"));
    flushSync();
    const press = (el: HTMLInputElement, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    press(field, "Enter");
    flushSync();
    expect(favoriteBox.open).toBeNull();
    expect(app.sent).toEqual([]);

    openFavoriteBox({ kind: "renameCategory", from: "パッド" }, { x: 0, y: 0 });
    flushSync();
    let again = document.querySelector<HTMLInputElement>("[data-test=favorite-category-rename]")!;
    again.value = "広がる音";
    again.dispatchEvent(new Event("input"));
    press(again, "Escape");
    flushSync();
    expect(favoriteBox.open).toBeNull();
    expect(app.sent).toEqual([]);

    openFavoriteBox({ kind: "renameCategory", from: "パッド" }, { x: 0, y: 0 });
    flushSync();
    again = document.querySelector<HTMLInputElement>("[data-test=favorite-category-rename]")!;
    expect(again.value, "put back").toBe("パッド");
    again.value = "ベース";
    again.dispatchEvent(new Event("input"));
    press(again, "Enter");
    flushSync();
    expect(app.sent).toEqual([{ type: "renamePluginFavoriteCategory", from: "パッド", to: "ベース" }]);
  });
});

describe("the fake", () => {
  it("renames a category in its place, joins one of the same name at its end, and an empty name does nothing", () => {
    const s = scene("r13P11");
    const library = (changes: ReturnType<typeof reduceP11>) => (changes!.find((c) => c.section === "library")!.value as AppState["library"]).favorites;
    const renamed = library(reduceP11(s, { type: "renamePluginFavoriteCategory", from: "ベース", to: " 低い音 " }));
    expect(renamed.categories).toEqual(["低い音", "パッド", "歌"]);
    expect(renamed.list.filter((f) => f.category === "低い音").map((f) => f.name)).toEqual(["Surge XT ・ 1", "太いベース"]);
    const joined = library(reduceP11(s, { type: "renamePluginFavoriteCategory", from: "ベース", to: "パッド" }));
    expect(joined.categories).toEqual(["パッド", "歌"]);
    expect(joined.list.filter((f) => f.category === "パッド").map((f) => f.name)).toEqual(["やわらかいパッド", "Surge XT ・ 1", "太いベース"]);
    expect(reduceP11(s, { type: "renamePluginFavoriteCategory", from: "ベース", to: "  " })).toEqual([]);
    expect(reduceP11(s, { type: "renamePluginFavoriteCategory", from: "ない", to: "x" })).toEqual([]);
  });


  it("keeps, chooses, moves and removes as Rust does", () => {
    const s = scene("r13P11");
    const slot = { kind: "insert", insert: { strip: { kind: "track", id: s.song.tracks[4]!.id }, slot: 0 } } as const;
    const kept = reduceP11(s, { type: "keepPluginFavorite", slot, name: " Calf Reverb ・ 1 ", category: "新しい" })!;
    const library = kept.find((c) => c.section === "library")!.value as AppState["library"];
    expect(library.favorites.categories).toEqual(["ベース", "パッド", "歌", "新しい"]);
    expect(library.favorites.list.at(-1)).toMatchObject({ name: "Calf Reverb ・ 1", role: "effect", category: "新しい", there: true });
    expect(kept.find((c) => c.section === "status")?.value).toEqual({ message: { id: "pluginFavoriteKept", name: "Calf Reverb ・ 1" } });
    const moved = reduceP11(s, { type: "setPluginFavoriteCategory", id: 3, category: "ベース" })!;
    expect((moved[0]!.value as AppState["library"]).favorites.categories).toEqual(["ベース", "歌"]);
    const chosen = reduceP11(s, { type: "shelfChooseFavorite", id: 1 })!;
    expect(chosen.find((c) => c.section === "shelf")?.value).toMatchObject({ pickedFavorite: 1, selectedSound: { kind: "plugin", key: lv2Key("Surge XT") } });
    expect(reduceP11(s, { type: "shelfChooseFavorite", id: 6 }), "not on this PC").toEqual([]);
    expect(reduceP11(s, { type: "shelfChooseFavorite", id: 4 }), "an effect among the instruments").toEqual([]);
  });
});

describe("「設定ごとお気に入りに…」 in the arrange (user)", () => {
  it("the track menu and the instrument name's menu have the row for a plugin track only", async () => {
    const { trackContextMenu, pluginKeepRows } = await import("../../../src/features/tracks/trackMenu");
    const s = scene("r13P11");
    const plugin = s.song.tracks.find((tr) => tr.sound.kind === "plugin" && !tr.standIn)!;
    const builtin = s.song.tracks.find((tr) => tr.sound.kind === "builtin")!;
    const at = { x: 10, y: 20 };
    const labels = (rows: ReturnType<typeof trackContextMenu>) => rows.flatMap((r) => (r.kind === "row" ? [r.label] : []));
    expect(labels(trackContextMenu(s, plugin, false, () => {}, (l) => l, [plugin.id], at))).toContain("favorite.keep");
    expect(labels(trackContextMenu(s, builtin, false, () => {}, (l) => l, [builtin.id], at))).not.toContain("favorite.keep");
    // Without a place to open the box (the menu bar), nothing.
    expect(labels(trackContextMenu(s, plugin, false, () => {}, (l) => l, [plugin.id]))).not.toContain("favorite.keep");
    const rows = pluginKeepRows(plugin, at).filter((r): r is MenuRow => r.kind === "row");
    expect(rows.map((r) => r.label)).toEqual(["favorite.keep"]);
    rows[0]!.run();
    expect(favoriteBox.open).toMatchObject({ kind: "keep", slot: { kind: "instrument", track: plugin.id } });
  });
});
