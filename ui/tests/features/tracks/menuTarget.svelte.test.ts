// 「上へ動かす」 and 「下へ動かす」 of a track head's right-click menu move the track from where it is when the row is pressed: the menu
// stays open while undo or the AI link moves tracks.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppState, TrackView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { trackEdit } from "../../../src/state/trackEdit.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  trackEdit.chosen = [];
  contextMenu.open = null;
  target = document.createElement("div");
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  vi.unstubAllGlobals();
});

/** Four tracks in the order `ids`, track 1 the selected one. */
function tracks(ids: number[]): AppState {
  const s = structuredClone(fakeScene("r13P1")!.state) as AppState;
  const base = s.song.tracks[0]!;
  s.song.tracks = ids.map((id, i): TrackView => ({ ...base, id, number: i + 1, name: `t${id}`, lanes: [], clips: [] }));
  s.song.folders = [];
  s.song.playTarget = 1;
  return s;
}
const props = $state<{ near: { from: number; to: number } | null }>({ near: null });
function openMenu(): void {
  app.setState(tracks([1, 2, 3, 4]));
  mounted = mount(TrackHeads, { target, props });
  flushSync();
  const head = [...target.querySelectorAll<HTMLElement>('[data-test="track-head"]')].find((h) => h.textContent?.includes("t1"))!;
  head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
  flushSync();
}
const row = (label: string) => (contextMenu.open?.entries ?? []).find((e): e is MenuRow => e.kind === "row" && e.label === label)!;

it("the track moved meanwhile goes one up or down from where it is now", () => {
  openMenu();
  const up = row("menu.moveTrackUp");
  const down = row("menu.moveTrackDown");
  app.setState(tracks([2, 1, 3, 4]));
  flushSync();
  down.run();
  up.run();
  expect(app.sent.filter((c) => c.type === "moveTrack")).toEqual([
    { type: "moveTrack", track: 1, to: 2 },
    { type: "moveTrack", track: 1, to: 0 },
  ]);
});

it("the track gone meanwhile, or already at the end: nothing", () => {
  openMenu();
  const down = row("menu.moveTrackDown");
  app.setState(tracks([2, 3, 4, 1]));
  flushSync();
  down.run();
  app.setState(tracks([2, 3, 4]));
  flushSync();
  down.run();
  expect(app.sent.filter((c) => c.type === "moveTrack")).toEqual([]);
});
