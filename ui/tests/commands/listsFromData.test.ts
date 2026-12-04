// The rows of ▸ lists made from the song or the PC (the templates, the kept mixes, the keyboards a track takes) are not in the
// command palette or the key list: their places change, so a key set on one would later act on another row (7-readings F1).
// They stay in their menus. A key kept under one of their old ids does nothing, like a key of an id that no longer exists.
// The rows such a list has whatever the data (「今のミックスを残す…」, 「すべての鍵盤」) are there, by a word of their own.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, Shortcut } from "../../src/bridge";
import { fakeScene } from "../../scenes";
import "../../src/shell/ops";
import { keyNames, topMenus, type ListEntry, type ListRow } from "../../src/shell/menu/menus";
import { paletteOperations } from "../../src/commands/palette";
import { handleKeydown, type KeyDeps } from "../../src/commands/keydown";
import { keyListGroups } from "../../src/commands/keyList";
import { checkChord, chordText } from "../../src/commands/shortcuts";
import { mixSnapshotBox } from "../../src/features/mixer/mixSnapshots.svelte";
import { trackContextMenu } from "../../src/features/tracks/trackMenu";
import { listEntries } from "../../src/parts/menu/contextMenuState.svelte";
import { t } from "../../src/text";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const LISTS = ["menu.newSongFromTemplate", "menu.addTrackFromTemplate", "menu.deleteTemplate", "menu.mixSnapshots", "menu.keysFrom"];
const FIXED = ["menu.mixSnapshots/keep", "menu.keysFrom/all"];
const KEPT: Shortcut[] = [
  { id: "menu.mixSnapshots/2/1", key: "Mod+Alt+M" },
  { id: "menu.keysFrom/1", key: "F7" },
  { id: "menu.newSongFromTemplate/0", key: "Mod+Alt+N" },
  { id: "menu.deleteTemplate/1", key: "Mod+Alt+D" },
  { id: "menu.mixSnapshots/0", key: "Mod+Alt+Y" },
  { id: "menu.keysFrom/0", key: "F8" },
];

/** A keys track selected, a keyboard plugged in, templates of every kind and two kept mixes. */
function full(shortcuts: Shortcut[] = []): AppState {
  const s = structuredClone(fakeScene("empty")!.state);
  s.library.templates = {
    list: [
      { id: 1, name: "型A", kind: "song", effects: 0 },
      { id: 2, name: "TrackT", kind: "track", effects: 1 },
      { id: 3, name: "ChainT", kind: "chain", effects: 2 },
    ],
  } as AppState["library"]["templates"];
  s.song.mixSnapshots = [
    { name: "サビ", asNow: false },
    { name: "B", asNow: true },
  ];
  s.workspace.shortcuts = shortcuts;
  return s;
}

const depsOf = (state: AppState, sent: Command[] = []): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), playTick: () => 0, nav: { platform: "Linux" } });
const fromList = (id: string) => LISTS.some((list) => id.startsWith(`${list}/`)) && !FIXED.includes(id);
const rowsOf = (entries: readonly ListEntry[]): ListRow[] => entries.flatMap((e) => (e.kind === "row" ? [e, ...rowsOf(e.sub ?? [])] : []));

beforeEach(() => app.reset());

describe("rows of lists made from the song or the PC", () => {
  it("the palette and the key list leave them out", () => {
    const state = full();
    const ops = paletteOperations(state, depsOf(state), "other");
    expect(ops.filter((o) => fromList(o.id))).toEqual([]);
    const shown = keyListGroups(keyNames("other"), "", { ops, shortcuts: [], platform: "other" }).flatMap((g) => g.rows);
    expect(shown.filter((r) => r.op && fromList(r.op.id))).toEqual([]);
  });

  it("they stay in their menus", () => {
    const state = full();
    const rows = rowsOf(topMenus(state, depsOf(state), "other").flatMap((m) => m.entries)).map((r) => r.label);
    expect(rows).toEqual(expect.arrayContaining(["型A", "TrackT", "ChainT", "サビ", "B", t("mixer.mixSnapshotListen")]));
    const track = state.song.tracks.find((x) => x.id === state.song.playTarget)!;
    const keysFrom = listEntries(trackContextMenu(state, track, true, () => {}, keyNames("other").shift)).find((e) => e.kind === "row" && e.id === "menu.keysFrom");
    expect(keysFrom?.kind === "row" && keysFrom.sub?.length).toBeGreaterThan(1);
  });

  it("a key kept under one of their ids does nothing, is not written on the menu bar and is not in the key list", () => {
    const state = full(KEPT);
    for (const init of [
      { key: "m", code: "KeyM", ctrlKey: true, altKey: true },
      { key: "F7", code: "F7" },
      { key: "n", code: "KeyN", ctrlKey: true, altKey: true },
      { key: "d", code: "KeyD", ctrlKey: true, altKey: true },
      { key: "y", code: "KeyY", ctrlKey: true, altKey: true },
      { key: "F8", code: "F8" },
    ]) {
      const sent: Command[] = [];
      const ev = new KeyboardEvent("keydown", { cancelable: true, ...init });
      handleKeydown(ev, depsOf(state, sent));
      expect(sent, init.key).toEqual([]);
      expect(ev.defaultPrevented, init.key).toBe(false);
    }
    const keys = (setKeys: boolean) => rowsOf(topMenus(state, depsOf(state), "other", setKeys).flatMap((m) => m.entries)).map((r) => r.key);
    expect(keys(true)).toEqual(keys(false));
    const ops = paletteOperations(state, depsOf(state), "other");
    const shown = keyListGroups(keyNames("other"), "", { ops, shortcuts: KEPT, platform: "other" }).flatMap((g) => g.rows);
    expect(shown.filter((r) => r.set)).toEqual([]);
  });

  it("its chord stays taken in 「キーの一覧」 until the keys are put back", () => {
    const state = full(KEPT);
    const ops = paletteOperations(state, depsOf(state), "other");
    const lyrics = ops.find((o) => o.id === "menu.lyricsLane")!;
    expect(checkChord(lyrics, "Mod+Alt+M", ops, KEPT, "other")).toEqual({ ok: false, why: t("keyList.takenOther") });
  });
});

describe("rows such a list has whatever the data", () => {
  const SET: Shortcut[] = [
    { id: "menu.mixSnapshots/keep", key: "Mod+Alt+U" },
    { id: "menu.keysFrom/all", key: "F9" },
  ];
  /** The selected keys track takes the plugged-in keyboard only. */
  function taking(shortcuts: Shortcut[] = []): AppState {
    const s = full(shortcuts);
    const kb = s.keyboards.list[0]!;
    const track = s.song.tracks.find((x) => x.id === s.song.playTarget)!;
    track.keysIn = { armed: false, byHand: false, from: kb.id, fromName: kb.name, fromReady: true };
    return s;
  }

  it("are in the palette and the key list by their own word, under the same name and place as their menu's rows", () => {
    for (const state of [full(), taking()]) {
      const ops = paletteOperations(state, depsOf(state), "other");
      expect(ops.filter((o) => FIXED.includes(o.id)).map((o) => [o.id, o.label, o.where, o.key, o.usable])).toEqual([
        ["menu.mixSnapshots/keep", `${t("menu.mixSnapshots")} ▸ ${t("mixer.mixSnapshotSave")}`, t("menu.track"), undefined, true],
        ["menu.keysFrom/all", `${t("menu.keysFrom")} ▸ ${t("keysIn.all")}`, t("palette.whereTrack"), undefined, true],
      ]);
      const shown = keyListGroups(keyNames("other"), "", { ops, shortcuts: [], platform: "other" }).flatMap((g) => g.rows);
      expect(shown.filter((r) => r.op && FIXED.includes(r.op.id)).map((r) => r.op!.id)).toEqual(FIXED);
    }
    const kept = (state: AppState) => paletteOperations(state, depsOf(state), "other").find((o) => o.id === "menu.keysFrom/all")!.checked;
    expect([kept(full()), kept(taking())]).toEqual([true, false]);
  });

  it("not with no keys track selected", () => {
    const state = full();
    state.song.playTarget = null;
    expect(paletteOperations(state, depsOf(state), "other").filter((o) => o.id === "menu.keysFrom/all")).toEqual([]);
  });

  it("a key set on one does what its row does, and is written on the menu bar's row", () => {
    const state = taking(SET);
    const sent: Command[] = [];
    mixSnapshotBox.open = null;
    const ev = new KeyboardEvent("keydown", { key: "u", code: "KeyU", ctrlKey: true, altKey: true, cancelable: true });
    handleKeydown(ev, depsOf(state, sent));
    expect(ev.defaultPrevented).toBe(true);
    expect(mixSnapshotBox.open).toEqual({ kind: "save", at: null });
    mixSnapshotBox.open = null;
    handleKeydown(new KeyboardEvent("keydown", { key: "F9", code: "F9", cancelable: true }), depsOf(state, sent));
    expect(sent).toEqual([{ type: "setKeysFrom", track: state.song.playTarget, keyboard: null }]);
    const keep = rowsOf(topMenus(state, depsOf(state), "other").flatMap((m) => m.entries)).find((r) => r.label === t("mixer.mixSnapshotSave"));
    expect(keep?.key).toBe(chordText("Mod+Alt+U", "other"));
  });
});
