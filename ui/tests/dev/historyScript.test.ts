// The script that drives the undo history band, only when measuring (ui/src/dev/historyScript.ts), and reading keys.
import { describe, expect, it } from "vitest";
import type { AppState, HistoryView } from "../../src/bridge";
import { historyStep, historyUi } from "../../src/features/history/historyUi.svelte";
import { HistoryScript, type HistoryTarget } from "../../src/dev/historyScript";
import { isHistoryPart, parseUiScript, type Clock, type ScriptRecord } from "../../src/dev/script";
import { keyAction } from "../../src/commands/chords";

const k = (key: string, shift = false) => ({ key, ctrl: false, meta: false, alt: false, shift });

describe("keys while the band has focus (spec 4)", () => {
  it("↑ is a newer step, ↓ an older step, Home the current step, Enter goes back", () => {
    expect(keyAction(k("ArrowUp"), false, "other", "history")).toEqual({ kind: "historyStep", delta: 1 });
    expect(keyAction(k("ArrowDown"), false, "other", "history")).toEqual({ kind: "historyStep", delta: -1 });
    expect(keyAction(k("Home"), false, "other", "history")).toEqual({ kind: "historyHome" });
    expect(keyAction(k("Enter"), false, "other", "history")).toEqual({ kind: "historyConfirm" });
    expect(keyAction(k("Escape"), false, "other", "history")).toEqual({ kind: "back" });
  });
  it("UI-SHELL #3 (later): with every step undone and nothing chosen, ↓ chooses nothing and ↑ chooses row 1", () => {
    const state = { history: { total: 3, redo: 3, current: 0, newest: 3 } } as AppState;
    historyUi.selected = null;
    historyStep(state, -1);
    expect(historyUi.selected).toBeNull();
    historyStep(state, 1);
    expect(historyUi.selected).toBe(1);
    historyUi.selected = null;
  });
  it("outside the band, as before", () => {
    expect(keyAction(k("Home"), false, "other")).toEqual({ kind: "toStart" });
    expect(keyAction(k("ArrowUp"), false, "other")).toEqual({ kind: "nudge", steps: 0, keys: 1 });
    expect(keyAction(k("Enter"), false, "other")).toBeNull();
  });
});

describe("hist-* in MELOET_UI_SCRIPT", () => {
  it("can be read", () => {
    const parts = parseUiScript("hist-make:5000,hist-open:3,hist-scroll,hist-jump:4")!;
    expect(parts).toEqual([
      { kind: "histMake", count: 5000 },
      { kind: "histOpen", count: 3 },
      { kind: "histScroll", count: 100 },
      { kind: "histJump", count: 4 },
    ]);
    expect(parts.every(isHistoryPart)).toBe(true);
    expect(parseUiScript("pr-scroll")!.every(isHistoryPart)).toBe(false);
  });

  it("opens, scrolls, jumps 500 steps in order, and writes the time until it shows", async () => {
    let t = 0;
    const clock: Clock = {
      now: () => (t += 1),
      wall: () => 1000 + t,
      wait: async () => {},
      frame: async () => {},
      settle: async () => {},
      everyFrame: () => () => {},
    };
    let history: HistoryView = { total: 1000, redo: 0, current: 1000, newest: 1000 };
    let open = false;
    const made: number[] = [];
    const viewport = document.createElement("div");
    const row = document.createElement("div");
    row.className = "row";
    row.getBoundingClientRect = () => ({ height: 24 }) as DOMRect;
    viewport.append(row);
    // jsdom scrollTop does not stop at the ends. Keep it between 0 and 600.
    let top = 0;
    Object.defineProperty(viewport, "scrollTop", { get: () => top, set: (v: number) => (top = Math.max(0, Math.min(600, v))) });
    const jumps: number[] = [];
    const target: HistoryTarget = {
      ready: () => true,
      history: () => history,
      bandOpen: () => open,
      toggleBand: () => (open = !open),
      make: async (i) => void made.push(i),
      viewport: () => (open ? viewport : null),
      filled: () => true,
      jumpTo: async (index) => {
        jumps.push(index);
        history = { ...history, current: index, redo: history.total - index };
      },
      isNow: (index) => history.current === index,
    };
    const reports: string[] = [];
    const parts = parseUiScript("hist-make:3,hist-open:2,hist-scroll:4,hist-jump:3")!;
    const script = new HistoryScript("x", parts, target, clock, async (_, json) => void reports.push(json));
    await script.run();
    const record = JSON.parse(reports.at(-1)!) as ScriptRecord;
    expect(record.error).toBeNull();
    expect(record.done).toBe(true);
    expect(made).toEqual([0, 1, 2]);
    expect(record.parts.map((p) => [p.kind, p.steps.length])).toEqual([
      ["histMake", 3],
      ["histOpen", 2],
      ["histScroll", 4],
      ["histJump", 3],
    ]);
    expect(record.parts[1]!.steps.every((s) => s.replyMs !== null)).toBe(true);
    expect(record.parts[2]!.steps.every((s) => s.changed)).toBe(true);
    // 240 → 480 → 600 (end) → back to 360.
    expect(top).toBe(360);
    expect(jumps).toEqual([500, 1000, 500]);
  });
});
