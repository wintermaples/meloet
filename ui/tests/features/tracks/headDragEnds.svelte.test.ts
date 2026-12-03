// A track head's press and drag end once: a release the head does not hear (its capture lost) still ends it with one
// intent, a head taken away while pressed ends it with none (no drag left for a later move with no button), and Esc still
// cancels.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppState, TrackView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import { trackEdit } from "../../../src/state/trackEdit.svelte";
import { cancelDrag, pointerHeld } from "../../../src/state/drag.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  trackEdit.chosen = [];
  target = document.createElement("div");
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  vi.unstubAllGlobals();
});

/** Four tracks of one row each (64 high), the third one chosen. */
function four(): AppState {
  const s = structuredClone(fakeScene("r13P1")!.state) as AppState;
  const base = s.song.tracks[0]!;
  s.song.tracks = [1, 2, 3, 4].map((id, i): TrackView => ({ ...base, id, number: i + 1, name: `t${id}`, lanes: [], clips: [] }));
  s.song.folders = [];
  s.song.playTarget = 3;
  return s;
}
const props = $state<{ near: { from: number; to: number } | null }>({ near: null });
function show(): void {
  props.near = null;
  app.setState(four());
  mounted = mount(TrackHeads, { target, props });
  flushSync();
}
const head = (id: number) => [...target.querySelectorAll<HTMLElement>('[data-test="track-head"]')].find((h) => h.textContent?.includes(`t${id}`));
function pointer(el: EventTarget | undefined, type: string, y: number, buttons = type === "pointerup" ? 0 : 1): void {
  el?.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, buttons, clientY: y }));
  flushSync();
}
const placed = () => app.sent.filter((c) => c.type === "placeTrack");

it("a release the head does not hear ends the drag with one PlaceTrack", () => {
  show();
  pointer(head(1), "pointerdown", 32);
  pointer(head(1), "pointermove", 32 + 160);
  expect(head(1)!.classList.contains("lifted")).toBe(true);
  pointer(document.body, "pointerup", 32 + 160);
  expect(placed()).toHaveLength(1);
  expect(head(1)!.classList.contains("lifted")).toBe(false);
  expect(cancelDrag()).toBe(false);
  expect(pointerHeld()).toBe(false);
});

it("a pressed head taken out of the page ends the press: a later move with no button lifts nothing, and nothing is sent", () => {
  show();
  props.near = { from: 0, to: 4 };
  flushSync();
  pointer(head(1), "pointerdown", 32);
  // The rows in the page move on (the chosen track was brought into view): the head is not built any more.
  props.near = { from: 2, to: 4 };
  flushSync();
  expect(head(1)).toBeUndefined();
  pointer(document.body, "pointerup", 32);
  props.near = { from: 0, to: 4 };
  flushSync();
  pointer(head(1), "pointermove", 32 + 160, 0);
  expect(head(1)!.classList.contains("lifted")).toBe(false);
  pointer(head(1), "pointerup", 32 + 160);
  expect(app.sent).toEqual([]);
  expect(pointerHeld()).toBe(false);
});

it("Esc cancels the drag, and the release after it sends nothing", () => {
  show();
  pointer(head(1), "pointerdown", 32);
  pointer(head(1), "pointermove", 32 + 160);
  expect(cancelDrag()).toBe(true);
  flushSync();
  expect(head(1)!.classList.contains("lifted")).toBe(false);
  expect(pointerHeld()).toBe(false);
  pointer(document.body, "pointerup", 32 + 160);
  expect(app.sent).toEqual([]);
});
