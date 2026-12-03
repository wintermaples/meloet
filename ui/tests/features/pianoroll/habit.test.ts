// A quantize that keeps the habit: the columns of 「タイミングのクセ」, the cell read out, 「クセを残す」 of the
// quantize panel, the fake and the texts.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, HabitChartView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeHabit, fakeHabitChart, reduceHabit } from "../../../scenes/fakeR14E11";
import { decodeTake } from "../../../src/bridge/take";
import { habitBeatLines, habitColumns, habitMainCell, habitReadout, habitScale } from "../../../src/features/pianoroll/habit";
import NoteInspector from "../../../src/features/pianoroll/NoteInspector.svelte";
import { enTexts } from "../../../src/text/en";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

async function scene(name: string, edit?: (s: AppState) => void): Promise<AppState> {
  const s = structuredClone(fakeScene(name)!.state);
  edit?.(s);
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  return s;
}
function show(component: Component): void {
  mounted = mount(component, { target });
  flushSync();
}

/** Quarters in 4/4 at 120: beat 2 late by 80 (kept), beat 3 early by 20 with too few notes, beat 4 on the line. */
const chart: HabitChartView = {
  bar: 7680,
  beat: 1920,
  step: 1920,
  tickNanos: 260_417,
  minHits: 4,
  cells: [
    { at: 1920, hits: 8, middle: 80, spread: 20, kept: 80 },
    { at: 3840, hits: 2, middle: -20, spread: 5, kept: 0 },
    { at: 5760, hits: 8, middle: 0, spread: 10, kept: 0 },
  ],
};

describe("the columns of the chart", () => {
  it("half the height shows the farthest reach of a cell, and never less than an eighth of a step", () => {
    expect(habitScale(chart)).toBe(240);
    expect(habitScale({ ...chart, step: 480 })).toBe(100);
    expect(habitScale({ ...chart, step: 480, cells: [] })).toBe(60);
  });

  it("a cell is as wide as its step and stands at its place in the bar; later is up", () => {
    const [late, early, on] = habitColumns({ ...chart, step: 960 });
    expect([late!.left, late!.width]).toEqual([25, 12.5]);
    expect(early!.left).toBe(50);
    // Scale 120: 80 late is two thirds of the upper half.
    expect(late!.bar.top).toBeCloseTo(50 - (80 / 120) * 50);
    expect(late!.bar.top + late!.bar.height).toBeCloseTo(50);
    expect(late!.whisker.top).toBeCloseTo(50 - (100 / 120) * 50);
    expect(late!.whisker.height).toBeCloseTo((40 / 120) * 50);
    // Early is below the line.
    expect(early!.bar.top).toBeCloseTo(50);
    expect(early!.bar.height).toBeCloseTo((20 / 120) * 50);
    expect(on!.bar.height).toBe(0);
    expect([late!.kept, early!.kept, on!.kept]).toEqual([true, false, false]);
  });

  it("the last cell does not pass the end of the bar, and the beats have lines between them", () => {
    const wide = habitColumns({ ...chart, bar: 5760 + 960 });
    expect(wide[2]!.left + wide[2]!.width).toBeCloseTo(100);
    expect(habitBeatLines(chart)).toEqual([25, 50, 75]);
    expect(habitBeatLines({ ...chart, beat: 7680 })).toEqual([]);
  });
});

describe("the cell read out", () => {
  it("is the strongest habit kept, else the cell farthest from its line", () => {
    expect(habitMainCell(chart)!.at).toBe(1920);
    expect(habitMainCell({ ...chart, cells: chart.cells.slice(1) })!.at).toBe(3840);
    expect(habitMainCell({ ...chart, cells: [] })).toBeNull();
    expect(habitMainCell(fakeHabitChart())!.kept).toBe(61);
  });

  it("in ticks and in milliseconds, with the side", () => {
    expect(habitReadout(chart, chart.cells[0]!)).toEqual({
      place: "2 拍目 ・ 8 回",
      verdict: "クセとして残す",
      usual: "80 ティック（21 ms）遅い",
      spread: "±20 ティック（5 ms）",
    });
    expect(habitReadout(chart, chart.cells[1]!)).toMatchObject({ verdict: "直す", usual: "20 ティック（5 ms）早い" });
    expect(habitReadout(chart, chart.cells[2]!).usual).toBe("ぴったり");
    // The off-beat of beat 2.
    expect(habitReadout({ ...chart, step: 960 }, { ...chart.cells[0]!, at: 2880 }).place).toBe("2.5 拍目 ・ 8 回");
  });
});

describe("the quantize panel", () => {
  it("「クセを残す」 off: no chart, and the toggle sends the setting", async () => {
    await scene("pianoRoll");
    show(NoteInspector);
    const toggle = q('[data-test="quantize-habit"]')!;
    expect(text(toggle)).toBe("クセを残す");
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    expect(q('[data-test="habit-chart"]')).toBeNull();
    expect(q('[data-test="habit-empty"]')).toBeNull();
    toggle.click();
    expect(app.sent).toEqual([{ type: "setKeepHabit", keep: true }]);
  });

  it("on: the chart, the strongest habit read out, and the cell under the pointer", async () => {
    await scene("r14E11");
    show(NoteInspector);
    expect(q('[data-test="quantize-habit"]')!.getAttribute("aria-pressed")).toBe("true");
    const cells = [...target.querySelectorAll<HTMLElement>('[data-test="habit-cell"]')];
    expect(cells.length).toBe(8);
    expect(cells.filter((c) => c.querySelector(".bar.kept")).map((c) => c.dataset.at)).toEqual(["1920", "4800", "5760"]);
    expect(text(q('[data-test="habit-place"]'))).toBe("4 拍目 ・ 8 回 クセとして残す");
    expect(text(q('[data-test="habit-usual"]'))).toBe("いつも 61 ティック（16 ms）遅い");
    expect(text(q('[data-test="habit-spread"]'))).toBe("散らばり ±11 ティック（3 ms）");
    cells[1]!.dispatchEvent(new PointerEvent("pointerenter"));
    flushSync();
    expect(text(q('[data-test="habit-place"]'))).toBe("1.5 拍目 ・ 8 回 直す");
    expect(text(q('[data-test="habit-usual"]'))).toBe("いつも 6 ティック（2 ms）早い");
    q('[data-test="habit-chart"]')!.dispatchEvent(new PointerEvent("pointerleave"));
    flushSync();
    expect(text(q('[data-test="habit-place"]'))).toContain("4 拍目");
    q('[data-test="quantize-habit"]')!.click();
    expect(app.sent).toEqual([{ type: "setKeepHabit", keep: false }]);
  });

  it("on with nothing to measure: one row says so", async () => {
    await scene("pianoRoll", (s) => {
      s.pianoRoll.habit = { keep: true, chart: null };
    });
    show(NoteInspector);
    expect(q('[data-test="habit-chart"]')).toBeNull();
    expect(text(q('[data-test="habit-empty"]'))).toBe("ノートがないので、クセは見えません");
  });
});

describe("the fake and the texts", () => {
  it("the fake shows its made chart while the setting is on and a clip is shown", () => {
    const on = reduceHabit(fakeHabit(), { type: "setKeepHabit", keep: true }, true);
    expect(on).toEqual({ keep: true, chart: fakeHabitChart() });
    expect(reduceHabit(on, { type: "setKeepHabit", keep: false }, true)).toEqual(fakeHabit());
    expect(reduceHabit(fakeHabit(), { type: "setKeepHabit", keep: true }, false)).toEqual({ keep: true, chart: null });
    expect(reduceHabit(on, { type: "undo" }, true)).toBe(on);
  });

  it("the English follows", () => {
    expect(enTexts["habit.keep"]).toBe("Keep the habit");
    expect(enTexts["habit.offset"]).toBe("{ticks} ticks ({ms} ms) {side}");
  });
});
