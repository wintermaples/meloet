// The shelf's 「素材」 — the list (folders, rows, what a row says), the keys of the shelf in it, a row held and let go of
// over the arrange, the shelf part itself, and the fake's side.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, MaterialView, MaterialsView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeMaterials, reduceMaterials } from "../../../scenes";
import { setDropArea, setDropResolver } from "../../../src/features/arrange/fileDrag.svelte";
import { holdMaterial, materialDrag, materialDropCommand } from "../../../src/features/shelf/materialDrag.svelte";
import { keyText, materialCounts, materialDetail, materialModel, stepMaterial } from "../../../src/features/shelf/materialList";
import { cancelDrag } from "../../../src/state/drag.svelte";
import Shelf from "../../../src/features/shelf/Shelf.svelte";
import {
  materialPlayCommand,
  shelfConfirmCommand,
  shelfFavoriteCommand,
  shelfHasPick,
  shelfSampleCommand,
  shelfStatus,
  shelfStepCommand,
  shelfUi,
} from "../../../src/features/shelf/shelfUi.svelte";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const look = (more: Partial<{ query: string; favoritesOnly: boolean; open: Record<string, boolean> }> = {}) => ({
  query: "",
  favoritesOnly: false,
  open: {},
  ...more,
});
const ids = (view: MaterialsView, l = look()) => materialModel(view, l).rows.map((r) => r.item.id);

function item(more: Partial<MaterialView>): MaterialView {
  return { id: 1, folder: 1, path: "a.wav", lengthMs: null, tempoCenti: null, tempoGuessed: false, key: null, star: false, onlineOnly: false, ...more };
}

beforeEach(() => {
  shelfUi.query = "";
  shelfUi.favoritesOnly = false;
  shelfUi.materialsOpen = {};
  shelfUi.view = "materials";
});

describe("the list", () => {
  it("goes folder by folder in Rust's order, a heading each with its count", () => {
    const model = materialModel(fakeMaterials(), look());
    const heads = model.entries.filter((e) => e.kind === "heading");
    expect(heads.map((h) => [h.label, h.count])).toEqual([
      ["~/音の素材/ドラム", t("material.count", { count: 4 })],
      ["~/音の素材/ベース", t("material.count", { count: 2 })],
    ]);
    expect(model.rows.map((r) => r.name)).toEqual([
      "groove_02.wav",
      "kick_808_long.wav",
      "kick_tight_01.wav",
      "kickloop_120bpm.wav",
      "bass_Am_95bpm.flac",
      "sub_hit_F#.ogg",
    ]);
    expect(model.shown).toBe(6);
  });

  it("a folded heading keeps its count and hides its rows from ↑ ↓", () => {
    expect(ids(fakeMaterials(), look({ open: { "mf:1": false } }))).toEqual([21, 22]);
  });

  it("the query looks in the places and the folders; 「お気に入り」 keeps the starred", () => {
    expect(ids(fakeMaterials(), look({ query: "KICK loop" }))).toEqual([14]);
    expect(ids(fakeMaterials(), look({ query: "ベース" }))).toEqual([21, 22]);
    const starred = materialModel(fakeMaterials(), look({ favoritesOnly: true }));
    expect(starred.rows.map((r) => r.item.id)).toEqual([13]);
    expect(starred.entries.filter((e) => e.kind === "heading")).toHaveLength(1);
    expect(materialCounts(fakeMaterials())).toEqual({ all: 6, favorites: 1 });
  });

  it("a row says its length, its bars at its tempo against the song's, and its key", () => {
    expect(materialDetail(item({ lengthMs: 400 }), 96, 4)).toBe("0.4 秒");
    expect(materialDetail(item({ lengthMs: 1200, key: { root: 0, minor: false } }), 96, 4)).toBe("1.2 秒 ・ C");
    expect(materialDetail(item({ lengthMs: 12_400 }), 96, 4)).toBe("12 秒");
    expect(materialDetail(item({ lengthMs: 4000, tempoCenti: 12_000 }), 96, 4)).toBe("2 小節 ・ 120 → 96");
    expect(materialDetail(item({ lengthMs: 3000, tempoCenti: 12_000 }), 96, 4)).toBe("1.5 小節 ・ 120 → 96");
    expect(materialDetail(item({ lengthMs: 10_105, tempoCenti: 9_500, key: { root: 9, minor: true } }), 96, 4)).toBe("4 小節 ・ 95 → 96 ・ Am");
    expect(materialDetail(item({ tempoCenti: 9_250 }), 96, 3)).toBe("92.5 → 96");
    expect(materialDetail(item({ key: { root: 6, minor: false } }), 96, 4)).toBe("F#");
    expect(keyText({ root: 10, minor: true })).toBe("A#m");
  });

  it("↑ ↓ start at an end and stop at the ends", () => {
    const rows = materialModel(fakeMaterials(), look()).rows;
    expect(stepMaterial(rows, null, 1)?.item.id).toBe(11);
    expect(stepMaterial(rows, null, -1)?.item.id).toBe(22);
    expect(stepMaterial(rows, 14, 1)?.item.id).toBe(21);
    expect(stepMaterial(rows, 22, 1)?.item.id).toBe(22);
    expect(stepMaterial([], null, 1)).toBeNull();
  });
});

describe("the keys of the shelf on 「素材」", () => {
  it("↑ ↓ choose (and sound), Enter places at the play line, Space stops or plays again, F stars", () => {
    const s: AppState = scene("shelfMaterials");
    expect(shelfStepCommand(s, 1)).toEqual({ type: "selectMaterial", material: 21 });
    expect(shelfStepCommand(s, -1)).toEqual({ type: "selectMaterial", material: 13 });
    expect(shelfConfirmCommand(s)).toEqual({ type: "placeMaterial", material: 14, at: null });
    expect(shelfSampleCommand(s)).toEqual({ type: "stopMaterial" });
    expect(shelfFavoriteCommand(s)).toEqual({ type: "toggleMaterialStar", material: 14 });
    expect(shelfHasPick(s)).toBe(true);
    expect(shelfStatus(s)).toBeNull();
    const stopped: AppState = { ...s, shelf: { ...s.shelf, material: { material: 14, state: "stopped" } } };
    expect(shelfSampleCommand(stopped)).toEqual({ type: "selectMaterial", material: 14 });
    expect(materialPlayCommand(s, 12)).toEqual({ type: "selectMaterial", material: 12 });
  });

  it("nothing is placed while counting in or recording", () => {
    const s: AppState = scene("shelfMaterials");
    const busy: AppState = { ...s, transport: { ...s.transport, state: "recording" } };
    expect(shelfConfirmCommand(busy)).toBeNull();
  });
});

describe("a row held and let go of over the arrange", () => {
  let gone: (() => void)[] = [];
  afterEach(() => {
    for (const g of gone) g();
    gone = [];
  });

  it("goes in a row where it is let go of, and nowhere outside the clip area", () => {
    gone.push(setDropResolver((x) => ({ track: x > 500 ? 3 : null, tick: 7680 })));
    gone.push(setDropArea(() => new DOMRect(400, 100, 600, 400)));
    expect(materialDropCommand(14, 700, 200)).toEqual({ type: "placeMaterial", material: 14, at: { track: 3, tick: 7680 } });
    expect(materialDropCommand(14, 450, 200)).toEqual({ type: "placeMaterial", material: 14, at: { track: null, tick: 7680 } });
    expect(materialDropCommand(14, 100, 200)).toBeNull();
  });

  it("is a drag only once the pointer moves; Esc puts nothing", () => {
    gone.push(setDropResolver(() => ({ track: null, tick: 0 })));
    gone.push(setDropArea(() => new DOMRect(0, 0, 2000, 2000)));
    const sent: Command[] = [];
    const press = (type: string, x: number, y: number) => new PointerEvent(type, { clientX: x, clientY: y, button: 0 });
    holdMaterial(press("pointerdown", 10, 10), 14, "kickloop_120bpm.wav", 8, (c) => sent.push(c));
    window.dispatchEvent(press("pointermove", 11, 11));
    expect(materialDrag.at).toBeNull();
    window.dispatchEvent(press("pointerup", 11, 11));
    expect(sent).toEqual([]);

    holdMaterial(press("pointerdown", 10, 10), 14, "kickloop_120bpm.wav", 8, (c) => sent.push(c));
    window.dispatchEvent(press("pointermove", 60, 40));
    expect(materialDrag).toMatchObject({ material: 14, at: { x: 60, y: 40 }, quarters: 8 });
    expect(cancelDrag()).toBe(true);
    window.dispatchEvent(press("pointerup", 60, 40));
    expect(sent).toEqual([]);

    holdMaterial(press("pointerdown", 10, 10), 14, "kickloop_120bpm.wav", 8, (c) => sent.push(c));
    window.dispatchEvent(press("pointermove", 60, 40));
    window.dispatchEvent(press("pointerup", 60, 40));
    expect(sent).toEqual([{ type: "placeMaterial", material: 14, at: { track: null, tick: 0 } }]);
    expect(materialDrag.material).toBeNull();
  });
});

describe("the shelf on 「素材」", () => {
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
  });
  const show = (state: AppState) => {
    app.setState(state);
    mounted = mount(Shelf, { target });
    flushSync();
  };
  const q = (sel: string) => target.querySelector<HTMLElement>(sel);
  const all = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];

  it("opens on the materials while one is chosen, with its rows, and the presses send intents", () => {
    show(scene("shelfMaterials"));
    expect(q('[data-test="shelf-materials"]')?.textContent?.trim()).toBe("素材 6");
    expect(all('[data-test="material-folder"]')).toHaveLength(2);
    const rows = all('[data-test="material-row"]');
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toContain("kickloop_120bpm.wav");
    const chosen = q('[data-material="14"]')!;
    expect(chosen.classList.contains("selected")).toBe(true);
    expect(chosen.querySelector('[data-test="material-detail"]')?.textContent).toBe("2 小節 ・ 120 → 96");
    chosen.querySelector<HTMLElement>('[data-test="material-play"]')!.click();
    q('[data-material="12"] [data-test="material-star"]')!.click();
    q('[data-material="12"]')!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    window.dispatchEvent(new PointerEvent("pointerup", { button: 0 }));
    q('[data-test="material-add-folder"]')!.click();
    expect(app.sent).toEqual([
      { type: "stopMaterial" },
      { type: "toggleMaterialStar", material: 12 },
      { type: "selectMaterial", material: 12 },
      { type: "addMaterialFolder" },
    ]);
    expect(q('[data-test="materials-hint"]')?.textContent).toBe(t("material.hint"));
  });

  it("a right press on a material row neither chooses nor plays it", () => {
    show(scene("shelfMaterials"));
    app.sent.length = 0;
    q('[data-material="12"]')!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 2 }));
    window.dispatchEvent(new PointerEvent("pointerup", { button: 2 }));
    flushSync();
    expect(app.sent).toEqual([]);
  });

  it("marks a row only in the cloud in place of its length, and it is chosen and placed like any other", () => {
    show(scene("shelfMaterialsOnlineOnly"));
    const cloud = q('[data-material="15"]')!;
    expect(cloud.querySelector('[data-test="material-online-only"]')?.textContent).toBe("クラウドにだけあります");
    expect(cloud.querySelector('[data-test="material-detail"]')).toBeNull();
    expect(cloud.querySelector(".name")?.textContent).toBe("fill_snare_100bpm.wav");
    const chosen = q('[data-material="23"]')!;
    expect(chosen.querySelector('[data-test="material-loading"]')).not.toBeNull();
    expect(chosen.querySelector('[data-test="material-online-only"]')).toBeNull();
    expect(all('[data-test="material-online-only"]')).toHaveLength(1);
    expect(q('[data-material="14"] [data-test="material-online-only"]')).toBeNull();
    app.sent.length = 0;
    cloud.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    window.dispatchEvent(new PointerEvent("pointerup", { button: 0 }));
    expect(app.sent).toEqual([{ type: "selectMaterial", material: 15 }]);
  });

  it("with no folder says how to add one", () => {
    shelfUi.view = "materials";
    const s = scene("shelfMaterialsEmpty");
    show(s);
    q('[data-test="shelf-materials"]')!.click();
    flushSync();
    expect(q('[data-test="materials-empty"]')?.textContent).toBe(t("material.empty"));
    expect(q('[data-test="materials-hint"]')).toBeNull();
  });
});

describe("the fake", () => {
  it("marks the chosen row sounding, stars, takes a folder off and says what was placed", () => {
    const s = scene("shelfMaterials");
    const chosen = reduceMaterials(s, { type: "selectMaterial", material: 12 })!;
    expect(chosen).toEqual([{ section: "shelf", value: { ...s.shelf, material: { material: 12, state: "playing" } } }]);
    const starred = reduceMaterials(s, { type: "toggleMaterialStar", material: 12 })![0]!.value as MaterialsView;
    expect(starred.items.find((i) => i.id === 12)?.star).toBe(true);
    const off = reduceMaterials(s, { type: "removeMaterialFolder", folder: 1 })![0]!.value as MaterialsView;
    expect(off.folders.map((f) => f.id)).toEqual([2]);
    expect(off.items.every((i) => i.folder === 2)).toBe(true);
    const placed = reduceMaterials(s, { type: "placeMaterial", material: 14, at: { track: null, tick: 7680 } })!;
    expect(placed[0]).toMatchObject({ section: "status", value: { message: { id: "audioImported", file: "kickloop_120bpm.wav", tick: 7680 } } });
    expect(reduceMaterials(s, { type: "undo" })).toBeNull();
  });

  it("says a row only in the cloud is fetched as it is tried or placed", () => {
    const s = scene("shelfMaterialsOnlineOnly");
    const said = { section: "status", value: { message: { id: "materialOnlineOnly" } } };
    expect(reduceMaterials(s, { type: "selectMaterial", material: 15 })).toEqual([
      { section: "shelf", value: { ...s.shelf, material: { material: 15, state: "loading" } } },
      said,
    ]);
    expect(reduceMaterials(s, { type: "placeMaterial", material: 15, at: { track: null, tick: 0 } })).toEqual([said]);
    expect(reduceMaterials(s, { type: "selectMaterial", material: 12 })).toHaveLength(1);
  });
});
