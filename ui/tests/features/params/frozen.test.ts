// The params panel of a frozen track's sound and inserts (spec 3 M7: nothing in its baked sound changes, and core refuses it at the
// door): its rows, its plugin's window button, the knob ties of its rows and the marks that add lanes are shown disabled and send
// nothing. A track whose baked sound only stands in is not frozen.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, FreezeState, TrackView } from "../../../src/bridge";
import { fakeScene, FAKE_TABLES, fakeParamTable } from "../../../scenes";
import { ParamTableBook } from "../../../src/bridge/paramTable";
import { EFFECT_PARAMS } from "../../../src/bridge/types";
import ParamsPanel from "../../../src/features/params/ParamsPanel.svelte";
import { contextMenu } from "../../../src/parts/menu/contextMenuState.svelte";
import { paramUi } from "../../../src/state/paramUi.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
const book = { current: new ParamTableBook(async (table) => fakeParamTable(table)) };
vi.mock("../../../src/bridge", async (importOriginal) => ({ ...(await importOriginal<object>()), paramTable: () => book.current }));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  paramUi.query = "";
  paramUi.typing = null;
  book.current = new ParamTableBook(async (table) => fakeParamTable(table));
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
});

const scene = (name: string): AppState => structuredClone(fakeScene(name)!.state);
function freeze(track: TrackView | undefined, state: FreezeState): void {
  track!.freeze = { state, percent: null, standIn: state === "standIn" ? "overload" : null, blocked: null, packed: false };
}
async function show(s: AppState, table: number | null = null): Promise<void> {
  app.setState(s);
  mounted = mount(ParamsPanel, { target, props: { onfold: () => {} } });
  flushSync();
  book.current.show(table);
  for (let i = 0; i < 5; i++) await Promise.resolve();
  flushSync();
}
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];
function rightPress(el: Element): void {
  el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
  flushSync();
}
function key(el: Element, k: string): void {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
  flushSync();
}

describe("a plugin of a frozen track", () => {
  it("the instrument's window button is disabled and sends nothing; standing in, it opens", async () => {
    const s = scene("paramMany");
    freeze(s.song.tracks[0], "frozen");
    await show(s, FAKE_TABLES.surge);
    const button = q<HTMLButtonElement>("[data-test=params-window]")!;
    expect(button.disabled).toBe(true);
    button.click();
    expect(app.sent).toEqual([]);
    unmount(mounted!);
    freeze(s.song.tracks[0], "standIn");
    await show(s, FAKE_TABLES.surge);
    expect(q<HTMLButtonElement>("[data-test=params-window]")!.disabled).toBe(false);
  });

  it("an insert's rows: unusable, a switch and Enter send nothing, no knob tie and no lane to add", async () => {
    const s = scene("paramNoWindow");
    freeze(s.song.tracks[3], "preparing");
    await show(s, FAKE_TABLES.mossy);
    const rows = qa("[data-test=param-row]");
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.every((r) => r.classList.contains("unusable"))).toBe(true);
    const sw = rows.find((r) => r.dataset.param === "1")!;
    (sw.querySelector("[data-test=param-switch]") as HTMLButtonElement).click();
    flushSync();
    rightPress(sw);
    expect(contextMenu.open).toBeNull();
    sw.querySelector<HTMLElement>("[data-test=param-automation]")!.click();
    key(q("[data-test=params-list] .list")!, "Enter");
    expect(app.sent.filter((c) => c.type !== "selectParam")).toEqual([]);
    expect(sw.querySelector("[data-test=param-automation]")!.getAttribute("aria-disabled")).toBe("true");
  });
});

describe("a built-in effect of a frozen track", () => {
  it("every row is disabled: a switch, Enter and a step send nothing; no knob tie, no lane to add", async () => {
    const s = scene("paramsDelay");
    const track = s.song.tracks[1]!;
    const sel = s.params.selected!;
    if (sel.kind !== "builtin") throw new Error("the scene shows a built-in effect");
    sel.insert = { strip: { kind: "track", id: track.id }, slot: 0 };
    sel.row = EFFECT_PARAMS.delay.findIndex((p) => p.id === "sync");
    freeze(track, "frozen");
    await show(s);
    key(q("[data-test=params-list] .list")!, "Enter");
    const rows = qa("[data-test=param-row]");
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.every((r) => r.classList.contains("disabled"))).toBe(true);
    const sw = rows.find((r) => r.querySelector("[data-test=param-switch]"))!;
    (sw.querySelector("[data-test=param-switch]") as HTMLButtonElement).click();
    (rows[0]!.querySelector("[data-test=param-next]") as HTMLButtonElement | null)?.click();
    rightPress(sw);
    expect(contextMenu.open).toBeNull();
    for (const mark of qa("[data-test=param-automation]")) {
      expect(mark.getAttribute("aria-disabled")).toBe("true");
      mark.click();
    }
    flushSync();
    expect(app.sent).toEqual([]);
  });
});

describe("the sound of a frozen track", () => {
  it("the knobs of a sound that comes with meloet are disabled and send nothing", async () => {
    const s = scene("paramsSoundKnobs");
    const sel = s.params.selected!;
    if (sel.kind !== "sound") throw new Error("the scene shows a sound");
    freeze(s.song.tracks.find((x) => x.id === sel.track), "frozen");
    await show(s);
    const rows = qa("[data-test=param-row]");
    expect(rows).toHaveLength(4);
    expect(rows.every((r) => r.classList.contains("disabled"))).toBe(true);
    const slider = rows[0]!.querySelector<HTMLElement>("[role=slider]")!;
    key(slider, "ArrowRight");
    key(q("[data-test=sound-knobs]")!, "Enter");
    expect(q("[data-test=param-input]")).toBeNull();
    rightPress(rows[0]!);
    expect(contextMenu.open).toBeNull();
    expect(app.sent.filter((c) => c.type !== "selectParam")).toEqual([]);
  });

  it("a sound of the song's audio: its rows and its layout are disabled", async () => {
    const s = scene("r14E4Keys");
    const sel = s.params.selected!;
    if (sel.kind !== "sound") throw new Error("the scene shows a sound");
    freeze(s.song.tracks.find((x) => x.id === sel.track), "frozen");
    await show(s);
    expect(q("[data-test=sampler-panel]")).not.toBeNull();
    expect(q<HTMLButtonElement>("[data-test=sampler-layout-onsets]")!.disabled).toBe(true);
    (q("[data-test=sampler-row-loop] [data-test=sampler-switch]") as HTMLButtonElement).click();
    q<HTMLButtonElement>("[data-test=sampler-layout-onsets]")!.click();
    flushSync();
    expect(app.sent).toEqual([]);
  });

  it("↑ ↓ still choose a knob, as in the other lists of a frozen track: choosing changes nothing of the sound", async () => {
    const s = scene("paramsSoundKnobs");
    const sel = s.params.selected!;
    if (sel.kind !== "sound") throw new Error("the scene shows a sound");
    freeze(s.song.tracks.find((x) => x.id === sel.track), "frozen");
    await show(s);
    key(q("[data-test=sound-knobs]")!, "ArrowDown");
    expect(app.sent.map((c) => c.type)).toEqual(["selectParam"]);
  });

  it("「音源を入れかえる…」 is disabled and opens no shelf; standing in, it opens it", async () => {
    const s = scene("paramsSoundKnobs");
    const sel = s.params.selected!;
    if (sel.kind !== "sound") throw new Error("the scene shows a sound");
    const track = s.song.tracks.find((x) => x.id === sel.track);
    freeze(track, "frozen");
    await show(s);
    const replace = q<HTMLButtonElement>("[data-test=params-replace-sound]")!;
    expect(replace.disabled).toBe(true);
    replace.click();
    expect(app.sent).toEqual([]);
    unmount(mounted!);
    freeze(track, "standIn");
    await show(s);
    q<HTMLButtonElement>("[data-test=params-replace-sound]")!.click();
    expect(app.sent.map((c) => c.type)).toEqual(["openShelf"]);
  });

  it("a sound of the song's audio that a frozen track plays too: disabled on a track that is not frozen, as a change changes both", async () => {
    const s = scene("r14E4Keys");
    const sel = s.params.selected!;
    if (sel.kind !== "sound") throw new Error("the scene shows a sound");
    const mine = s.song.tracks.find((x) => x.id === sel.track)!;
    const other = s.song.tracks.find((x) => x.id !== sel.track && x.kind.kind === "keys")!;
    other.sound = structuredClone(mine.sound);
    freeze(other, "frozen");
    await show(s);
    expect(q<HTMLButtonElement>("[data-test=sampler-layout-onsets]")!.disabled).toBe(true);
    (q("[data-test=sampler-row-loop] [data-test=sampler-switch]") as HTMLButtonElement).click();
    q<HTMLButtonElement>("[data-test=sampler-layout-onsets]")!.click();
    flushSync();
    expect(app.sent).toEqual([]);
    // Its own sound may still be replaced: that changes this track only.
    expect(q<HTMLButtonElement>("[data-test=params-replace-sound]")!.disabled).toBe(false);
    unmount(mounted!);
    freeze(other, "standIn");
    await show(s);
    expect(q<HTMLButtonElement>("[data-test=sampler-layout-onsets]")!.disabled).toBe(false);
  });
});

describe("an insert of a frozen track, beyond its rows", () => {
  /** The EQ of 2 ベース, in its first slot, with 「帯域 3」 chosen. */
  async function eq(state: FreezeState = "frozen"): Promise<void> {
    const s = scene("r14M5");
    freeze(s.song.tracks[1], state);
    await show(s);
    q("[data-test=eq-graph] .graph")!.getBoundingClientRect = () => new DOMRect(0, 0, 300, 144);
  }

  it("「とばす」 is disabled and sends nothing; standing in, it sends", async () => {
    await eq();
    const bypass = q<HTMLButtonElement>("[data-test=params-bypass]")!;
    expect(bypass.disabled).toBe(true);
    bypass.click();
    expect(app.sent).toEqual([]);
    unmount(mounted!);
    await eq("standIn");
    q<HTMLButtonElement>("[data-test=params-bypass]")!.click();
    expect(app.sent.map((c) => c.type)).toEqual(["toggleBypass"]);
  });

  it("a preset cannot be used; the list still opens, and 「いまの設定を残す…」 still works", async () => {
    await eq();
    q<HTMLButtonElement>("[data-test=preset-button]")!.click();
    flushSync();
    const rows = qa("[data-test=preset-factory]") as HTMLButtonElement[];
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.every((r) => r.disabled)).toBe(true);
    rows[0]!.click();
    expect(app.sent).toEqual([]);
    expect(q<HTMLButtonElement>("[data-test=preset-save]")!.disabled).toBe(false);
  });

  it("the EQ: 「＋ 帯域」 is disabled, 「スペクトル」 is not; the drawn view takes no drag, double click, wheel or menu", async () => {
    await eq();
    const add = q<HTMLButtonElement>("[data-test=eq-add]")!;
    expect(add.disabled).toBe(true);
    add.click();
    const hit = q("[data-test=eq-hit]")!;
    expect(hit.classList.contains("locked")).toBe(true);
    const point = (type: string, x: number, y: number) =>
      hit.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true }));
    // Over every point of the view and between them.
    for (let x = 0; x <= 300; x += 15)
      for (let y = 0; y <= 144; y += 12) {
        point("pointerdown", x, y);
        point("pointermove", x + 20, y - 10);
        point("pointerup", x + 20, y - 10);
        point("dblclick", x, y);
        point("contextmenu", x, y);
        hit.dispatchEvent(new WheelEvent("wheel", { clientX: x, clientY: y, deltaY: -100, bubbles: true, cancelable: true }));
      }
    flushSync();
    expect(contextMenu.open).toBeNull();
    expect(app.sent).toEqual([]);
    q<HTMLButtonElement>("[data-test=eq-spectrum]")!.click();
    expect(app.sent.map((c) => c.type)).toEqual(["setEqSpectrum"]);
  });

  it("「何の音で下げるか」 is disabled and opens nothing", async () => {
    const s = scene("presetsNone");
    freeze(s.song.tracks[0], "frozen");
    await show(s);
    const button = q<HTMLButtonElement>("[data-test=param-key-button]")!;
    expect(button.disabled).toBe(true);
    button.click();
    flushSync();
    expect(contextMenu.open).toBeNull();
    expect(app.sent).toEqual([]);
  });
});
