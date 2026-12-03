// The command palette: the key, the table, the search, the recent list, the jumps and the box.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { fakeScene, fakeState } from "../../../scenes/fake";
import { closeKeyList, openKeyList } from "../../../src/features/help/keyList.svelte";
import { topMenus } from "../../../src/shell/menu/menus";
import Palette from "../../../src/features/palette/Palette.svelte";
import { fold, jumpOperations, paletteOperations, paletteRows, SHOWN_MAX } from "../../../src/commands/palette";
import { closePalette, noteUsed, openPalette, palette, RECENT_MAX } from "../../../src/state/palette.svelte";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { ACTION_ROWS } from "../../../src/commands/keyList";
import { keyAction } from "../../../src/commands/chords";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const NO = { ctrl: false, meta: false, alt: false, shift: false };

function depsOf(state: AppState, sent: Command[] = []): KeyDeps {
  return { state: () => state, send: (c) => void sent.push(c), pianoRoll: () => null, playTick: () => 0 };
}

let host: HTMLElement | null = null;
let comp: ReturnType<typeof mount> | null = null;
beforeEach(() => {
  app.reset();
  closePalette();
  palette.recent = [];
});
afterEach(() => {
  if (comp) unmount(comp);
  comp = null;
  host?.remove();
  host = null;
  closePalette();
});

describe("the key (spec 4)", () => {
  it("Mod Shift P opens the palette, on Linux and Mac, also while typing; P alone is still the shelf", () => {
    expect(keyAction({ ...NO, key: "P", code: "KeyP", ctrl: true, shift: true }, false, "other")).toEqual({ kind: "palette" });
    expect(keyAction({ ...NO, key: "p", code: "KeyP", meta: true, shift: true }, true, "mac")).toEqual({ kind: "palette" });
    expect(keyAction({ ...NO, key: "p", code: "KeyP" }, false, "other")).toEqual({ kind: "toggleBand", band: "shelf" });
    expect(keyAction({ ...NO, key: "P", code: "KeyP", ctrl: true, shift: true }, false, "mac")).toBeNull();
  });

  it("is in the key list, in 「表示」", () => {
    expect(ACTION_ROWS.palette).toHaveLength(1);
    expect(ACTION_ROWS.palette[0]!.group).toBe("view");
  });

  it("「表示」 has its row with the key; the row opens it (user)", () => {
    const state = fakeState();
    const view = topMenus(state, depsOf(state), "other")[2]!.entries;
    const r = view.find((e) => e.kind === "row" && e.id === "menu.palette");
    expect(r).toMatchObject({ label: "名前でさがして実行…", key: "Ctrl Shift P", usable: true });
    if (r?.kind === "row") r.run!();
    expect(palette.open).toBe(true);
  });

  it("handleKeydown opens and closes it; not while a dialog is in front", () => {
    const state = fakeState();
    const deps = depsOf(state);
    const ev = () => new KeyboardEvent("keydown", { key: "P", code: "KeyP", ctrlKey: true, shiftKey: true, cancelable: true });
    const first = ev();
    handleKeydown(first, deps);
    expect(palette.open).toBe(true);
    expect(first.defaultPrevented).toBe(true);
    handleKeydown(ev(), deps);
    expect(palette.open).toBe(false);
    openKeyList();
    handleKeydown(ev(), deps);
    expect(palette.open).toBe(false);
    closeKeyList();
  });
});

describe("the table", () => {
  const state = fakeState();
  const ops = paletteOperations(state, depsOf(state), "other");
  const byId = (id: string) => ops.find((o) => o.id === id);

  it("ids are unique and every row has a name", () => {
    expect(new Set(ops.map((o) => o.id)).size).toBe(ops.length);
    for (const o of ops) expect(o.label, o.id).not.toBe("");
    expect(ops.length).toBeGreaterThan(60);
  });

  it("menu rows keep their key, their intent and their menu", () => {
    expect(byId("menu.undo")).toMatchObject({ label: "取り消す", key: "Ctrl Z", where: "編集", action: { kind: "undo" } });
    expect(byId("menu.saveAs")).toMatchObject({ key: "Ctrl Shift S", where: "ファイル" });
    expect(byId("menu.theme/1")?.label).toMatch(/^テーマ ▸ /);
  });

  it("child lists made from the song or the PC are not in it, nor the palette itself", () => {
    expect(ops.some((o) => o.id.startsWith("menu.recentSongs") || o.id.startsWith("menu.muteSets"))).toBe(false);
    expect(ops.some((o) => o.action?.kind === "palette")).toBe(false);
  });

  it("right-click rows of the selected track and the chosen clip, and keys in no menu", () => {
    expect(byId("menu.duplicateTrack")).toMatchObject({ where: "選んだトラック" });
    expect(byId("menu.groupTracks")).toBeDefined();
    expect(byId("menu.normalize")).toMatchObject({ where: "選んだクリップ", usable: false });
    expect(byId("keys.renameTrack")).toMatchObject({ key: "F2", action: { kind: "renameTrack" } });
    expect(byId("keys.bypass")).toMatchObject({ key: "B" });
    expect(byId("keys.menuBar")).toMatchObject({ key: "F10" });
    expect(byId("keyList.addMarker")).toMatchObject({ key: "K", usable: true });
    expect(byId("palette.nextMarker")).toMatchObject({ key: "Alt →" });
  });

  it("running a row sends the same intent as its menu row", () => {
    const sent: Command[] = [];
    const s = fakeState();
    paletteOperations(s, depsOf(s, sent), "other").find((o) => o.id === "menu.metronome")!.run();
    expect(sent).toEqual([{ type: "toggleMetronome" }]);
  });

  it("normalize acts on the chosen audio clips", () => {
    const s = fakeScene("audioEdit")!.state;
    const clip = s.song.tracks.flatMap((x) => x.clips).find((c) => c.audio !== null && c.comp.length === 0)!;
    const chosen: AppState = { ...s, arrange: { ...s.arrange, selectedClip: clip.id, selectedClips: [clip.id] } };
    const sent: Command[] = [];
    const op = paletteOperations(chosen, depsOf(chosen, sent), "other").find((o) => o.id === "menu.normalize")!;
    expect(op.usable).toBe(true);
    op.run();
    expect(sent).toEqual([{ type: "normalizeClips", clips: [clip.id] }]);
  });
});

describe("the search", () => {
  const state = fakeState();
  const ops = paletteOperations(state, depsOf(state), "other");
  const labels = (query: string, recent: string[] = []) => paletteRows(ops, [], query, recent).map((o) => o.label);

  it("folds hiragana and katakana, widths and case", () => {
    expect(fold("ノーマライズ")).toBe(fold("のーまらいず"));
    expect(fold("ＭＩＤＩ ファイル")).toBe("midiふぁいる");
  });

  it("hiragana finds katakana names; English finds Japanese names; kanji finds kanji", () => {
    expect(labels("めとろの")[0]).toBe("メトロノーム");
    expect(labels("undo")[0]).toBe("取り消す");
    expect(labels("Metronome")[0]).toBe("メトロノーム");
    expect(labels("保存")).toEqual(expect.arrayContaining(["保存", "名前をつけて保存…"]));
    expect(labels("そんな操作はない")).toEqual([]);
  });

  it("names that start with it come before names that have it", () => {
    const found = labels("保存");
    expect(found.indexOf("保存")).toBeLessThan(found.indexOf("名前をつけて保存…"));
  });

  it("the ones used lately come first, newest first", () => {
    const found = labels("保存", ["menu.saveAs"]);
    expect(found[0]).toBe("名前をつけて保存…");
    expect(labels("", ["menu.loop", "menu.undo"]).slice(0, 2)).toEqual(["ループ", "取り消す"]);
  });

  it("the recent list keeps the newest RECENT_MAX ids without repeats", () => {
    for (let i = 0; i < RECENT_MAX + 3; i++) noteUsed(`x${i}`);
    noteUsed("x5");
    expect(palette.recent).toHaveLength(RECENT_MAX);
    expect(palette.recent[0]).toBe("x5");
    expect(new Set(palette.recent).size).toBe(RECENT_MAX);
  });

  it("at most SHOWN_MAX rows", () => {
    expect(paletteRows(ops, [], "", []).length).toBe(SHOWN_MAX);
  });
});

describe("jumps", () => {
  it("a track name selects that track; a marker name goes to the marker; nothing typed, no jumps", () => {
    const s = fakeState();
    const track = s.song.tracks[0]!;
    const withMarker: AppState = { ...s, timeline: { ...s.timeline, markers: [{ ...(s.timeline.markers[0] ?? ({} as never)), id: 7, tick: 0, name: "サビ" }] } };
    const sent: Command[] = [];
    const deps = depsOf(withMarker, sent);
    expect(jumpOperations(withMarker, deps, "")).toEqual([]);
    const toTrack = jumpOperations(withMarker, deps, track.name)[0]!;
    expect(toTrack.label).toBe(`→ トラック「${track.number} ${track.name}」へ飛ぶ`);
    toTrack.run();
    const toMarker = jumpOperations(withMarker, deps, "さび")[0]!;
    expect(toMarker.label).toBe("→ マーカー「サビ」へ飛ぶ");
    toMarker.run();
    expect(sent).toEqual([
      { type: "selectTrack", track: track.id, fromArm: false },
      { type: "goToMarker", id: 7 },
    ]);
  });
});

describe("the box", () => {
  function show(): void {
    host = document.createElement("div");
    document.body.append(host);
    openPalette();
    comp = mount(Palette, { target: host, props: { platform: "other" } });
    flushSync();
  }
  const field = () => host!.querySelector<HTMLInputElement>("[data-test=palette-search]")!;
  const rows = () => [...host!.querySelectorAll<HTMLElement>("[data-test=palette-row]")];
  const type = (text: string) => {
    field().value = text;
    field().dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
  };
  const key = (k: string) => {
    const ev = new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true });
    field().dispatchEvent(ev);
    flushSync();
    return ev;
  };

  it("typing, Enter runs the row and closes; it goes to the top of the recent list", () => {
    app.setState(fakeState());
    show();
    expect(field().placeholder).toBe("操作やトラック、マーカーの名前…");
    type("めとろのーむ");
    expect(rows()[0]!.textContent).toContain("メトロノーム");
    expect(rows()[0]!.textContent).toContain("C");
    const ev = key("Enter");
    expect(ev.defaultPrevented).toBe(true);
    expect(app.sent).toEqual([{ type: "toggleMetronome" }]);
    expect(palette.open).toBe(false);
    expect(palette.recent[0]).toBe("menu.metronome");
  });

  it("a disabled row is shown in the disabled form and Enter does nothing", () => {
    app.setState(fakeState());
    show();
    type("ノーマライズ");
    const row = rows()[0]!;
    expect(row.dataset.id).toBe("menu.normalize");
    expect(row.classList.contains("unusable")).toBe(true);
    key("Enter");
    expect(app.sent).toEqual([]);
    expect(palette.open).toBe(true);
  });

  it("↑ ↓ move the cursor; Esc closes and is not passed on", () => {
    app.setState(fakeState());
    show();
    type("保存");
    expect(rows()[0]!.classList.contains("at")).toBe(true);
    key("ArrowDown");
    expect(rows()[1]!.classList.contains("at")).toBe(true);
    key("ArrowUp");
    key("ArrowUp");
    expect(rows()[0]!.classList.contains("at")).toBe(true);
    const ev = key("Escape");
    expect(ev.defaultPrevented).toBe(true);
    expect(palette.open).toBe(false);
  });

  it("nothing found", () => {
    app.setState(fakeState());
    show();
    type("そんな操作はない");
    expect(rows()).toHaveLength(0);
    expect(host!.querySelector("[data-test=palette-none]")!.textContent).toBe("見つかりません");
  });
});
