// The mounted note area while something is held or the song moves on: no page turn under a held pointer, a drag
// dropped when another take is shown, no edit started while recording or counting in,
// and the fit on opening for a clip of another song with the same id.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, TakeNotes } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { decodeTake } from "../../../src/bridge/take";
import Roll from "../../../src/features/pianoroll/Roll.svelte";
import { prPanels } from "../../../src/features/pianoroll/band.svelte";
import { prView, pxPerTick } from "../../../src/state/view.svelte";
import { runFrameCallbacks } from "../../../src/gl/slot";
import { watchPointer } from "../../../src/state/drag.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

// jsdom does not measure sizes: the note area is 668 × 440.
const proto = HTMLElement.prototype;
const hadW = Object.getOwnPropertyDescriptor(proto, "clientWidth");
const hadH = Object.getOwnPropertyDescriptor(proto, "clientHeight");
beforeAll(() => {
  Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 668 });
  Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => 440 });
});
afterAll(() => {
  if (hadW) Object.defineProperty(proto, "clientWidth", hadW);
  if (hadH) Object.defineProperty(proto, "clientHeight", hadH);
});

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  prView.shownClip = null;
  prView.tool = "select";
  prView.follow = false;
  prPanels.list = true;
  prPanels.inspector = true;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  prView.tool = "select";
});

async function open(edit?: (s: AppState) => void): Promise<{ s: AppState; take: TakeNotes }> {
  const s = fakeScene("pianoRoll")!.state;
  edit?.(s);
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  mounted = mount(Roll, { target });
  flushSync();
  return { s, take };
}

const q = (sel: string) => target.querySelector<HTMLElement>(sel)!;
const pointer = (el: Element, type: string, init: PointerEventInit) =>
  el.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, isPrimary: true, ...init }));
const playingAt = (tick: number) =>
  app.setTelemetry(app.telemetryWith({ position: { tick, ticksPerUs: 0, state: "playing", countInBeatsLeft: 0, lap: 0 } }));

describe("while playing, a held pointer is not paged away from", () => {
  it("no page turn while a pointer is held in the piano roll; paging goes on at the first frame after release", async () => {
    await open((s) => (s.transport = { ...s.transport, state: "playing" }));
    expect(prView.follow).toBe(true);
    const before = prView.scrollTick;
    playingAt(before + (3 * 668) / pxPerTick(100));
    pointer(q(".area"), "pointerdown", { clientX: 300, clientY: 5 });
    runFrameCallbacks();
    expect(prView.scrollTick).toBe(before);
    pointer(q(".area"), "pointerup", { clientX: 300, clientY: 5 });
    runFrameCallbacks();
    expect(prView.scrollTick).toBeGreaterThan(before);
  });

  it("a release that was never seen (the window lost the focus) does not stop the paging", async () => {
    target.className = "app";
    const stop = watchPointer(document);
    try {
      await open((s) => (s.transport = { ...s.transport, state: "playing" }));
      const before = prView.scrollTick;
      playingAt(before + (3 * 668) / pxPerTick(100));
      pointer(q('[data-test="pr-ruler"]'), "pointerdown", { clientX: 300 });
      runFrameCallbacks();
      expect(prView.scrollTick).toBe(before);
      window.dispatchEvent(new Event("blur"));
      runFrameCallbacks();
      expect(prView.scrollTick).toBeGreaterThan(before);
    } finally {
      stop();
    }
  });
});

describe("a drag of the take shown at the press", () => {
  it("is dropped when another take is shown before release: nothing is written into the new take", async () => {
    const { take } = await open();
    prView.tool = "draw";
    pointer(q(".area"), "pointerdown", { clientX: 300, clientY: 5 });
    shown.setShown({ clip: shown.shown.clip, track: shown.shown.track, take: { ...take, id: take.id + 100 } });
    flushSync();
    pointer(q(".area"), "pointerup", { clientX: 300, clientY: 5 });
    expect(app.sent.filter((c) => c.type === "addNote" || c.type === "addNotes")).toEqual([]);
  });
});

describe("while counting in or recording", () => {
  it("the draw tool writes nothing and plays nothing", async () => {
    await open((s) => (s.transport = { ...s.transport, state: "countIn" }));
    prView.tool = "draw";
    pointer(q(".area"), "pointerdown", { clientX: 300, clientY: 5 });
    pointer(q(".area"), "pointerup", { clientX: 300, clientY: 5 });
    expect(app.sent).toEqual([]);
  });

  it("the ruler shows no new loop range and sends nothing", async () => {
    await open((s) => (s.transport = { ...s.transport, state: "recording" }));
    expect(target.querySelector(".loop-mark")).toBeNull();
    const ruler = q('[data-test="pr-ruler"]');
    const bar = 4 * TPQ * pxPerTick(100);
    pointer(ruler, "pointerdown", { clientX: bar + 2 });
    pointer(ruler, "pointermove", { clientX: 3 * bar - 2 });
    flushSync();
    expect(target.querySelector(".loop-mark")).toBeNull();
    pointer(ruler, "pointerup", { clientX: 3 * bar - 2 });
    expect(app.sent).toEqual([]);
  });
});

describe("opening a clip of another song with the same id", () => {
  it("fits again (zoom and scroll to the clip); the same song's clip keeps the view", async () => {
    const { s, take } = await open();
    const fitted = { scrollTick: prView.scrollTick, quarterPx: prView.quarterPx };
    prView.scrollTick = fitted.scrollTick + 50 * 4 * TPQ;
    prView.quarterPx = 320;
    // The same song: an edit gives the clip again, with the same id.
    shown.setShown({ clip: { ...shown.shown.clip! }, track: shown.shown.track, take });
    flushSync();
    expect(prView.scrollTick).toBe(fitted.scrollTick + 50 * 4 * TPQ);
    // Another song (a new serial) whose clip has the same id.
    const next = fakeScene("pianoRoll")!.state;
    next.song = { ...next.song, serial: s.song.serial + 1 };
    const track = next.song.tracks[0]!;
    const clip = track.clips.find((c) => c.id === next.arrange.pianoRollClip)!;
    expect(clip.id).toBe(shown.shown.clip!.id);
    app.setState(next);
    shown.setShown({ clip, track, take });
    flushSync();
    expect({ scrollTick: prView.scrollTick, quarterPx: prView.quarterPx }).toEqual(fitted);
  });
});
