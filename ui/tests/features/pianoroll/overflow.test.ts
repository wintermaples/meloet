// The overflow parts of the piano roll (spec 3 "Fitting in the smallest window", Piano roll tool row and CC tab row; mocks
// LA-Worst720, LA-ComposeShelf720, LA-Rows1280): the order the parts leave in, the rows in row order, what each row does, Esc, and
// that the closed button does not change while only the song moves.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import LowerBand from "../../../src/shell/LowerBand.svelte";
import { fold } from "../../../src/parts/fit";
import { closeMenu, menuVisible } from "../../../src/parts/menu/openMenu";
import { CC_ORDER, TOOLBAR_ORDER } from "../../../src/features/pianoroll/toolbarFit";
import { ccLanes, prPanels, velocityLane } from "../../../src/features/pianoroll/band.svelte";
import { metrics } from "../../../src/state/metrics.svelte";
import { prView } from "../../../src/state/view.svelte";
import * as app from "../../support/fake-app.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import { take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  // CC 7 and CC 11 besides the pedal, so 「そのほかの CC」 has a list.
  takeNotes: (id: number) =>
    Promise.resolve(
      take([[0, TPQ, 60]], id, {
        controlTicks: Uint32Array.from([0, TPQ / 48, TPQ / 24, TPQ / 12]),
        controlKinds: Uint8Array.from([0, 0, 0, 0]),
        controlNumbers: Uint8Array.from([64, 64, 7, 11]),
        controlValues: Int16Array.from([127, 0, 90, 64]),
      }),
    ),
}));

describe("the orders (toolbarFit.ts)", () => {
  // Every part adds 10 but the ones named; what never leaves is 500; the overflow button with its gap 40.
  const toolWidths = { base: 500, pattern: 10, ghost: 10, keys: 10, info: 10, scale: 100, ear: 60, triplet: 60, grid: 80, zoom: 60, step: 70 };
  const inside = (available: number) => [...fold(TOOLBAR_ORDER, available, toolWidths, { pattern: 5 }, 40).inOverflow];

  it("tool row: its own hiding first (pattern label, ghost label, keys, track name), then from the right end one at a time", () => {
    const sum = Object.values(toolWidths).reduce((a, b) => a + b, 0);
    expect(sum).toBe(970);
    expect(fold(TOOLBAR_ORDER, sum, toolWidths, { pattern: 5 }, 40).inOverflow.size).toBe(0);
    // The own hiding leaves 935 (the pattern label to its ▾ of 5); nothing goes into the overflow part yet.
    expect(inside(935)).toEqual([]);
    expect(fold(TOOLBAR_ORDER, 935, toolWidths, { pattern: 5 }, 40).shown).toMatchObject({ pattern: false, ghost: false, keys: false, info: false });
    // One px less: 「スケール固定」 with its ▾ goes, and the button comes (935 − 100 + 40 = 875).
    expect(inside(934)).toEqual(["scale"]);
    expect(inside(875)).toEqual(["scale"]);
    expect(inside(874)).toEqual(["scale", "ear"]);
    expect(inside(0)).toEqual(["scale", "ear", "triplet", "grid", "zoom", "step"]);
  });

  it("CC row: the counts all together first, then 「そのほかの CC」, modulation, pitch bend, 「にごり」, sustain", () => {
    const w = { base: 100, counts: 120, other: 100, modulation: 110, pitchBend: 90, pedal: 60, sustain: 80 };
    const r = (available: number) => fold(CC_ORDER, available, w, {}, 40);
    expect(r(660).inOverflow.size).toBe(0);
    expect(r(659).shown.counts).toBe(false);
    expect(r(659).inOverflow.size).toBe(0);
    expect([...r(539).inOverflow]).toEqual(["other"]);
    expect([...r(0).inOverflow]).toEqual(["other", "modulation", "pitchBend", "pedal", "sustain"]);
  });
});

// ---- The band in jsdom, with widths given by hand ----

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  prPanels.list = true;
  prPanels.inspector = true;
  prView.tool = "select";
  ccLanes.open = [];
  ccLanes.other = null;
  velocityLane.open = true;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (menuVisible()) closeMenu();
  if (mounted) unmount(mounted);
  mounted = null;
  vi.restoreAllMocks();
  target.remove();
  document.body.innerHTML = "";
});

// jsdom has no layout: the CSS gaps and paddings read as 0. The tool row: what never leaves is 0 (the tools are as wide as
// their keys, each 0 + space.1), the parts that can leave are their copies in the ruler; the labels of 「パターン ▾」 and
// 「ほかのトラックも見る」 30 each (the pattern's ▾ that stays is part.metronomemenu.width). The CC row: the tabs and their counts
// are their copies in the ruler; 「▸ ベロシティ」 70.
const TOOL: Record<string, number> = { step: 60, zoom: 50, grid: 80, triplet: 60, ear: 50, scale: 120, scaleStub: 20 };
const TOOL_ALL = 440;
const LABEL = 30;
/** The row with everything in it. */
const toolFull = () => TOOL_ALL + 2 * LABEL + keysWidth();
/** The row after its own hiding: the parts that can leave the row and the pattern's ▾. */
const toolOwn = () => TOOL_ALL + metrics.px("part.metronomemenu.width");
const CC: Record<string, number> = { sustain: 80, pitchBend: 90, modulation: 110, other: 100, sustainCount: 40, pitchBendCount: 30, modulationCount: 40, otherCount: 30 };
const keysWidth = () => 3 * metrics.px("space.1");
function widths(tool: number, ccRow: number): void {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    if (this.classList.contains("toolbar")) return tool;
    if (this.classList.contains("cc-row")) return ccRow;
    return 1280;
  });
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    const r = this.dataset.r;
    if (r !== undefined) return (this.closest(".toolbar") ? TOOL[r] : CC[r]) ?? 0;
    if (this.closest(".toolbar .ruler") && this.classList.contains("m-btn")) return LABEL;
    if (this.classList.contains("tools")) return this.querySelectorAll('[data-test="pr-tool-key"]').length * metrics.px("space.1");
    if (this.dataset.test === "pr-velocity-open") return 70;
    return 0;
  });
}
function show(state: AppState, tool: number, ccRow = 2000): void {
  if (mounted) unmount(mounted);
  vi.restoreAllMocks();
  widths(tool, ccRow);
  app.setState(state);
  mounted = mount(LowerBand, { target, props: { band: "pianoRoll", height: 640 } });
  flushSync();
}
const settle = async () => {
  for (let i = 0; i < 3; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
};
const scene = () => structuredClone(fakeScene("pianoRoll")!.state);
const withTakes = () => structuredClone(fakeScene("pianoRollTakes")!.state);
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const toolButton = () => q<HTMLButtonElement>('[data-test="pr-tool-overflow"]');
const ccButton = () => q<HTMLButtonElement>('[data-test="pr-cc-overflow"]');
const list = (test: string) => document.querySelector<HTMLElement>(`[data-test="${test}-list"]`);
const sub = (test: string) => document.querySelector<HTMLElement>(`[data-test="${test}-list-sub"]`);
const labels = (el: HTMLElement | null) => [...el!.querySelectorAll("button.row .label")].map((e) => e.textContent);
/** The rows of the list itself, not of an open ▸ list. */
const topRows = (test: string) => [...list(test)!.querySelectorAll<HTMLButtonElement>("button.row")].filter((b) => !b.closest(".sub"));
const topLabels = (test: string) => topRows(test).map((b) => b.querySelector(".label")!.textContent);
const click = (el: HTMLElement | null | undefined) => {
  el!.click();
  flushSync();
};
const inRow = (test: string) => q(`[data-test="${test}"]`) !== null;

describe("the tool row", () => {
  it("a part stays in its row while it fits: no overflow part", () => {
    show(scene(), toolFull());
    expect(toolButton()).toBeNull();
    expect(inRow("pr-ghost")).toBe(true);
    expect(q('[data-test="pr-pattern-open"]')!.textContent).toBe("パターン ▾");
    for (const test of ["pr-step-input", "pr-zoom-out", "pr-grid", "pr-triplet", "pr-ear", "pr-scale-lock", "pr-scale-menu"]) expect(inRow(test)).toBe(true);
    expect(q('[data-test="pr-tool-key"]')).not.toBeNull();
  });

  it("the row's own hiding comes first; one px less than that, 「スケール固定」 and its ▾ leave", () => {
    show(scene(), toolOwn());
    expect(q('[data-test="pr-tool-key"]')).toBeNull();
    expect(inRow("pr-ghost")).toBe(false);
    expect(q('[data-test="pr-pattern-open"]')!.textContent).toBe("▾");
    expect(toolButton()).toBeNull();
    show(scene(), toolOwn() - 1);
    expect(inRow("pr-scale-lock")).toBe(false);
    expect(inRow("pr-scale-menu")).toBe(false);
    expect(inRow("pr-ear")).toBe(true);
    expect(toolButton()!.textContent).toBe("…▾");
    // It is the last thing of the row.
    expect(toolButton()!.nextElementSibling!.classList.contains("ruler")).toBe(true);
  });

  it("with no room: every part that can leave is in it, in row order; 「▾ ピアノロール」, the take switch, the ghost ▾ and the tools stay", () => {
    show(withTakes(), 0);
    for (const test of ["pr-step-input", "pr-zoom-out", "pr-zoom-in", "pr-grid", "pr-triplet", "pr-ear", "pr-scale-lock"]) expect(inRow(test)).toBe(false);
    for (const test of ["pr-fold", "pr-take", "pr-ghost-menu", "pr-pattern-open", "pr-tool-select", "pr-tool-draw", "pr-chord-menu", "pr-tool-erase"])
      expect(inRow(test)).toBe(true);
    click(toolButton());
    expect(topLabels("pr-tool-overflow")).toEqual(["1 音ずつ", "横に縮小", "横に拡大", "グリッド 1/16", "三連符", "耳コピ", "スケール固定 C メジャー"]);
  });

  it("the rows do what the parts do: on / off rows with checks, − ＋ with their keys, and the list closes after a press", () => {
    const s = scene();
    s.pianoRoll.grid.triplet = true;
    show(s, 0);
    click(toolButton());
    const rows = topRows("pr-tool-overflow");
    expect(rows.map((r) => r.getAttribute("aria-checked"))).toEqual(["false", null, null, null, "true", "false", String(s.pianoRoll.scale.lock)]);
    expect(rows[1]!.querySelector(".key")?.textContent).toBe("Ctrl −");
    expect(rows[2]!.querySelector(".key")?.textContent).toBe("Ctrl +");
    click(rows[4]);
    expect(app.sent).toEqual([{ type: "setGrid", division: s.pianoRoll.grid.division, triplet: false }]);
    expect(list("pr-tool-overflow")).toBeNull();
  });

  it("「グリッド」 is a ▸ row with the grid list; choosing a grid sends it", () => {
    const s = scene();
    show(s, 0);
    click(toolButton());
    const grid = topRows("pr-tool-overflow")[3]!;
    expect(grid.getAttribute("aria-haspopup")).toBe("menu");
    click(grid);
    const rows = [...sub("pr-tool-overflow")!.querySelectorAll<HTMLButtonElement>("button.row")];
    expect(rows.find((r) => r.getAttribute("aria-checked") === "true")?.textContent).toContain("1/16");
    click(rows.find((r) => r.textContent?.includes("1/8"))!);
    expect(app.sent).toEqual([{ type: "setGrid", division: 8, triplet: s.pianoRoll.grid.triplet }]);
  });

  it("「スケール固定」 is a ▸ row: on and off (as the menu bar), then the kinds and the roots; a scale turns the lock on", () => {
    const s = scene();
    s.pianoRoll.scale = { root: 0, mode: "major", lock: true, highlight: false };
    show(s, 0);
    click(toolButton());
    const scale = topRows("pr-tool-overflow")[6]!;
    expect(scale.getAttribute("aria-checked")).toBe("true");
    click(scale);
    const child = sub("pr-tool-overflow")!;
    expect([...child.querySelectorAll(".head")].map((h) => h.textContent)).toEqual(["種類", "主音"]);
    const rows = [...child.querySelectorAll<HTMLButtonElement>("button.row")];
    expect(rows.slice(0, 2).map((r) => [r.textContent?.trim(), r.getAttribute("aria-checked")])).toEqual([
      ["オン", "true"],
      ["オフ", "false"],
    ]);
    click(rows[1]);
    expect(app.sent).toEqual([{ type: "setMusicalScale", root: 0, mode: "major", lock: false, highlight: false }]);
  });

  it("disabled rows: 「スケール固定」 on a drum track, 「1 音ずつ」 while the song moves", () => {
    const drums = structuredClone(fakeScene("drumRoll")!.state);
    show(drums, 0);
    click(toolButton());
    const rows = topRows("pr-tool-overflow");
    expect(rows.at(-1)!.disabled).toBe(true);
    expect(rows.at(-1)!.getAttribute("aria-haspopup")).toBeNull();
    closeMenu();
    const playing = scene();
    playing.transport.state = "playing";
    show(playing, 0);
    click(toolButton());
    expect(topRows("pr-tool-overflow")[0]!.disabled).toBe(true);
  });

  it("Esc closes the list at the menus' turn and gives the focus back to …▾", async () => {
    show(scene(), 0);
    const b = toolButton()!;
    b.focus();
    b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    await settle();
    expect(list("pr-tool-overflow")!.contains(document.activeElement)).toBe(true);
    expect(menuVisible()).toBe(true);
    closeMenu();
    flushSync();
    expect(list("pr-tool-overflow")).toBeNull();
    expect(document.activeElement).toBe(b);
  });
});

describe("the CC tab row", () => {
  it("with room: the counts and every tab; no overflow part", async () => {
    show(scene(), 2000);
    await settle();
    expect(ccButton()).toBeNull();
    expect(q('[data-test="pr-cc-sustain"]')!.textContent).toMatch(/CC 64/);
    expect(inRow("pr-cc-other")).toBe(true);
  });

  it("the counts hide first, all together; then 「そのほかの CC」 leaves for the overflow part", async () => {
    // Tabs 380, counts 3 × 35 + the gaps (jsdom: space.2 of the scale); 「▸ ベロシティ」 is not there (its lane is open).
    show(scene(), 2000, 380);
    await settle();
    expect(q('[data-test="pr-cc-sustain"]')!.textContent?.trim()).toBe("▸サステイン");
    expect(ccButton()).toBeNull();
    show(scene(), 2000, 379);
    await settle();
    expect(inRow("pr-cc-other")).toBe(false);
    expect(inRow("pr-cc-modulation")).toBe(true);
    click(ccButton());
    expect(topLabels("pr-cc-overflow")).toEqual(["そのほかの CC"]);
  });

  it("with no room: the tabs in row order; 「▸ ベロシティ」 never leaves; each row opens its lane", async () => {
    velocityLane.open = false;
    show(scene(), 2000, 0);
    await settle();
    expect(inRow("pr-velocity-open")).toBe(true);
    for (const test of ["pr-cc-sustain", "pr-cc-pitchBend", "pr-cc-modulation", "pr-cc-other"]) expect(inRow(test)).toBe(false);
    // Right of the last tab, at the right end of the row.
    expect(ccButton()!.previousElementSibling!.getAttribute("data-test")).toBe("pr-velocity-open");
    click(ccButton());
    expect(topLabels("pr-cc-overflow")).toEqual(["サステイン", "ピッチベンド", "モジュレーション", "そのほかの CC"]);
    click(topRows("pr-cc-overflow")[1]);
    expect(ccLanes.open).toEqual(["pitchBend"]);
    click(ccButton());
    expect(topRows("pr-cc-overflow")[1]!.getAttribute("aria-checked")).toBe("true");
  });

  it("「そのほかの CC」 is a ▸ row with the CC numbers; choosing one opens its lane", async () => {
    show(scene(), 2000, 0);
    await settle();
    click(ccButton());
    const other = topRows("pr-cc-overflow")[3]!;
    click(other);
    expect(labels(sub("pr-cc-overflow"))).toEqual(["CC 7", "CC 11"]);
    click(sub("pr-cc-overflow")!.querySelectorAll<HTMLButtonElement>("button.row")[1]);
    expect(ccLanes.other).toBe(11);
    expect(ccLanes.open).toEqual(["other"]);
  });
});

describe("only the song moving does not touch the rows", () => {
  it("the closed …▾ buttons and both rows are not changed while the play line and the meters move", async () => {
    const s = scene();
    s.transport.state = "playing";
    show(s, 0, 0);
    await settle();
    const rows = [q(".toolbar")!, q(".cc-row")!];
    const changes: MutationRecord[] = [];
    const watch = new MutationObserver((m) => changes.push(...m));
    for (const row of rows) watch.observe(row, { subtree: true, childList: true, attributes: true, characterData: true });
    for (let i = 1; i <= 10; i++) {
      const position = { tick: i * 96, ticksPerUs: 0.004, state: "playing" as const, countInBeatsLeft: 0, loopPass: 0 };
      app.setTelemetry(app.telemetryWith({ position: position as never, masterPeak: [i / 20, i / 20], loadPermille: 100 + i }));
      flushSync();
    }
    await settle();
    watch.disconnect();
    expect(changes).toEqual([]);
    expect(toolButton()).not.toBeNull();
    expect(ccButton()).not.toBeNull();
  });
});
