// Folders. Their rows in the arrange (▾ / ▸, the name, the thin clips of a folded one), where a dragged head lands,
// 「フォルダにまとめる」 in a track's right-click, the bus strips of the mixer and their meters, and the fake's copy of Rust's rules.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, FolderView, TrackView } from "../../../src/bridge";
import { createFakeTransport, encodeTelemetry, fakeScene, type FakeState } from "../../../scenes";
import { fakeFolder } from "../../../scenes";
import { decodeTelemetry } from "../../../src/bridge/telemetry";
import { Levels } from "../../../src/gl/levels";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import { folderClipRects, folderLayout, placeOf, trackDrop, type DropEntry } from "../../../src/geom/folders";
import { arrangeRows } from "../../../src/geom/lanes";
import { historyRowText } from "../../../src/features/history/stepText";
import { closeContextMenu, contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { stripName } from "../../../src/model/mix";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import { trackEdit } from "../../../src/state/trackEdit.svelte";
import { cancelDrag } from "../../../src/state/drag.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  trackEdit.chosen = [];
  target = document.createElement("div");
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  closeContextMenu();
  vi.unstubAllGlobals();
});
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(`[data-test="${sel}"]`)];
const rows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");

/** Tracks 1 to `n` with one clip each. */
function tracks(n: number): TrackView[] {
  const base = scene("r13P1").song.tracks[0]!;
  return Array.from({ length: n }, (_, i) => ({
    ...base,
    id: i + 1,
    number: i + 1,
    color: (i % 5) + 1,
    clips: [{ ...base.clips[0]!, id: 100 + i, start: 0, end: 1920 * 4 }],
  }));
}

describe("the rows of folders", () => {
  it("a folder's row is right above its first track; folded, its tracks have none", () => {
    const all = tracks(5);
    const open = fakeFolder(90, "リズム", [2, 3]);
    const shut = fakeFolder(91, "うわもの", [4, 5], { folded: true });
    const lay = folderLayout(all, [open, shut]);
    expect(lay.shown.map((t) => t.id)).toEqual([1, 2, 3]);
    expect(lay.spots.map((s) => [s.folder.id, s.at])).toEqual([
      [90, 1],
      [91, 3],
    ]);
    const r = arrangeRows(lay.shown, [], { trackH: 64, laneH: 48, rowH: 24 }, null, null, lay.spots);
    expect(r.tops).toEqual([0, 88, 152]);
    expect(r.folders.map((f) => [f.folder.id, f.top, f.height])).toEqual([
      [90, 64, 24],
      [91, 216, 24],
    ]);
    expect(r.tracksHeight).toBe(240);
  });

  it("a folded row shows its tracks' clips thin, one line each in the track's color", () => {
    const [a, b] = tracks(2);
    const v = { pxPerTick: 0.01, scrollX: 0, width: 1000 };
    const out = folderClipRects(v, [a!, b!], 100, 24, { pad: 4, hair: 1, lineMax: 4 });
    expect(out).toHaveLength(2);
    expect(out[0]!.y).toBeLessThan(out[1]!.y);
    expect(out.every((r) => r.y >= 104 && r.y + r.h <= 120 && r.h <= 4)).toBe(true);
    expect(out.map((r) => r.color)).toEqual(["color.track.1", "color.track.2"]);
  });
});

describe("where a dragged head lands", () => {
  // 1 [F: 2 3] 4, rows of 64 and the folder's row of 24.
  const all = tracks(4);
  const f: FolderView = fakeFolder(90, "リズム", [2, 3]);
  const entries: DropEntry[] = [
    { kind: "track", top: 0, bottom: 64, track: all[0]! },
    { kind: "folder", top: 64, bottom: 88, folder: f },
    { kind: "track", top: 88, bottom: 152, track: all[1]! },
    { kind: "track", top: 152, bottom: 216, track: all[2]! },
    { kind: "track", top: 216, bottom: 280, track: all[3]! },
  ];
  const at = (y: number) => trackDrop(entries, y, all, [f]);
  it("over a folder's row: above it is out, below it is in", () => {
    expect(at(70)).toEqual({ before: 1, folder: null, lineY: 64 });
    expect(at(80)).toEqual({ before: 1, folder: 90, lineY: 88 });
    // Folded: into it at its end.
    const shut = { ...f, folded: true };
    const folded = entries.map((e): DropEntry => (e.kind === "folder" ? { ...e, folder: shut } : e));
    expect(trackDrop(folded, 80, all, [shut])).toEqual({ before: 3, folder: 90, lineY: 88 });
  });
  it("below the last track of a folder is in it over that track, out of it over the next", () => {
    expect(at(200)).toEqual({ before: 3, folder: 90, lineY: 216 });
    expect(at(220)).toEqual({ before: 3, folder: null, lineY: 216 });
    expect(at(-5)).toEqual({ before: 0, folder: null, lineY: 0 });
    expect(at(999)).toEqual({ before: 4, folder: null, lineY: 280 });
  });
  it("gives the PlaceTrack, or nothing when nothing changes", () => {
    // 4 into the folder at its end.
    expect(placeOf(at(200), 3, all[3]!, [f])).toEqual({ to: 3, folder: 90 });
    // 3 out of it, where it is.
    expect(placeOf(at(220), 2, all[2]!, [f])).toEqual({ to: 2, folder: null });
    // 2 onto itself.
    expect(placeOf(at(90), 1, all[1]!, [f])).toBeNull();
  });

  describe("while the rows change under a lifted head", () => {
    const of = (ids: number[], folders: FolderView[] = []): AppState => {
      const s = structuredClone(scene("r13P1"));
      const base = s.song.tracks[0]!;
      s.song.tracks = ids.map((id, i): TrackView => ({ ...base, id, number: i + 1, name: `t${id}`, lanes: [], clips: [] }));
      s.song.folders = folders;
      s.song.playTarget = 3;
      return s;
    };
    const head = (id: number) => qa("track-head").find((h) => h.textContent?.includes(`t${id}`));
    const pointer = (type: string, id: number, y: number) => {
      head(id)?.dispatchEvent(new PointerEvent(type, { button: 0, pointerId: 1, clientY: y, bubbles: true }));
      flushSync();
    };

    it("a head let go where it was lifted sends nothing, even when a track above went away meanwhile", () => {
      show(TrackHeads, of([1, 2, 3, 4]));
      const y = 2 * 64 + 32;
      pointer("pointerdown", 3, y);
      pointer("pointermove", 3, y + 10);
      app.setState(of([2, 3, 4]));
      flushSync();
      pointer("pointermove", 3, y + 10);
      expect(target.querySelector('[data-test="track-insert"]')).toBeNull();
      pointer("pointerup", 3, y + 10);
      expect(app.sent.filter((c) => c.type === "placeTrack")).toEqual([]);
    });

    it("a head whose track leaves the rows (folded away) ends the drag as Esc does", () => {
      show(TrackHeads, of([1, 2, 3, 4]));
      const y = 2 * 64 + 32;
      pointer("pointerdown", 3, y);
      pointer("pointermove", 3, y + 80);
      expect(target.querySelector('[data-test="track-insert"]')).not.toBeNull();
      app.setState(of([1, 2, 3, 4], [fakeFolder(90, "f", [3], { folded: true })]));
      flushSync();
      expect(target.querySelector('[data-test="track-insert"]')).toBeNull();
      expect(cancelDrag()).toBe(false);
      window.dispatchEvent(new PointerEvent("pointerup", { button: 0, pointerId: 1, clientY: y + 80, bubbles: true }));
      flushSync();
      expect(app.sent.filter((c) => c.type === "placeTrack")).toEqual([]);
    });
  });
});

describe("the track heads and the menus", () => {
  it("draws the folders' rows, folds, renames, and ungroups from the row's right-click", () => {
    show(TrackHeads, scene("r13P1"));
    expect(qa("folder-head").map(text)).toEqual(["▾ リズム", "▸ うわもの"]);
    expect(qa("track-head")).toHaveLength(3);
    qa("folder-fold")[1]!.click();
    expect(app.sent).toEqual([{ type: "foldFolder", folder: 902, folded: false }]);
    app.sent.length = 0;
    qa("folder-head")[0]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    flushSync();
    expect(rows().map((r) => r.label)).toEqual(["menu.renameTrack", "menu.ungroupFolder"]);
    rows()[1]!.run();
    expect(app.sent).toEqual([{ type: "ungroupFolder", folder: 901 }]);
    app.sent.length = 0;
    rows()[0]!.run();
    flushSync();
    const field = target.querySelector<HTMLInputElement>('[data-test="folder-name-field"]')!;
    field.value = "  ドラム  ";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(app.sent).toEqual([{ type: "renameFolder", folder: 901, name: "ドラム" }]);
  });

  it("「フォルダにまとめる」 takes the chosen tracks, and is disabled for one in a folder or at 16", () => {
    const s = scene("r13P1");
    const [piano] = s.song.tracks;
    const sent: Command[] = [];
    const group = (state: AppState, chosen: number[]) => trackContextMenu(state, piano!, true, (c) => sent.push(c), (k) => k, chosen).find((e) => e.kind === "row" && e.label === "menu.groupTracks") as MenuRow;
    const row = group(s, [piano!.id]);
    expect(row.usable).toBe(true);
    row.run();
    expect(sent).toEqual([{ type: "groupTracks", tracks: [piano!.id] }]);
    expect(group(s, [piano!.id, s.song.tracks[1]!.id]).usable).toBe(false);
    const full = structuredClone(s);
    full.song.folders = Array.from({ length: 16 }, (_, i) => fakeFolder(800 + i, `f${i}`, []));
    expect(group(full, [piano!.id]).usable).toBe(false);
  });

  it("Shift and a press choose a track too", () => {
    const s = scene("r13P1");
    show(TrackHeads, s);
    const [first, second] = qa("track-head");
    second!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, shiftKey: true, pointerId: 1, bubbles: true }));
    second!.dispatchEvent(new PointerEvent("pointerup", { button: 0, pointerId: 1, bubbles: true }));
    flushSync();
    expect(trackEdit.chosen).toEqual([s.song.playTarget, s.song.tracks[1]!.id]);
    expect(second!.classList.contains("selected")).toBe(true);
    first!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, pointerId: 1, bubbles: true }));
    first!.dispatchEvent(new PointerEvent("pointerup", { button: 0, pointerId: 1, bubbles: true }));
    flushSync();
    expect(trackEdit.chosen).toEqual([]);
  });
});

describe("the mixer", () => {
  it("a folder is a bus strip left of the returns, with its M and S", () => {
    show(MixerStrips, scene("r13P1Mixer"));
    const strips = qa("mixer-strip").map((el) => el.dataset.strip);
    expect(strips.slice(5, 9)).toEqual(["folder-901", "folder-902", "return-a", "return-b"]);
    const bus = qa("mixer-strip")[5]!;
    const buttons = [...bus.querySelectorAll<HTMLButtonElement>("button")];
    buttons.find((b) => text(b) === "M")!.click();
    buttons.find((b) => text(b) === "S")!.click();
    expect(app.sent).toEqual([
      { type: "toggleFolderMute", folder: 901 },
      { type: "toggleFolderSolo", folder: 901 },
    ]);
  });

  it("its meter is read from the telemetry after the mics", () => {
    const bytes = encodeTelemetry({ tracks: [[0.5, 0.5]], folders: [[0.25, 0.125], [1, 0]] }, 1, 0, 1);
    const t = decodeTelemetry(bytes);
    expect(Array.from(t.folderPeaks!)).toEqual([0.25, 0.125, 1, 0]);
    const levels = new Levels();
    levels.onTelemetry(t, 0);
    expect(levels.folderChannel(0)).toBe(6 + 2);
    expect(levels.folderChannel(2)).toBe(-1);
    expect(levels.bar(levels.folderChannel(1), 0).length).toBeGreaterThan(levels.bar(levels.folderChannel(0), 0).length);
  });

  it("names a folder's strip and its steps", () => {
    const s = scene("r13P1");
    expect(stripName(s.song, { kind: "folder", id: 901 }, s.library)).toBe("リズム");
    const ctx = { song: s.song, library: s.library };
    const row = (name: Parameters<typeof historyRowText>[0]["name"], what: Parameters<typeof historyRowText>[0]["what"]) =>
      historyRowText({ index: 1, step: 1, name, what, place: { kind: "arrange" } }, ctx);
    expect(row({ kind: "groupTracks" }, { kind: "folder", folder: { name: "リズム" }, count: 2 })).toContain("フォルダにまとめる");
    expect(row({ kind: "groupTracks" }, { kind: "folder", folder: { name: "リズム" }, count: 2 })).toContain("リズム ・ 2 トラック");
    expect(row({ kind: "intoFolder" }, { kind: "trackFolder", track: { number: 3, name: "ドラム" }, folder: { name: "リズム" } })).toContain("3 ドラム ・ リズム");
    expect(row({ kind: "mute" }, { kind: "strip", strip: { kind: "folder", folder: { name: "リズム" } } })).toContain("リズム");
  });
});

describe("the fake", () => {
  it("groups, places, folds and ungroups as Rust does", async () => {
    const s = scene("r13P1") as FakeState;
    s.song.folders = [];
    const transport = createFakeTransport(s);
    const ids = s.song.tracks.map((t) => t.id);
    let state = s as AppState;
    const run = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    await run({ type: "groupTracks", tracks: [ids[3]!, ids[1]!] });
    expect(state.song.tracks.map((t) => t.id)).toEqual([ids[0], ids[1], ids[3], ids[2], ids[4]]);
    const f = state.song.folders[0]!;
    expect(f.tracks).toEqual([ids[1], ids[3]]);
    await run({ type: "placeTrack", track: ids[2]!, to: 3, folder: f.id });
    expect(state.song.folders[0]!.tracks).toEqual([ids[1], ids[3], ids[2]]);
    await run({ type: "foldFolder", folder: f.id, folded: true });
    expect(state.song.folders[0]!.folded).toBe(true);
    await run({ type: "ungroupFolder", folder: f.id });
    expect(state.song.folders).toEqual([]);
  });
});
