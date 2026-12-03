// The meters the surface draws follow their tracks and folders when the song's order changes.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, FolderView, TrackView } from "../../src/bridge";
import Surface from "../../src/shell/Surface.svelte";
import type { Batch } from "../../src/gl/batch";
import { rgb } from "../../src/gl/color";
import { METER } from "../../src/gl/dims";
import { resetPool } from "../../src/gl/pool";
import { Renderer } from "../../src/gl/renderer";
import { glRegion, glSlot, type MeterSource } from "../../src/gl/slot";
import { fakeScene, fakeState } from "../../scenes";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

/** A fake WebGL2 that answers every call, a rAF turned by hand, and the rectangles of every draw. */
function fakePage() {
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => {
    const gl = new Proxy(
      {},
      {
        get: (_, name: string) => {
          if (name === "getShaderParameter" || name === "getProgramParameter") return () => true;
          return typeof name === "string" && /^[A-Z_0-9]+$/.test(name) ? 1 : () => ({});
        },
      },
    );
    return gl as never;
  });
  let last: number[][] = [];
  const draw = Renderer.prototype.draw;
  vi.spyOn(Renderer.prototype, "draw").mockImplementation(function (this: Renderer, batch: Batch, width: number, height: number) {
    last = batch.rects();
    draw.call(this, batch, width, height);
  });
  const frame = () => {
    for (const f of frames.splice(0)) f(0);
  };
  return { frame, last: () => last };
}

const actions: { destroy(): void }[] = [];
/** Meters of `sources`, one above the other, 100 px apart, in one region. */
function meters(sources: MeterSource[]): void {
  const host = document.body.appendChild(document.createElement("div"));
  host.getBoundingClientRect = () => new DOMRect(0, 0, 400, 100 * sources.length);
  actions.push(glRegion(host, "trackMeters"));
  sources.forEach((source, i) => {
    const el = host.appendChild(document.createElement("div"));
    el.getBoundingClientRect = () => new DOMRect(12, 100 * i, 180, 9);
    actions.push(glSlot(el, { kind: "meter", source, gap: 1 }));
  });
}

const sameColor = (r: number[], name: (typeof METER)[keyof typeof METER]) => rgb(name).every((c, k) => Math.fround(c) === r[4 + k]);
/** What the meter at place `i` (of `meters`) shows in the last draw. */
function shown(rects: number[][], i: number): { lit: boolean; clipped: boolean } {
  const mine = rects.filter((r) => r[1]! >= 100 * i && r[1]! < 100 * (i + 1));
  return { lit: mine.some((r) => sameColor(r, METER.ok) || sameColor(r, METER.hot)), clipped: mine.some((r) => sameColor(r, METER.clip)) };
}

const track = (base: TrackView, id: number, number: number): TrackView => ({ ...base, id, number, name: `T${id}` });
const folder = (base: FolderView, id: number): FolderView => ({ ...base, id, name: `F${id}` });
function withSong(tracks: TrackView[], folders: FolderView[] = []): AppState {
  const s = fakeState();
  return { ...s, song: { ...s.song, tracks, folders } };
}

describe("meters follow what they meter", () => {
  let now: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    resetPool();
    now = vi.spyOn(performance, "now").mockReturnValue(1000);
  });
  afterEach(() => {
    for (const a of actions.splice(0)) a.destroy();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    app.reset();
    document.body.innerHTML = "";
  });

  const base = () => fakeState().song.tracks[0]!;

  it("after the first track is deleted, the second track's meter shows neither the deleted track's level nor its clip mark", () => {
    const { frame, last } = fakePage();
    meters([{ track: 1 }]);
    app.setState(withSong([track(base(), 1, 1), track(base(), 2, 2)]));
    const surface = mount(Surface, { target: document.body });
    flushSync();
    app.tellTelemetry(app.telemetryWith({ trackPeaks: new Float32Array([1.2, 1.2, 0, 0]) }));
    frame();
    expect(shown(last(), 0)).toEqual({ lit: true, clipped: true });

    app.setState(withSong([track(base(), 2, 1)]));
    flushSync();
    now.mockReturnValue(1020);
    app.tellTelemetry(app.telemetryWith({ trackPeaks: new Float32Array([0, 0]) }));
    frame();
    expect(shown(last(), 0)).toEqual({ lit: false, clipped: false });
    unmount(surface);
  });

  it("two tracks swap, and a frame of the new order comes before the song in that order: each meter shows its own track's level and clip mark", () => {
    const { frame, last } = fakePage();
    meters([{ track: 1 }, { track: 2 }]);
    app.setState(withSong([track(base(), 1, 1), track(base(), 2, 2)]));
    const surface = mount(Surface, { target: document.body });
    flushSync();
    app.tellTelemetry(app.telemetryWith({ trackPeaks: new Float32Array([1.2, 1.2, 0, 0]) }));
    frame();
    expect([shown(last(), 0), shown(last(), 1)]).toEqual([
      { lit: true, clipped: true },
      { lit: false, clipped: false },
    ]);

    // Rust reads the meters in the new order (track 2 first) before the screen gets the song in that order.
    now.mockReturnValue(1017);
    app.tellTelemetry(app.telemetryWith({ trackPeaks: new Float32Array([0, 0, 1.2, 1.2]) }));
    frame();
    app.setState(withSong([track(base(), 2, 1), track(base(), 1, 2)]));
    flushSync();
    now.mockReturnValue(1034);
    app.tellTelemetry(app.telemetryWith({ trackPeaks: new Float32Array([0, 0, 1.2, 1.2]) }));
    frame();
    expect([shown(last(), 0), shown(last(), 1)]).toEqual([
      { lit: false, clipped: false },
      { lit: true, clipped: true },
    ]);
    unmount(surface);
  });

  it("a folder added before another: the other folder's meter keeps its level and clip mark, the new one's is dark", () => {
    const { frame, last } = fakePage();
    const f = fakeScene("r13P1")!.state.song.folders[0]!;
    meters([{ folder: 0 }, { folder: 1 }]);
    const tracks = [track(base(), 1, 1)];
    app.setState(withSong(tracks, [folder(f, 901)]));
    const surface = mount(Surface, { target: document.body });
    flushSync();
    app.tellTelemetry(app.telemetryWith({ folderPeaks: new Float32Array([1.2, 1.2]) }));
    frame();
    expect(shown(last(), 0)).toEqual({ lit: true, clipped: true });

    app.setState(withSong(tracks, [folder(f, 900), folder(f, 901)]));
    flushSync();
    now.mockReturnValue(1020);
    app.tellTelemetry(app.telemetryWith({ folderPeaks: new Float32Array([0, 0, 0, 0]) }));
    frame();
    expect([shown(last(), 0), shown(last(), 1)]).toEqual([
      { lit: false, clipped: false },
      { lit: true, clipped: true },
    ]);
    unmount(surface);
  });
});
