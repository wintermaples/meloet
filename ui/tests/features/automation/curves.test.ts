// The curves and shapes of automation (docs/architecture.md 27-4): the screen's arithmetic against Rust's table,
// the points binary of both versions, the geometry of a bent line, and a lane mounted in the arrange.
import { filePath } from "../../support/here";
import { readFileSync } from "node:fs";
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, LanePoints, LaneView } from "../../../src/bridge";
import { createFakeTransport, encodeLane, fakeScene } from "../../../scenes";
import { decodeLane } from "../../../src/bridge/lane";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import type { View } from "../../../src/geom/lanes";
import * as A from "../../../src/features/automation/autoGeom";
import { CURVE_AMOUNT_STEPS, KIND_BEND, KIND_S, amountThrough, curveShape, handleShare, stepsOf } from "../../../src/model/curve";
import * as C from "../../../src/features/automation/curveGeom";
import { curveRows, laneEntries, shapeRows } from "../../../src/features/automation/laneMenu";
import { valueAt } from "../../../src/model/curve";
import { shapeTool } from "../../../src/features/automation/shapeTool.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import { watchSlots, type GlRect, type GlSlot } from "../../../src/gl/slot";
import { stepNames, texts } from "../../../src/text/ja";
import { enStepNames, enTexts } from "../../../src/text/en";
import { TempoMap } from "../../../src/time/tempoMap";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
// Written by `cargo test -p meloet-protocol` from the model's curve: rows of [kind, steps, x, shape].
import table from "../../fixtures/curve-table.json";
import laneV2 from "../../fixtures/lane-v2.json";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const POINTS = new Map<number, LanePoints>();
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  peekLanePoints: (id: number) => POINTS.get(id),
  lanePoints: (id: number) => (POINTS.has(id) ? Promise.resolve(POINTS.get(id)!) : new Promise<LanePoints>(() => {})),
}));

const BAR = 4 * TPQ;
const fixture = (name: string): Uint8Array => {
  const here = filePath(import.meta.url);
  return new Uint8Array(readFileSync(`${here.slice(0, here.lastIndexOf("/"))}/../../fixtures/${name}`));
};

describe("the curve of a line", () => {
  it("is Rust's, to the bit, at every amount and place of the table", () => {
    expect(table.length).toBe(2 * 9 * 41);
    for (const [kind, steps, x, shape] of table as [number, number, number, number][]) {
      expect(curveShape(kind, steps, x), `${kind} ${steps} ${x}`).toBe(shape);
    }
  });

  it("the amount says where the hand holds it: the middle of a bend, the first quarter of an S", () => {
    expect(curveShape(KIND_BEND, CURVE_AMOUNT_STEPS, 0.5)).toBeCloseTo(0.05, 12);
    expect(curveShape(KIND_BEND, -CURVE_AMOUNT_STEPS, 0.5)).toBeCloseTo(0.95, 12);
    expect(curveShape(KIND_S, CURVE_AMOUNT_STEPS, 0.25)).toBeCloseTo(0.025, 12);
    expect(curveShape(KIND_S, 12000, 0.5)).toBeCloseTo(0.5, 12);
    expect(curveShape(KIND_S, 0, 0.3)).toBe(0.3);
    for (const kind of [KIND_BEND, KIND_S]) {
      for (const height of [0.1, 0.2, 0.31, 0.4]) {
        const steps = stepsOf(amountThrough(kind, height));
        expect(curveShape(kind, steps, handleShare(kind))).toBeCloseTo(height, 4);
      }
    }
    expect(amountThrough(KIND_BEND, 0)).toBe(1);
    expect(amountThrough(KIND_BEND, 2)).toBe(-1);
    expect(stepsOf(7)).toBe(CURVE_AMOUNT_STEPS);
  });

  it("the value on a lane's line follows its curves; a lane without them is straight as before", () => {
    const lane = {
      step: false,
      ticks: Float64Array.from([0, 1000, 2000]),
      values: Float32Array.from([0, 1, 0.5]),
      kinds: Uint8Array.from([KIND_BEND, KIND_S, 0]),
      amounts: Int16Array.from([CURVE_AMOUNT_STEPS, 16000, 0]),
    };
    expect(valueAt(lane, 500)).toBeCloseTo(0.05, 9);
    expect(valueAt(lane, 1500)).toBeCloseTo(0.75, 9);
    expect(valueAt(lane, 1250)!).toBeGreaterThan(0.875);
    expect(valueAt(lane, 5000)).toBe(0.5);
    expect(valueAt({ ...lane, step: true }, 500)).toBe(0);
    expect(valueAt({ step: false, ticks: lane.ticks, values: lane.values }, 500)).toBe(0.5);
  });
});

describe("the points binary, version 2", () => {
  it("reads the curves Rust wrote, and still reads version 1 as straight lines", () => {
    const l = decodeLane(fixture("lane-v2.bin"));
    expect({
      id: l.id,
      step: l.step,
      points: Array.from(l.ticks, (tick, i) => ({
        tick,
        value: l.values[i],
        kind: l.kinds![i] === KIND_S ? "s" : "bend",
        amount: l.amounts![i]! / CURVE_AMOUNT_STEPS,
      })),
    }).toEqual(laneV2);
    expect(Array.from(l.amounts!)).toEqual([-12345, 32767, 0]);
    const old = decodeLane(fixture("lane-v1.bin"));
    expect([old.id, old.ticks.length, Array.from(old.amounts!), Array.from(old.kinds!)]).toEqual([l.id, 3, [0, 0, 0], [0, 0, 0]]);
  });

  it("refuses a version it does not know and a kind of curve that is none", () => {
    const good = fixture("lane-v2.bin");
    const version = good.slice();
    version[1] = 3;
    expect(() => decodeLane(version)).toThrow(/version 3/);
    const kind = good.slice();
    kind[16 + 14] = 2;
    expect(() => decodeLane(kind)).toThrow(/curve of kind 2/);
  });

  it("the fake writes curves the reader reads, and bends a line as Rust does", async () => {
    const l = decodeLane(encodeLane({ id: 9, step: false, points: [[0, 0.5], [960, 0.25]], curves: { 0: [1, -200] } }));
    expect([Array.from(l.kinds!), Array.from(l.amounts!)]).toEqual([[1, 0], [-200, 0]]);
    const f = createFakeTransport(fakeScene("autoBox")!.state);
    const before = (await f.snapshot()).state as AppState;
    const old = before.song.tracks[0]!.lanes[0]!.laneId;
    await f.send({ type: "setAutoCurve", lane: old, point: 1, curve: { kind: "s", amount: 0.5 } });
    const s = (await f.snapshot()).state as AppState;
    const lane = s.song.tracks[0]!.lanes[0]!;
    expect(lane.laneId).not.toBe(old);
    expect(s.song.undoCount).toBe(before.song.undoCount + 1);
    expect(s.automation.selected).toEqual({ laneId: lane.laneId, points: [{ start: 1, end: 4 }] });
    const got = decodeLane(await f.lane(lane.laneId));
    expect([got.kinds![1], got.amounts![1]]).toEqual([KIND_S, 16384]);
    // The last point has no line to bend.
    expect(await f.send({ type: "setAutoCurve", lane: lane.laneId, point: got.ticks.length - 1, curve: { kind: "bend", amount: 0.5 } })).toEqual(
      await f.send({ type: "setAutoCurve", lane: old, point: 0, curve: { kind: "bend", amount: 0.5 } }),
    );
    expect(((await f.snapshot()).state as AppState).song.tracks[0]!.lanes[0]!.laneId).toBe(lane.laneId);
  });
});

const view: View = { pxPerTick: 100 / TPQ, scrollX: 0, width: 1000 } as View;
const dims: A.LaneDims = { h: 104, pad: 2, hair: 1, point: 6 };
const map = new TempoMap({ tempoBpm: 120, meterNum: 4, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
const look: A.LaneLook = { resting: false, armed: false, selected: () => false, hovered: -1, from: [], flat: null };

describe("a bent line in a lane", () => {
  const pts: A.Pt[] = [
    { tick: 0, value: 0 },
    { tick: 4 * TPQ, value: 1, kind: KIND_BEND, steps: CURVE_AMOUNT_STEPS },
    { tick: 8 * TPQ, value: 0 },
  ];

  it("is drawn through the curve: the straight line's middle is half way up, the bent one's is where the curve is", () => {
    const rects = A.laneRects(view, pts, false, dims, look);
    const yAt = (x: number) => rects.filter((r) => r.color === "color.gray.9" && r.x <= x && x < r.x + r.w && r.h === 1).map((r) => r.y)[0];
    expect(yAt(200)).toBe(A.valueToY(dims, 0.5));
    // From 1 down to 0 with a slow start: at the middle 5 % of the way down.
    expect(yAt(600)).toBe(A.valueToY(dims, 0.95));
    expect(A.pointList({ ticks: Float64Array.from([0, 5]), values: Float32Array.from([0, 1]), kinds: Uint8Array.from([1, 0]), amounts: Int16Array.from([9, 0]) })).toEqual([
      { tick: 0, value: 0, kind: 1, steps: 9 },
      { tick: 5, value: 1 },
    ]);
  });

  it("each line wide enough is held on the line: at its middle, an S at its first quarter; flat, short and stepped lines are not", () => {
    expect(A.lineHandles(view, pts, false, dims)).toEqual([
      { i: 0, x: 200, y: A.valueToY(dims, 0.5) },
      { i: 1, x: 600, y: A.valueToY(dims, 0.95) },
    ]);
    const s = [{ ...pts[0]!, kind: KIND_S, steps: CURVE_AMOUNT_STEPS }, pts[1]!];
    expect(A.lineHandles(view, s, false, dims)).toEqual([{ i: 0, x: 100, y: A.valueToY(dims, 0.025) }]);
    expect(A.lineHandles(view, pts, true, dims)).toEqual([]);
    expect(A.lineHandles(view, [pts[0]!, { tick: 4 * TPQ, value: 0 }], false, dims)).toEqual([]);
    expect(A.lineHandles(view, [pts[0]!, { tick: TPQ / 8, value: 1 }], false, dims)).toEqual([]);
    expect(A.lineAt(view, pts, false, dims, 203, A.valueToY(dims, 0.5) - 4, 6)).toBe(0);
    expect(A.lineAt(view, pts, false, dims, 230, 50, 6)).toBe(-1);
    expect([A.lineUnder(view, pts, false, 399), A.lineUnder(view, pts, false, 400), A.lineUnder(view, pts, false, 900), A.lineUnder(view, pts, true, 100)]).toEqual([0, 1, -1, -1]);
    // Drawn only when the look asks for them.
    const count = (l: A.LaneLook) => A.laneRects(view, pts, false, dims, l).filter((r) => r.color === "color.gray.0").length;
    expect([count(look), count({ ...look, holds: true })]).toEqual([0, 2]);
  });

  it("dragging the held place bends the line: it follows the pointer, stops at the most, and Esc leaves the line as it was", () => {
    const start = C.startCurveDrag(pts, 0, 50)!;
    expect(start).toMatchObject({ line: 0, kind: KIND_BEND, held: 0.5, steps: 0, moved: false });
    expect(C.dragCurve(start, pts, dims, 51, 4)).toBe(start);
    // 20 px down where the values take 99 px: the middle goes to 0.5 − 20/99.
    const down = C.dragCurve(start, pts, dims, 70, 4);
    expect(down.moved).toBe(true);
    expect(down.steps).toBeGreaterThan(0);
    expect(curveShape(KIND_BEND, down.steps, 0.5)).toBeCloseTo(0.5 - 20 / 99, 3);
    expect(C.dragCurve(down, pts, dims, 400, 4).steps).toBe(CURVE_AMOUNT_STEPS);
    expect(C.dragCurve(down, pts, dims, -400, 4).steps).toBe(-CURVE_AMOUNT_STEPS);
    expect(C.bentPoints(pts, down)[0]).toEqual({ tick: 0, value: 0, kind: KIND_BEND, steps: down.steps });
    expect(C.bentPoints(pts, start)).toEqual(pts);
    expect(C.heldPlace(view, pts, dims, down)).toEqual({ x: 200, y: A.valueToY(dims, 0.5) });
    // The falling line starts slowly (5 % of the way down at its middle): pulled down, its middle is further down, a start less slow.
    const fall = C.dragCurve(C.startCurveDrag(pts, 1, 50)!, pts, dims, 70, 4);
    expect(curveShape(KIND_BEND, fall.steps, 0.5)).toBeCloseTo(0.05 + 20 / 99, 3);
    // A flat line cannot be held.
    expect(C.startCurveDrag([pts[0]!, { tick: 9, value: 0 }], 0, 50)).toBeNull();
  });

  it("with Alt the held point follows the pointer and the others scale around the far end of the group, stopping together", () => {
    expect(A.scaleOf([0.2, 0.4, 0.8], 0.8, -0.3)!.pivot).toBe(0.2);
    expect(A.scaleOf([0.2, 0.4, 0.8], 0.8, -0.3)!.factor).toBeCloseTo(0.5, 12);
    expect(A.scaleOf([0.2, 0.4, 0.8], 0.2, 0.3)!.pivot).toBe(0.8);
    expect(A.scaleOf([0.2, 0.4, 0.8], 0.8, 5)!.factor).toBeCloseTo(0.8 / 0.6, 12);
    expect(A.scaleOf([0.2, 0.4, 0.8], 0.8, -5)!.factor).toBe(0);
    expect(A.scaleOf([0.5], 0.5, 0.1)).toBeNull();
    expect(A.scaleOf([0.5, 0.5], 0.5, 0.1)).toBeNull();
    const list: A.Pt[] = [
      { tick: 0, value: 0.2 },
      { tick: TPQ, value: 0.4, kind: KIND_S, steps: 5 },
      { tick: 2 * TPQ, value: 0.8 },
    ];
    const drag: A.PointDrag = { points: [0, 1, 2], grab: 2, downX: 100, downY: 20, moved: false, dTick: 0, dValue: 0 };
    const scaled = A.dragPoints(drag, list, view, dims, map, 160, 20 + 0.3 * 99, 4, false, true);
    expect(scaled).toMatchObject({ moved: true, dTick: 0, dValue: 0 });
    expect(scaled.scale!.pivot).toBeCloseTo(0.2, 6);
    expect(scaled.scale!.factor).toBeCloseTo(0.5, 6);
    const shown = A.draggedPoints(list, scaled);
    expect(shown.pts.map((p) => +p.value.toFixed(4))).toEqual([0.2, 0.3, 0.5]);
    expect(shown.pts[1]).toMatchObject({ tick: TPQ, kind: KIND_S, steps: 5 });
    expect(shown.moving).toEqual([true, true, true]);
    // Without Alt the same drag moves them, and they keep their curves.
    const moved = A.dragPoints(scaled, list, view, dims, map, 200, 20, 4, false, false);
    expect(moved.scale).toBeUndefined();
    expect(moved.dTick).toBe(TPQ);
    expect(A.draggedPoints(list, moved).pts[1]).toMatchObject({ tick: 2 * TPQ, kind: KIND_S, steps: 5 });
  });

  it("a box is the stretch of a shape: beats sideways, and the heights of its left and right corners", () => {
    const r = C.boxRange(view, map, dims, 395, 80, 102, 20, false)!;
    expect([r.start, r.end]).toEqual([TPQ, 4 * TPQ]);
    expect(r.from).toBeCloseTo(A.yToValue(dims, 20), 12);
    expect(r.to).toBeCloseTo(A.yToValue(dims, 80), 12);
    expect(C.boxRange(view, map, dims, 100, 0, 110, 50, false)).toBeNull();
    expect(C.boxRange(view, map, dims, 100, 0, 110, 50, true)).toMatchObject({ start: TPQ, end: Math.round(1.1 * TPQ) });
    expect(C.rangeBox(view, dims, r)).toEqual({ x: 100, y: A.valueToY(dims, r.from), w: 300, h: A.valueToY(dims, r.to) - A.valueToY(dims, r.from) + 1 });
    expect([C.rateTicks(1), C.rateTicks(4), C.rateTicks(16)]).toEqual([4 * TPQ, TPQ, TPQ / 4]);
  });
});

describe("the list of a right click on a lane", () => {
  const lane = { laneId: 77, step: false, target: { kind: "volume" } } as LaneView;
  const owner = { id: 3 } as Parameters<typeof laneEntries>[0];
  beforeEach(() => {
    app.reset();
    shapeTool.division = 4;
  });

  it("「線の曲がり方」 marks how the line goes and sends one intent for the line under the pointer", () => {
    const rows = curveRows(lane, { point: 2, kind: KIND_BEND, steps: -900 }, false);
    expect(rows.map((r) => [r.label, r.checked])).toEqual([
      ["lane.curve.line", false],
      ["lane.curve.slow", false],
      ["lane.curve.fast", true],
      ["lane.curve.s", false],
    ]);
    rows[3]!.run();
    rows[0]!.run();
    expect(app.sent).toEqual([
      { type: "setAutoCurve", lane: 77, point: 2, curve: { kind: "s", amount: 0.5 } },
      { type: "setAutoCurve", lane: 77, point: 2, curve: { kind: "bend", amount: 0 } },
    ]);
    expect(curveRows(lane, { point: 0, kind: KIND_S, steps: 5 }, true).map((r) => [r.checked, r.usable])).toEqual([
      [false, false],
      [false, false],
      [false, false],
      [true, false],
    ]);
  });

  it("「形を入れる」 needs a stretch, sends the shape with the rate chosen, and a stepped lane takes the stairs only", () => {
    const none = shapeRows(lane, null, false, 4);
    expect(none.map((r) => [r.usable, r.hint])).toEqual(Array(4).fill([false, texts["lane.shapeNoRange"].text]));
    const range = { start: BAR, end: 2 * BAR, from: 0.25, to: 0.75 };
    const rows = shapeRows(lane, range, false, 8);
    expect(rows.map((r) => [r.label, r.usable])).toEqual([
      ["lane.shape.wave", true],
      ["lane.shape.saw", true],
      ["lane.shape.stairs", true],
      ["lane.shape.ramp", true],
    ]);
    rows[0]!.run();
    expect(app.sent).toEqual([{ type: "insertAutoShape", lane: 77, shape: "wave", start: BAR, end: 2 * BAR, rate: TPQ / 2, from: 0.25, to: 0.75 }]);
    expect(shapeRows({ ...lane, step: true }, range, false, 4).map((r) => r.usable)).toEqual([false, false, true, false]);
    expect(shapeRows(lane, range, true, 4).some((r) => r.usable)).toBe(false);
  });

  it("the whole list: the curve row is disabled away from a line, the rate rows mark and set the rate, 「帯を消す」 stays last", () => {
    const entries = laneEntries(owner, lane, false, { line: null, range: null });
    const rows = entries.filter((e): e is MenuRow => e.kind === "row");
    expect(rows.map((r) => [r.label, r.usable])).toEqual([
      ["lane.curve", false],
      ["lane.shape", true],
      ["lane.shapeRate", true],
      ["lane.delete", true],
    ]);
    const rates = rows[2]!.sub!.filter((e): e is MenuRow => e.kind === "row");
    expect(rates.map((r) => [r.text, r.checked])).toEqual([
      ["1/1", false],
      ["1/2", false],
      ["1/4", true],
      ["1/8", false],
      ["1/16", false],
    ]);
    rates[4]!.run();
    expect(shapeTool.division).toBe(16);
  });

  it("every new text has its English, and the three steps have names", () => {
    const keys = Object.keys(texts).filter((k) => k.startsWith("lane.curve") || k.startsWith("lane.shape") || k === "lane.readCurve" || k === "lane.readScale");
    expect(keys).toHaveLength(15);
    for (const k of keys) expect((enTexts as Record<string, unknown>)[k], k).toBeTruthy();
    for (const k of ["setAutoCurve", "insertAutoShape", "scaleAutoPoints"] as const) {
      expect(stepNames[k].text).toBeTruthy();
      expect(enStepNames[k]).toBeTruthy();
    }
  });
});

// ---- A lane mounted in the arrange ----

const OLD = 510;
const lanePoints = (id: number, list: [number, number][]): LanePoints => ({
  id,
  step: false,
  ticks: Float64Array.from(list.map((p) => p[0])),
  values: Float32Array.from(list.map((p) => p[1])),
});
const LIST: [number, number][] = [
  [0, 0.64],
  [2 * BAR, 0.73],
  [3 * BAR, 0.6],
  [5 * BAR, 0.45],
];

describe("a lane in the arrange", () => {
  const proto = HTMLElement.prototype;
  const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
  beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
  afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  const slots = new Map<HTMLElement, GlSlot>();
  let stopWatch: () => void = () => {};
  beforeEach(() => {
    app.reset();
    POINTS.clear();
    POINTS.set(OLD, lanePoints(OLD, LIST));
    contextMenu.open = null;
    target = document.createElement("div");
    target.className = "app";
    document.body.append(target);
    slots.clear();
    stopWatch = watchSlots({
      attach: (node, slot) => slots.set(node, slot),
      update: (node, slot) => slots.set(node, slot),
      detach: (node) => slots.delete(node),
    });
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    stopWatch();
    target.remove();
    dragReading.text = null;
  });

  const settle = async () => {
    for (let i = 0; i < 4; i++) await Promise.resolve();
    flushSync();
  };
  const lane = () => target.querySelector<HTMLElement>("[data-test=auto-lane]")!;
  const rects = (): readonly GlRect[] => {
    const s = slots.get(lane());
    return s?.kind === "rects" ? s.rects : [];
  };
  /** The middles of the places the lines are held by (their gray.0 insides), left to right. */
  const holds = () =>
    rects()
      .filter((r) => r.color === "color.gray.0")
      .map((r) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 }))
      .sort((a, b) => a.x - b.x);
  const squares = () =>
    rects()
      .filter((r) => r.w === 6 && r.h === 6)
      .map((r) => ({ x: r.x + 3, y: r.y + 3 }))
      .sort((a, b) => a.x - b.x);
  function pointer(type: string, x: number, y: number, init: MouseEventInit = {}): void {
    lane().dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, ...init }));
    flushSync();
  }
  async function show(scene: string): Promise<AppState> {
    const state = fakeScene(scene)!.state;
    app.setState(state);
    mounted = mount(Arrange, { target });
    flushSync();
    await settle();
    return state;
  }

  it("the held place of a line dragged down bends it on the screen and sends one intent on release; the old place has a gray.7 border", async () => {
    await show("autoMove");
    const before = holds();
    expect(before).toHaveLength(3);
    const grab = before[0]!;
    pointer("pointerdown", grab.x, grab.y);
    pointer("pointermove", grab.x, grab.y + 12);
    expect(app.sent.some((c) => c.type === "setAutoCurve")).toBe(false);
    expect(dragReading.text).toMatch(/^曲がり \d+ %$/);
    expect(holds()[0]!.y).toBeGreaterThan(grab.y + 4);
    expect(rects().filter((r) => r.color === "color.gray.7")).toHaveLength(4);
    pointer("pointerup", grab.x, grab.y + 12);
    const sent = app.sent.filter((c) => c.type === "setAutoCurve");
    expect(sent).toHaveLength(1);
    // The line rises from 0.64 to 0.73: its middle pulled down is a slow start.
    expect(sent[0]).toMatchObject({ lane: OLD, point: 0, curve: { kind: "bend" } });
    expect((sent[0] as { curve: { amount: number } }).curve.amount).toBeGreaterThan(0);
    expect(dragReading.text).toBeNull();
    // The bent look stays until the answer comes.
    expect(holds()[0]!.y).toBeGreaterThan(grab.y + 4);
  });

  it("Esc gives the bend up, and a press without a move puts a point as a press on the line does", async () => {
    await show("autoMove");
    const grab = holds()[1]!;
    pointer("pointerdown", grab.x, grab.y);
    pointer("pointermove", grab.x, grab.y - 15);
    expect(cancelDrag()).toBe(true);
    flushSync();
    pointer("pointerup", grab.x, grab.y - 15);
    expect(app.sent.some((c) => c.type === "setAutoCurve" || c.type === "addAutoPoint")).toBe(false);
    // A press there without a move is a press on the line, as before: it puts a point.
    pointer("pointerdown", grab.x, grab.y);
    pointer("pointerup", grab.x, grab.y);
    expect(app.sent.at(-1)).toMatchObject({ type: "addAutoPoint", lane: OLD, value: null });
    expect(app.sent.some((c) => c.type === "setAutoCurve")).toBe(false);
    expect(holds()[1]).toEqual(grab);
  });

  it("selected points held with Alt scale together: one intent on release, and no point moves sideways", async () => {
    await show("autoBox");
    const before = squares();
    expect(before).toHaveLength(LIST.length);
    const grab = before[1]!;
    pointer("pointerdown", grab.x, grab.y);
    pointer("pointermove", grab.x + 40, grab.y + 20, { altKey: true });
    expect(dragReading.text).toMatch(/^のび縮み \d+ %$/);
    expect(squares().map((p) => p.x)).toEqual(before.map((p) => p.x));
    pointer("pointerup", grab.x + 40, grab.y + 20, { altKey: true });
    const sent = app.sent.filter((c) => c.type === "scaleAutoPoints");
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ lane: OLD, points: [1, 2, 3] });
    const { pivot, factor } = sent[0] as { pivot: number; factor: number };
    expect(pivot).toBeCloseTo(0.45, 6);
    expect(factor).toBeGreaterThan(0);
    expect(factor).toBeLessThan(1);
    expect(app.sent.some((c) => c.type === "moveAutoPoints")).toBe(false);
  });

  it("a box stays as the stretch for a shape until the next press, and the list of a right click uses it", async () => {
    await show("autoMove");
    const p = squares();
    const y0 = 50;
    pointer("pointerdown", p[1]!.x + 10, y0);
    pointer("pointermove", p[2]!.x + 60, y0 + 40);
    pointer("pointerup", p[2]!.x + 60, y0 + 40);
    flushSync();
    const frame = target.querySelector<HTMLElement>("[data-test=auto-range]");
    expect(frame).not.toBeNull();
    lane().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: p[0]!.x + 50, clientY: 50 }));
    const rows = (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");
    expect(rows.map((r) => r.label)).toEqual(["lane.curve", "lane.shape", "lane.shapeRate", "lane.delete"]);
    expect(rows[0]!.usable).toBe(true);
    const saw = rows[1]!.sub!.filter((e): e is MenuRow => e.kind === "row")[1]!;
    expect(saw.usable).toBe(true);
    saw.run();
    const sent = app.sent.at(-1) as { type: string; shape: string; start: number; end: number; rate: number; from: number; to: number };
    expect(sent).toMatchObject({ type: "insertAutoShape", lane: OLD, shape: "saw", rate: TPQ });
    expect(sent.end).toBeGreaterThan(sent.start);
    expect(sent.start % TPQ).toBe(0);
    expect(sent.from).toBeGreaterThan(sent.to);
    // The next press lets go of the stretch.
    pointer("pointerdown", p[3]!.x + 80, 60);
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(target.querySelector("[data-test=auto-range]")).toBeNull();
  });
});
