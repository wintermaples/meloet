// Dragging a point of a mounted lane of steps (the mute): it is drawn where core will put it, on 0 or 1 (docs/architecture.md
// 21-5, `on_step`), the intent on release gives the value drawn, and a drag that ends on the step it began on sends nothing.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import type { AppState, Command, LanePoints } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { dragReading } from "../../../src/state/drag.svelte";
import { watchSlots, type GlRect, type GlSlot } from "../../../src/gl/slot";
import { onStep } from "../../../src/model/lanes";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const POINTS = new Map<number, LanePoints>();
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  peekLanePoints: (id: number) => POINTS.get(id),
  lanePoints: (id: number) => (POINTS.has(id) ? Promise.resolve(POINTS.get(id)!) : new Promise<LanePoints>(() => {})),
}));

const BAR = 4 * TPQ;
const LANE = 510;
const VALUES = [0, 1, 0, 1];

const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const slots = new Map<HTMLElement, GlSlot>();
let stopWatch: () => void = () => {};
beforeEach(async () => {
  app.reset();
  POINTS.clear();
  POINTS.set(LANE, { id: LANE, step: true, ticks: Float64Array.from([0, 2 * BAR, 3 * BAR, 5 * BAR]), values: Float32Array.from(VALUES) });
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  slots.clear();
  stopWatch = watchSlots({
    attach: (node, slot) => slots.set(node, slot),
    update: (node, slot) => slots.set(node, slot),
    detach: (node) => slots.delete(node),
  });
  app.setState(muteLane());
  mounted = mount(Arrange, { target });
  flushSync();
  for (let i = 0; i < 4; i++) await Promise.resolve();
  flushSync();
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  stopWatch();
  target.remove();
  dragReading.text = null;
});

/** The open lane of the scene autoMove, as the mute lane of its track. */
function muteLane(): AppState {
  const s = structuredClone(fakeScene("autoMove")!.state);
  const lane = s.song.tracks[0]!.lanes[0]!;
  s.song.tracks[0]!.lanes[0] = { ...lane, target: { kind: "mute" }, name: { kind: "mute" }, step: true, points: VALUES.length };
  s.automation.selected = null;
  return s;
}
const lane = () => target.querySelector<HTMLElement>("[data-test=auto-lane]")!;
const rects = (): readonly GlRect[] => {
  const s = slots.get(lane());
  return s?.kind === "rects" ? s.rects : [];
};
/** The middles of the drawn point squares (6×6), left to right. */
const squares = (): { x: number; y: number }[] =>
  rects()
    .filter((r) => r.w === 6 && r.h === 6)
    .map((r) => ({ x: r.x + 3, y: r.y + 3 }))
    .sort((a, b) => a.x - b.x);
function pointer(type: string, x: number, y: number): void {
  lane().dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0 }));
  flushSync();
}
const moves = () => app.sent.filter((c): c is Extract<Command, { type: "moveAutoPoints" }> => c.type === "moveAutoPoints");

it("a dragged point of the mute lane is drawn only at 0 or 1, and the intent on release gives the value drawn", () => {
  const before = squares();
  expect(before).toHaveLength(VALUES.length);
  const [off, on] = [before[0]!.y, before[1]!.y];
  const full = off - on;
  const grab = before[2]!;
  pointer("pointerdown", grab.x, grab.y);
  pointer("pointermove", grab.x, grab.y - 0.3 * full);
  expect(squares()[2]!.y).toBe(off);
  pointer("pointermove", grab.x, grab.y - 0.7 * full);
  expect(squares()[2]!.y).toBe(on);
  pointer("pointerup", grab.x, grab.y - 0.7 * full);
  expect(moves()).toHaveLength(1);
  const sent = moves()[0]!;
  expect(sent).toMatchObject({ lane: LANE, points: [2], dTick: 0 });
  expect(onStep(Math.fround(VALUES[2]! + Math.fround(sent.dValue)), 2)).toBe(1);
  // Until the answer, the point stays drawn where it was let go.
  expect(squares()[2]!.y).toBe(on);
});

it("a drag that ends on the step the point began on sends nothing", () => {
  const before = squares();
  const full = before[0]!.y - before[1]!.y;
  const grab = before[2]!;
  pointer("pointerdown", grab.x, grab.y);
  pointer("pointermove", grab.x, grab.y - 0.4 * full);
  pointer("pointerup", grab.x, grab.y - 0.4 * full);
  expect(moves()).toEqual([]);
  expect(squares().map((p) => p.y)).toEqual(before.map((p) => p.y));
});
