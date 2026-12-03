// 「聞きくらべ」: the row of a slot's right-click menu, the box (its buttons, the line of the result, the thin line), the slot
// that says what is heard, Esc, and the fake. Listening only: no intent here is a step.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, CompareView, InsertRef, InsertView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { reduceCompare } from "../../../scenes/fakeR14M11";
import type { MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import CompareBox from "../../../src/features/mixer/CompareBox.svelte";
import { compareLine, compareNote, comparable, sameInsert, slotListenText } from "../../../src/features/mixer/compare";
import InsertSlot from "../../../src/features/mixer/InsertSlot.svelte";
import { insertMenu } from "../../../src/features/mixer/insertMenu";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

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

// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
/** The parts of a row, apart (the row's gap is what parts them on the screen). */
const parts = (el: Element | null) => (el ? [...el.children].map((c) => c.textContent).join(" ") : null);
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });

const T2: InsertRef = { strip: { kind: "track", id: 2 }, slot: 0 };
const comp: InsertView = { id: 7, effect: { kind: "builtin", effect: "compressor" }, bypassed: false, key: null };
const open = (change: Partial<CompareView> = {}): CompareView => ({ insert: T2, heardIn: true, matched: true, louderDb: null, measuring: true, ...change });

describe("what the box says", () => {
  it("says how much louder the insert made it, to 0.1 dB, and which way", () => {
    expect(compareLine(open())).toBeNull();
    expect(compareLine(open({ louderDb: 1.8, measuring: false }))).toEqual({ kind: "differs", before: "入れると", amount: "+1.8 dB", after: "大きくなっていました" });
    expect(compareLine(open({ louderDb: -1.2, measuring: false }))).toEqual({ kind: "differs", before: "入れると", amount: "1.2 dB", after: "小さくなっていました" });
    expect(compareLine(open({ louderDb: 0.04 }))).toEqual({ kind: "same", text: "入れても大きさは変わりませんでした" });
  });

  it("says it is measuring, at first and again after a change, else the card's note", () => {
    expect(compareNote(open())).toBe("compare.measuring");
    expect(compareNote(open({ louderDb: 2 }))).toBe("compare.measuringAgain");
    expect(compareNote(open({ louderDb: 2, measuring: false }))).toBe("compare.note");
  });

  it("names the slot by strip and place", () => {
    expect(sameInsert(T2, { strip: { kind: "track", id: 2 }, slot: 0 })).toBe(true);
    expect(sameInsert(T2, { strip: { kind: "track", id: 3 }, slot: 0 })).toBe(false);
    expect(sameInsert(T2, { strip: { kind: "track", id: 2 }, slot: 1 })).toBe(false);
    expect(sameInsert({ strip: { kind: "return", bus: "a" }, slot: 0 }, { strip: { kind: "return", bus: "b" }, slot: 0 })).toBe(false);
    expect(sameInsert({ strip: { kind: "master" }, slot: 2 }, { strip: { kind: "master" }, slot: 2 })).toBe(true);
  });

  it("puts 「切って聞いています」 in the slot while it is heard off, 「入れて聞いています」 while heard on against the song", () => {
    expect(slotListenText(null, T2, comp)).toBeNull();
    expect(slotListenText(open({ heardIn: false }), T2, comp)).toBe("compare.heardOut");
    expect(slotListenText(open(), T2, comp)).toBeNull();
    expect(slotListenText(open(), T2, { ...comp, bypassed: true })).toBe("compare.heardIn");
    expect(slotListenText(open({ heardIn: false }), { ...T2, slot: 1 }, comp)).toBeNull();
  });
});

describe("「聞きくらべる…」 of a slot's right-click menu", () => {
  const labels = (rows: ReturnType<typeof insertMenu>) => rows.map((r) => (r.kind === "row" ? r.label : "-"));

  it("comes under 「とばす」 and sends one intent", () => {
    const sent: Command[] = [];
    const rows = insertMenu(T2, comp, (c) => void sent.push(c));
    const at = labels(rows).indexOf("insert.compare");
    expect(labels(rows)[at - 1]).toBe("params.bypass");
    const row = rows[at] as MenuRow;
    expect(row.usable).toBe(true);
    row.run!();
    expect(sent).toEqual([{ type: "compareInsert", insert: T2 }]);
  });

  it("cannot be used on an empty slot, nor on a plugin that stopped or is not on this PC", () => {
    expect(comparable(null)).toBe(false);
    const plugin = (state: "ready" | "stopped" | "missing" | "loading"): InsertView => ({
      id: 1,
      effect: { kind: "plugin", key: "lv2:x", name: "MVerb", format: "lv2", state } as InsertView["effect"],
      bypassed: false,
      key: null,
    });
    expect(comparable(plugin("ready"))).toBe(true);
    expect(comparable(plugin("loading"))).toBe(true);
    expect(comparable(plugin("stopped"))).toBe(false);
    expect(comparable(plugin("missing"))).toBe(false);
    const empty = insertMenu(T2, null, () => {});
    expect((empty.find((r) => r.kind === "row" && r.label === "insert.compare") as MenuRow).usable).toBe(false);
  });
});

describe("the box", () => {
  it("has the card's words, 「切る」 heard, 音量をそろえる on, and the number", () => {
    show(CompareBox, scene("r14M11"));
    const box = q('[data-test="compare-box"]');
    expect(box).not.toBeNull();
    expect(text(box!.querySelector(".m-name"))).toBe("聞きくらべ（聞くだけ。曲と書き出しは変わりません）");
    expect(q('[data-test="compare-in"]')!.getAttribute("aria-pressed")).toBe("false");
    expect(q('[data-test="compare-out"]')!.getAttribute("aria-pressed")).toBe("true");
    expect(q('[data-test="compare-match"]')!.getAttribute("aria-pressed")).toBe("true");
    expect(parts(q('[data-test="compare-result"]'))).toBe("入れると +1.8 dB 大きくなっていました");
    expect(text(q('[data-test="compare-note"]'))).toBe("そろえて聞くと、ちがいは音の質だけになります");
  });

  it("sends one intent for each press, and 「閉じる」 ends it", () => {
    show(CompareBox, scene("r14M11"));
    for (const test of ["compare-in", "compare-out", "compare-match", "compare-close"]) q(`[data-test="${test}"]`)!.click();
    flushSync();
    expect(app.sent).toEqual([
      { type: "setCompareIn", heardIn: true },
      { type: "setCompareIn", heardIn: false },
      { type: "setCompareMatch", on: false },
      { type: "endCompare" },
    ]);
  });

  it("has no number while it measures, and says so", () => {
    show(CompareBox, scene("r14M11Measuring"));
    expect(q('[data-test="compare-result"]')).toBeNull();
    expect(text(q('[data-test="compare-note"]'))).toBe("大きさをはかっています。音が 3 秒ほど出ると出ます");
    show(CompareBox, scene("r14M11Quieter"));
    expect(parts(q('[data-test="compare-result"]'))).toBe("入れると 1.2 dB 小さくなっていました");
  });

  it("is not there while nothing is compared", () => {
    show(CompareBox, scene("mixer"));
    expect(q('[data-test="compare-box"]')).toBeNull();
  });

  it("closes with Esc, in Rust's turn of back", () => {
    const s = scene("r14M11");
    const sent: Command[] = [];
    handleKeydown(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", cancelable: true }), depsOf(s, sent));
    expect(sent).toEqual([{ type: "back" }]);
  });
});

describe("the compared slot", () => {
  it("says 「切って聞いています」 in place of its name, with the name in its tip, and marks itself for the box", () => {
    const s = scene("r14M11");
    const insert = s.workspace.compare!.insert;
    const view = s.song.tracks.find((t) => insert.strip.kind === "track" && t.id === insert.strip.id)!.slots[0];
    show(InsertSlot, s, { insert, view, selected: true });
    expect(text(q('[data-test="mixer-insert-listen"]'))).toBe("切って聞いています");
    expect(q('[data-test="mixer-insert"]')!.dataset.compared).toBe("true");
    const other = { ...insert, slot: 1 };
    show(InsertSlot, s, { insert: other, view, selected: false });
    expect(q('[data-test="mixer-insert-listen"]')).toBeNull();
    expect(q('[data-test="mixer-insert"]')!.dataset.compared).toBeUndefined();
  });
});

describe("the fake", () => {
  it("opens the box as the song has the insert, takes the presses, and closes it with endCompare or back", () => {
    const s = scene("mixer");
    const ws = (changes: ReturnType<typeof reduceCompare>) => changes?.find((c) => c.section === "workspace")?.value as AppState["workspace"];
    const insert: InsertRef = { strip: { kind: "track", id: s.song.tracks[1]!.id }, slot: 0 };
    const opened = ws(reduceCompare(s, { type: "compareInsert", insert })).compare;
    expect(opened).toEqual({ insert, heardIn: true, matched: true, louderDb: null, measuring: true });
    expect(reduceCompare(s, { type: "compareInsert", insert: { ...insert, slot: 3 } })).toEqual([]);
    const c = scene("r14M11");
    expect(ws(reduceCompare(c, { type: "setCompareIn", heardIn: true })).compare?.heardIn).toBe(true);
    expect(ws(reduceCompare(c, { type: "setCompareMatch", on: false })).compare?.matched).toBe(false);
    expect(ws(reduceCompare(c, { type: "endCompare" })).compare).toBeNull();
    expect(ws(reduceCompare(c, { type: "back" })).compare).toBeNull();
    expect(reduceCompare(s, { type: "back" })).toBeNull();
  });
});
