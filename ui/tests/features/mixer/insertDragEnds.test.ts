// The insert reorder of a mixer strip: the press itself is held, so a release outside the strip still ends the drag with
// one MoveInsert, a press let go outside before it moved leaves no drag for a later move with no button, the strip taken
// away ends it with none, and Esc still cancels. The effect is found again by its id at release (undo may move it meanwhile).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { cancelDrag, pointerHeld } from "../../../src/state/drag.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  vi.useRealTimers();
});

const scene = (): AppState => structuredClone(fakeScene("mixer")!.state);
const strip = () => target.querySelector<HTMLElement>('[data-strip="track-14"]');
/** The insert slots of track 14, each 24 high and 26 apart. */
function slots(): HTMLElement[] {
  const all = [...(strip()?.querySelectorAll<HTMLElement>("[data-test=mixer-insert]") ?? [])];
  all.forEach((el, i) => (el.getBoundingClientRect = () => new DOMRect(0, i * 26, 100, 24)));
  return all;
}
function show(): void {
  app.setState(scene());
  mounted = mount(MixerStrips, { target });
  flushSync();
}
function pointer(el: EventTarget, type: string, y: number, buttons = type === "pointerup" ? 0 : 1): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: 10, clientY: y, button: 0, buttons }));
  flushSync();
}
const lifted = () => target.querySelector(".lifted");

it("a release outside the strip ends the drag with one MoveInsert", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(first!, "pointermove", 40);
  expect(lifted()).not.toBeNull();
  pointer(document.body, "pointerup", 40);
  expect(app.sent).toEqual([{ type: "moveInsert", insert: { strip: { kind: "track", id: 14 }, slot: 0 }, to: 1 }]);
  expect(lifted()).toBeNull();
  expect(cancelDrag()).toBe(false);
  expect(pointerHeld()).toBe(false);
});

it("a press let go outside the strip before it moved leaves nothing: a later move with no button lifts no slot", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(document.body, "pointerup", 10);
  pointer(first!, "pointermove", 40, 0);
  expect(lifted()).toBeNull();
  expect(cancelDrag()).toBe(false);
  pointer(first!, "pointerup", 40);
  expect(app.sent.filter((c) => c.type === "moveInsert")).toEqual([]);
  expect(pointerHeld()).toBe(false);
});

it("the strip taken away during the drag ends it, and nothing is sent", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(first!, "pointermove", 40);
  const s = scene();
  s.song.tracks = s.song.tracks.filter((tr) => tr.id !== 14);
  app.setState(s);
  flushSync();
  expect(strip()).toBeNull();
  pointer(document.body, "pointerup", 40);
  expect(app.sent).toEqual([]);
  expect(cancelDrag()).toBe(false);
  expect(pointerHeld()).toBe(false);
});

it("Esc cancels the drag, and the release after it sends nothing", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(first!, "pointermove", 40);
  expect(cancelDrag()).toBe(true);
  flushSync();
  expect(lifted()).toBeNull();
  expect(pointerHeld()).toBe(false);
  pointer(document.body, "pointerup", 40);
  expect(app.sent).toEqual([]);
});

/** The scene with the effect of track 14's first slot put in slot `to` (as undo can do while it is dragged); null: taken away. */
function effectMoved(to: number | null): AppState {
  const s = scene();
  const slots = s.song.tracks.find((tr) => tr.id === 14)!.slots;
  const effect = slots[0]!;
  slots[0] = null;
  if (to !== null) slots[to] = effect;
  return s;
}

it("the effect moved meanwhile is moved from where it is now, to the place it was let go at", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(first!, "pointermove", 40);
  app.setState(effectMoved(3));
  flushSync();
  pointer(document.body, "pointerup", 40);
  expect(app.sent).toEqual([{ type: "moveInsert", insert: { strip: { kind: "track", id: 14 }, slot: 3 }, to: 2 }]);
});

it("the effect taken away from the strip meanwhile: the release moves nothing", () => {
  show();
  const [first] = slots();
  pointer(first!, "pointerdown", 10);
  pointer(first!, "pointermove", 40);
  app.setState(effectMoved(null));
  flushSync();
  pointer(document.body, "pointerup", 40);
  expect(app.sent).toEqual([]);
  expect(pointerHeld()).toBe(false);
});
