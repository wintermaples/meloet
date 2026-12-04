// While a mouse button is held in the arrange (a clip, a box select, a handle …), the wheel neither scrolls sideways nor
// zooms: drags count px from the press, so what is held would slip from the pointer.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import type { AppState, ClipView } from "../../../src/bridge";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { watchPointer } from "../../../src/state/drag.svelte";
import { arrangeView, DEFAULT_ARRANGE_BAR, prView } from "../../../src/state/view.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
let stopWatching: () => void;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  stopWatching = watchPointer(document);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  stopWatching();
  arrangeView.barPx = DEFAULT_ARRANGE_BAR;
  Object.assign(prView, { scrollTick: 0, areaWidth: 0, follow: true, focus: "arrange" });
});

const q = (sel: string) => target.querySelector<HTMLElement>(sel)!;
const clip = (id: number, fromBar: number, toBar: number): ClipView => ({
  id,
  name: `c${id}`,
  start: (fromBar - 1) * BAR,
  end: (toBar - 1) * BAR,
  take: 1,
  takes: 1,
  takeId: 100 + id,
  takeOffset: 0,
  noteCount: 0,
  audio: null,
  comp: [],
});
const wheel = (init: WheelEventInit) => {
  const e = new WheelEvent("wheel", { bubbles: true, cancelable: true, ...init });
  q(".time").dispatchEvent(e);
  flushSync();
  return e;
};
const shift = () => q(".bar-strip").style.transform;

it("no sideways scroll and no zoom by the wheel while a button is held; both again after the release", () => {
  const state: AppState = app.stateWith((s) => (s.song.tracks[0]!.clips = [clip(1, 1, 5), clip(2, 30, 34)]));
  app.setState(state);
  mounted = mount(Arrange, { target });
  flushSync();
  const lanes = q(".lanes");
  lanes.firstElementChild!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, isPrimary: true, clientX: 500, clientY: 30 }));
  flushSync();
  const before = shift();
  expect(wheel({ deltaY: 100, shiftKey: true }).defaultPrevented).toBe(true);
  expect(wheel({ deltaY: -100, ctrlKey: true, clientX: 640 }).defaultPrevented).toBe(true);
  expect(shift()).toBe(before);
  expect(arrangeView.barPx).toBe(DEFAULT_ARRANGE_BAR);
  lanes.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, cancelable: true, button: 0, isPrimary: true, clientX: 500, clientY: 30 }));
  flushSync();
  wheel({ deltaY: 100, shiftKey: true });
  expect(shift()).toBe("translateX(-100px)");
  wheel({ deltaY: -100, ctrlKey: true, clientX: 640 });
  expect(arrangeView.barPx).not.toBe(DEFAULT_ARRANGE_BAR);
});
