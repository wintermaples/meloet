// Drags on an audio clip in the arrange: a gain line drag ends even when its clip leaves the view (the line that held the
// pointer is removed with it), Esc still cancels, and one press where an onset line crosses the volume line is one drag.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppState, ClipView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { audioDrag } from "../../../src/features/arrange/audioDrag.svelte";
import AudioClipHandles from "../../../src/features/arrange/AudioClipHandles.svelte";
import LevelLine from "../../../src/features/arrange/LevelLine.svelte";
import WarpMarks from "../../../src/features/arrange/WarpMarks.svelte";
import { gainLineY, waveArea } from "../../../src/features/arrange/audioClipGeom";
import { clipOnsetMarks } from "../../../src/features/arrange/warp";
import { clipBox, type LaneDims, type View } from "../../../src/geom/lanes";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import { warpUi } from "../../../src/state/warpUi.svelte";
import { mapOf } from "../../../src/time/bars";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const mounted: Record<string, unknown>[] = [];
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  audioDrag.now = null;
  dragReading.text = null;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  for (const m of mounted.splice(0)) unmount(m);
  target.remove();
  audioDrag.now = null;
  dragReading.text = null;
});

function pointer(el: Element, type: string, clientX: number, clientY: number): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0, buttons: type === "pointerup" ? 0 : 1 }));
  flushSync();
}

function gainLine() {
  const dims: LaneDims = { trackH: 64, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 };
  const view: View = { pxPerTick: 64 / BAR, scrollX: 0, width: 2000 };
  const s = fakeScene("audioEdit")!.state as AppState;
  const vocal = s.song.tracks.find((tr) => tr.kind.kind === "vocal")!;
  app.setState(s);
  const props = $state({ view, dims, tracks: [vocal], selected: new Set([72]), busy: false });
  mounted.push(mount(AudioClipHandles, { target, props }));
  flushSync();
  const clip = vocal.clips[1]!;
  const area = waveArea(dims, clipBox(view, dims, 0, clip.start, clip.end));
  const line = target.querySelector('[data-test="clip-gain-line"]')!;
  pointer(line, "pointerdown", 450, gainLineY(area, -3));
  pointer(line, "pointermove", 450, area.bottom + 10);
  expect(audioDrag.now).toEqual({ clip: 72, gainDb: -60 });
  return { props, view, area };
}

it("a gain line drag whose clip is scrolled out of view ends on release, and sends nothing", () => {
  const { props, view, area } = gainLine();
  // The view scrolls sideways while the button is held: the clip and its line leave the view.
  props.view = { ...view, scrollX: 100000 };
  flushSync();
  expect(target.querySelectorAll('[data-test="clip-gain-line"]').length).toBe(0);
  // The release reaches the clip area (the line is gone).
  pointer(target, "pointerup", 450, area.bottom + 10);
  expect(app.sent).toEqual([]);
  expect(dragReading.text).toBeNull();
  expect(audioDrag.now).toBeNull();
  expect(cancelDrag()).toBe(false);
});

it("Esc cancels a gain line drag, and the release after it sends nothing", () => {
  const { area } = gainLine();
  expect(cancelDrag()).toBe(true);
  expect(audioDrag.now).toBeNull();
  pointer(target, "pointerup", 450, area.bottom + 10);
  expect(app.sent).toEqual([]);
});

it("a press on an onset line where the volume line crosses it starts one drag and sends one intent", () => {
  const D: LaneDims = { trackH: 160, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 };
  const V: View = { pxPerTick: 0.02, scrollX: 4 * BAR * 0.02 - 10, width: 800 };
  warpUi.grid = TPQ / 2;
  const state: AppState = fakeScene("warp")!.state;
  let clip: ClipView | undefined;
  for (const t of state.song.tracks) {
    t.clips = t.clips.map((c) => {
      if (c.audio === null) return c;
      clip = { ...c, audio: { ...c.audio, level: [{ tick: 0, db: 0 }] } };
      return clip;
    });
  }
  app.setState(state);
  const sel = state.params.selected;
  const onsets = sel?.kind === "clip" && sel.warp ? sel.warp.onsets : [];
  const row = state.song.tracks.findIndex((t) => t.clips.some((c) => c.id === clip!.id));
  const tracks = state.song.tracks;
  // In the arrange's order on the clip area: the handles, the onset marks, the volume line.
  mounted.push(mount(AudioClipHandles, { target, props: { view: V, dims: D, tracks, selected: new Set([clip!.id]), busy: false } }));
  mounted.push(mount(WarpMarks, { target, props: { view: V, dims: D, tracks, busy: false } }));
  mounted.push(mount(LevelLine, { target, props: { view: V, dims: D, tracks, selected: new Set([clip!.id]), busy: false } }));
  flushSync();
  const area = waveArea(D, clipBox(V, D, row, clip!.start, clip!.end));
  const late = clipOnsetMarks(mapOf(state.timeline), V, clip!, onsets, clip!.audio!.warp, warpUi.grid)[1]!;
  const y = gainLineY(area, clip!.audio!.gainDb);
  pointer(target, "pointerdown", late.x, y);
  pointer(target, "pointermove", late.x - 12, y - 6);
  expect(Object.keys(audioDrag.now ?? {}).sort()).toEqual(["clip", "warp"]);
  pointer(target, "pointerup", late.x - 12, y - 6);
  expect(app.sent.map((c) => c.type)).toEqual(["moveWarpMarker"]);
});
