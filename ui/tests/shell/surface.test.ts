// One surface per section (glRegion box). Contexts are reused and their number stays in budget. Without WebGL2 (jsdom) the screen does not break.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Surface from "../../src/shell/Surface.svelte";
import { decodeTelemetry } from "../../src/bridge/telemetry";
import { encodeTelemetry } from "../../scenes";
import { CONTEXT_BUDGET, REGIONS } from "../../src/gl/budget";
import type { Batch } from "../../src/gl/batch";
import { rgb } from "../../src/gl/color";
import { Engine } from "../../src/gl/engine";
import { contextsMade, resetPool } from "../../src/gl/pool";
import { Renderer } from "../../src/gl/renderer";
import { dbToLength, peakToDb } from "../../src/gl/level";
import { everyGlFrame, glRegion, glSlot, type GlSlot, type MeterSource } from "../../src/gl/slot";
import type { RegionName } from "../../src/gl/budget";

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

/** A fake WebGL2 that only counts calls. */
function fakeGl() {
  const calls = { drawArrays: 0, clear: 0 };
  const gl = new Proxy(
    {},
    {
      get: (_, name: string) => {
        if (name === "getShaderParameter" || name === "getProgramParameter") return () => true;
        if (name === "drawArrays" || name === "clear") return () => void (calls[name] += 1);
        return typeof name === "string" && /^[A-Z_0-9]+$/.test(name) ? 1 : () => ({});
      },
    },
  );
  return { gl, calls };
}

type Made = { canvas: HTMLCanvasElement; alpha: boolean; calls: { drawArrays: number; clear: number } };

/** A fake WebGL2 and a rAF turned by hand. */
function fakePage() {
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  const made: Made[] = [];
  /** A canvas that receives a copy (bitmaprenderer, not a WebGL context). */
  const copied: HTMLCanvasElement[] = [];
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(function (this: HTMLCanvasElement, id: string, options?: unknown) {
    if (id === "bitmaprenderer") return { transferFromImageBitmap: () => void copied.push(this) } as never;
    const { gl, calls } = fakeGl();
    made.push({ canvas: this, alpha: (options as { alpha: boolean }).alpha, calls });
    return gl as never;
  });
  const drawn: { canvas: number; rects: number[][]; width: number; height: number }[] = [];
  const draw = Renderer.prototype.draw;
  vi.spyOn(Renderer.prototype, "draw").mockImplementation(function (this: Renderer, batch: Batch, width: number, height: number) {
    drawn.push({ canvas: drawn.length, rects: batch.rects(), width, height });
    draw.call(this, batch, width, height);
  });
  const frame = () => {
    for (const f of frames.splice(0)) f(0);
  };
  return { made, drawn, frame, copied };
}

function box(rect: DOMRect, parent: HTMLElement = document.body): HTMLElement {
  const el = parent.appendChild(document.createElement("div"));
  el.getBoundingClientRect = () => rect;
  return el;
}

/** The batch keeps colors as 32-bit floats. */
const f32 = (c: readonly number[]) => c.map(Math.fround);
/** The readings telemetry version 5 added, as when nothing is measured. */
const TELEMETRY_V5 = { masterReductionDb: 0, spectrum: new Uint8Array(24), lufsShort: null, lufsIntegrated: null, truePeakDb: null, referenceSpectrum: null };

const actions: { destroy(): void }[] = [];
function region(node: HTMLElement, name: RegionName): HTMLElement {
  actions.push(glRegion(node, name));
  return node;
}
function slot(node: HTMLElement, s: GlSlot): { destroy(): void } {
  const a = glSlot(node, s);
  actions.push(a);
  return a;
}

describe("WebGL surfaces", () => {
  beforeEach(() => resetPool());
  afterEach(() => {
    for (const a of actions.splice(0)) a.destroy();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    document.body.innerHTML = "";
  });

  it("if WebGL2 cannot be got, leave the box empty and report once", () => {
    vi.stubGlobal("ResizeObserver", FakeResizeObserver);
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
    vi.stubGlobal("cancelAnimationFrame", () => {});
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    slot(region(box(new DOMRect(0, 0, 64, 4)), "inputMeter"), { kind: "velocity" });
    slot(region(box(new DOMRect(0, 10, 64, 40)), "overview"), { kind: "overview" });
    const surface = mount(Surface, { target: document.body });
    flushSync();
    for (const f of frames.splice(0)) f(0);
    expect(document.querySelector("canvas")).toBe(null);
    expect(error).toHaveBeenCalledTimes(1);
    expect(String(error.mock.calls[0]![0])).toContain("WebGL2");
    unmount(surface);
  });

  it("one surface per section, the size of where the slots are. A section that fills everything is opaque. Only changed surfaces are drawn", () => {
    const { made, frame } = fakePage();
    // A box starting between pixels: the surface aligns its edges to pixels.
    const keys = region(box(new DOMRect(10.4, 20, 349, 32)), "pianoRollKeys");
    const meterHost = region(box(new DOMRect(480, 10, 120, 30)), "masterMeter");
    const bar = box(new DOMRect(500, 20, 64, 4), meterHost);
    slot(keys, { kind: "keyboard", size: "full", firstNote: 36, lastNote: 84 });
    slot(bar, { kind: "meter", source: "master", gap: 1 });
    const engine = new Engine();
    frame();

    expect(made.map((m) => m.alpha)).toEqual([false, true]);
    const [k, m] = made as [Made, Made];
    expect(k.canvas.parentElement).toBe(keys);
    expect(k.canvas.getAttribute("aria-hidden")).toBe("true");
    expect([k.canvas.width, k.canvas.height]).toEqual([349, 32]);
    expect(parseFloat(k.canvas.style.left)).toBeCloseTo(-0.4);
    expect(k.canvas.style.width).toBe("349px");
    // The meter surface covers only where the slots are, not the section box.
    expect(m.canvas.parentElement).toBe(meterHost);
    expect([m.canvas.width, m.canvas.height]).toEqual([64, 4]);
    expect([m.canvas.style.left, m.canvas.style.top]).toEqual(["20px", "10px"]);
    expect([k.calls.clear, m.calls.clear]).toEqual([1, 1]);

    // Keys: only the keyboard surface. The same picture is not drawn.
    engine.onEvent({ type: "note", note: 60, on: true, velocity: 90, tUs: 1 });
    frame();
    expect([k.calls.clear, m.calls.clear]).toEqual([2, 1]);
    engine.invalidate();
    frame();
    expect([k.calls.clear, m.calls.clear]).toEqual([2, 1]);
    expect(engine.stats).toEqual({ frames: 3, draws: 3 });
    engine.destroy();
    expect(document.querySelector("canvas")).toBe(null);
  });

  it("even with 16 tracks, one meter surface. The surface is cut inside the section box", () => {
    const { made, drawn, frame } = fakePage();
    const head = region(box(new DOMRect(0, 100, 200, 500)), "trackMeters");
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 16 }, (_, i) => i + 1));
    for (let i = 0; i < 16; i++) {
      slot(box(new DOMRect(12, 150 + 64 * i, 180, 9), head), { kind: "meter", source: { track: i + 1 }, gap: 1 });
    }
    frame();
    expect(made).toHaveLength(1);
    expect(contextsMade()).toBe(1);
    const c = made[0]!.canvas;
    // From the top meter to the bottom of the box (600).
    expect([c.width, c.height, c.style.top]).toEqual([180, 450, "50px"]);
    // 7 meters are visible (the background has 2 each on left and right), and a cut 8th (598–607, only on the left background).
    const grounds = drawn.at(-1)!.rects.filter((r) => r.slice(4).join() === f32(rgb("color.meter.ground")).join());
    expect(grounds).toHaveLength(15);
    expect(grounds.at(-1)!.slice(0, 4)).toEqual([0, 448, 180, 450]);
    engine.destroy();
  });

  it("a section that opens and closes reuses its context without making a new one", () => {
    const { made, frame } = fakePage();
    const engine = new Engine();
    slot(region(box(new DOMRect(0, 0, 300, 20)), "pianoRollKeys"), { kind: "keyboard", size: "full", firstNote: 36, lastNote: 84 });
    frame();
    for (let i = 0; i < 30; i++) {
      const dialog = box(new DOMRect(100, 100, 400, 300));
      const body = box(new DOMRect(100, 130, 400, 240), dialog);
      const meterBox = box(new DOMRect(110, 140, 120, 6), body);
      const keysBox = box(new DOMRect(110, 160, 200, 12), body);
      const r = glRegion(body, "settings");
      const a = slot(meterBox, { kind: "meter", source: "master", gap: 1 });
      const b = slot(keysBox, { kind: "keyboard", size: "slim", firstNote: 36, lastNote: 84 });
      frame();
      expect(dialog.querySelectorAll("canvas")).toHaveLength(1);
      a.destroy();
      b.destroy();
      r.destroy();
      dialog.remove();
      frame();
    }
    expect(made).toHaveLength(2);
    expect(contextsMade()).toBe(2);
    engine.destroy();
  });

  it("input meter: one surface for the keyboard and the velocity bar. The text area between draws nothing and is see-through. One key shows one surface", () => {
    const { made, drawn, frame } = fakePage();
    const meter = region(box(new DOMRect(0, 0, 1280, 52)), "inputMeter");
    const keys = box(new DOMRect(212.5, 10, 349, 32), meter);
    box(new DOMRect(580, 10, 120, 32), meter).textContent = "押さえている鍵";
    const bar = box(new DOMRect(760, 30, 64, 4), meter);
    slot(keys, { kind: "keyboard", size: "full", firstNote: 36, lastNote: 84 });
    slot(bar, { kind: "velocity" });
    const engine = new Engine();
    frame();

    expect(made.map((m) => m.alpha)).toEqual([true]);
    const c = made[0]!.canvas;
    expect(c.parentElement).toBe(meter);
    // From the top left of the keyboard to the right end of the bar.
    expect([c.width, c.height, c.style.top]).toEqual([611, 32, "10px"]);
    expect(parseFloat(c.style.left)).toBe(213);
    // Every rectangle is inside the two slots. None in between (x 349–547).
    const inSlot = (r: number[]) => (r[2]! <= 349 && r[3]! <= 32) || (r[0]! >= 547 && r[1]! >= 20 && r[3]! <= 24);
    expect(drawn.at(-1)!.rects.length).toBeGreaterThan(50);
    expect(drawn.at(-1)!.rects.every(inSlot)).toBe(true);
    expect(drawn.at(-1)!.rects.filter((r) => r[0]! >= 547).map((r) => r.slice(0, 4))).toEqual([[547, 20, 611, 24]]);

    engine.onEvent({ type: "note", note: 60, on: true, velocity: 127, tUs: 1 });
    frame();
    expect(engine.stats).toEqual({ frames: 2, draws: 2 });
    const filled = drawn.at(-1)!.rects.filter((r) => r[0]! >= 547);
    expect(filled.map((r) => r.slice(0, 4))).toEqual([
      [547, 20, 611, 24],
      [547, 20, 611, 24],
    ]);
    expect(filled[1]!.slice(4)).toEqual(f32(rgb("color.accent.ink")));
    engine.destroy();
  });

  it("mixer: one surface for any number of vertical meters. Values of returns A and B show. Scrolling sideways keeps one surface; only slot positions change", () => {
    const { made, drawn, frame } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    // A box that scrolls sideways (visible x 100–500). 12 strips every 64: 9 tracks, returns A and B, master.
    const strips = region(box(new DOMRect(100, 300, 400, 200)), "mixerMeters");
    const sources: MeterSource[] = [...Array.from({ length: 9 }, (_, i) => ({ track: i + 1 })), { ret: 0 }, { ret: 1 }, "master"];
    sources.forEach((source, i) => {
      const el = strips.appendChild(document.createElement("div"));
      el.getBoundingClientRect = () => new DOMRect(100 + 64 * i + 40 - strips.scrollLeft, 320, 9, 100);
      slot(el, { kind: "meter", source, gap: 1, vertical: true });
    });
    const engine = new Engine();
    engine.setTracks([1, 2, 3, 4, 5, 6, 7, 8, 9]);
    engine.onTelemetry({
      seq: 0,
      sentUs: 0,
      keys: new Uint32Array(4),
      lastVelocity: 0,
      sustain: 0,
      modulation: 0,
      running: true,
      masterClipped: false,
      pitchBend: 0,
      loadPermille: 0,
      masterPeak: [1, 1],
      position: null,
      returnPeaks: new Float32Array([0.5, 0, 0, 1.5]),
      trackPeaks: new Float32Array(18),
      mics: [],
      ...TELEMETRY_V5,
    });
    frame();

    expect(made).toHaveLength(1);
    const c = made[0]!.canvas;
    expect(c.parentElement).toBe(strips);
    // The first 6 are visible. The surface runs from the left of the 1st (140) to the right end of the box (500), since there are more slots to the right.
    expect([c.width, c.height, c.style.left, c.style.top]).toEqual([360, 100, "40px", "20px"]);
    const ground = f32(rgb("color.meter.ground")).join();
    const ok = f32(rgb("color.meter.ok")).join();
    const of = (color: string) => drawn.at(-1)!.rects.filter((r) => r.slice(4).join() === color).map((r) => r.slice(0, 4));
    expect(of(ground)).toHaveLength(12);
    expect(of(ground).slice(0, 2)).toEqual([
      [0, 0, 4, 100],
      [5, 0, 9, 100],
    ]);
    expect(of(ok)).toEqual([]);

    // Scroll to the right end (content 768, visible width 400).
    strips.scrollLeft = 368;
    strips.dispatchEvent(new Event("scroll"));
    frame();
    expect(made).toHaveLength(1);
    expect(strips.querySelectorAll("canvas")).toHaveLength(1);
    // Visible: from the rest of the 6th's right bar (x 100–101) to the master (up to 485). The surface is moved right by the scrolled amount so it does not flow with the content.
    expect([c.width, c.height, c.style.left, c.style.top]).toEqual([385, 100, "368px", "20px"]);
    expect(of(ground)[0]).toEqual([0, 0, 1, 100]);
    expect(of(ground)).toHaveLength(13);
    // Return A (10th): only the left at 0.5. From the bottom, in the ok color.
    const a = 64 * 9 + 40 - 368;
    const half = Math.round(100 * dbToLength(peakToDb(0.5)));
    expect(of(ok)).toEqual([
      [a, 100 - half, a + 4, 100],
      [a + 64 + 5, 30, a + 64 + 9, 100],
      [a + 128, 30, a + 132, 100],
      [a + 133, 30, a + 137, 100],
    ]);
    // Return B (11th): the right went over 0 dB. A 2px meter.clip at the top end.
    expect(of(f32(rgb("color.meter.clip")).join())).toEqual([[a + 64 + 5, 0, a + 64 + 9, 2]]);
    engine.destroy();
  });

  it("mixer, always: the WebGL surface sits outside the page, and the left and right copies are shown one per frame. Still one context", async () => {
    const { made, drawn, frame, copied } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    const asked: number[][] = [];
    vi.stubGlobal("createImageBitmap", (_c: HTMLCanvasElement, x: number, y: number, w: number, h: number) => {
      asked.push([x, y, w, h]);
      return Promise.resolve({ close() {} });
    });
    // 15 strips every 64 (12 tracks, returns A and B, master). All visible.
    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    const sources: MeterSource[] = [...Array.from({ length: 12 }, (_, i) => ({ track: i + 1 })), { ret: 0 }, { ret: 1 }, "master"];
    sources.forEach((source, i) => {
      const el = strips.appendChild(document.createElement("div"));
      el.getBoundingClientRect = () => new DOMRect(64 * i + 40, 320, 9, 100);
      slot(el, { kind: "meter", source, gap: 1, vertical: true });
    });
    const engine = new Engine();
    const tracks = (n: number) => Array.from({ length: n }, (_, i) => i + 1);
    const levels = (peak: number) =>
      engine.onTelemetry({
        seq: 0,
        sentUs: 0,
        keys: new Uint32Array(4),
        lastVelocity: 0,
        sustain: 0,
        modulation: 0,
        running: true,
        masterClipped: false,
        pitchBend: 0,
        loadPermille: 0,
        masterPeak: [peak, peak],
        position: null,
        returnPeaks: new Float32Array(4),
        trackPeaks: new Float32Array(24).fill(peak),
        mics: [],
        ...TELEMETRY_V5,
      });
    engine.setTracks(tracks(12));
    frame();

    expect(made).toHaveLength(1);
    expect(contextsMade()).toBe(1);
    const gl = made[0]!.canvas;
    expect(gl.parentElement).toBeNull();
    const tiles = [...strips.querySelectorAll("canvas")];
    expect(tiles).toHaveLength(2);
    // Left is the 1st–7th (40 to 393), right is the 8th–15th (488 to 945). The gap between goes in neither surface.
    expect(tiles.map((c) => [c.style.left, c.style.top, c.style.width, c.style.height])).toEqual([
      ["40px", "20px", "393px", "100px"],
      ["488px", "20px", "457px", "100px"],
    ]);
    // The WebGL surface is the size of the larger copy. The first frame draws both.
    expect([gl.width, gl.height]).toEqual([457, 100]);
    expect(drawn.map((d) => [d.width, d.height])).toEqual([
      [393, 100],
      [457, 100],
    ]);
    expect(asked).toEqual([
      [0, 0, 393, 100],
      [0, 0, 457, 100],
    ]);
    await Promise.resolve();
    expect(copied).toEqual(tiles);

    // A value changed: one per frame. Left, then right on the next frame, then no draws.
    levels(0.5);
    frame();
    expect(drawn.slice(2).map((d) => d.width)).toEqual([393]);
    frame();
    expect(drawn.slice(2).map((d) => d.width)).toEqual([393, 457]);
    frame();
    frame();
    expect(drawn).toHaveLength(4);
    // The next also starts from the left.
    levels(0.8);
    frame();
    frame();
    expect(drawn.slice(4).map((d) => d.width)).toEqual([393, 457]);

    // The mixer's own box scrolls: the copies move with its content, and only what changed is drawn (the levels, in turn).
    strips.dispatchEvent(new Event("scroll"));
    levels(0.95);
    frame();
    expect(drawn.slice(6).map((d) => d.width)).toEqual([393]);
    frame();
    expect(drawn.slice(6).map((d) => d.width)).toEqual([393, 457]);
    // A new size draws both in the same frame.
    window.dispatchEvent(new Event("resize"));
    levels(1.2);
    frame();
    expect(drawn.slice(8).map((d) => d.width)).toEqual([393, 457]);

    // Even with tracks down to 10, it stays split (always 30 Hz, user).
    engine.setTracks(tracks(10));
    frame();
    expect([...strips.querySelectorAll("canvas")]).toEqual(tiles);
    expect(made).toHaveLength(1);
    engine.destroy();
    expect(strips.querySelectorAll("canvas")).toHaveLength(0);
  });

  it("mixer in halves: the copies sit in the scrolling content, so a scroll draws again only a half a strip came into or left, in the same frame; the halves are made again after the scroll", () => {
    const { drawn, frame } = fakePage();
    let now = 1000;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.stubGlobal("createImageBitmap", () => Promise.resolve({ close() {} }));
    // A box that scrolls sideways (visible x 0 to 980): 20 meters every 64 in its content, at content x 40, 104, and so on.
    const strips = region(box(new DOMRect(0, 300, 980, 200)), "mixerMeters");
    let left = 0;
    Object.defineProperty(strips, "scrollLeft", { configurable: true, get: () => left });
    for (let i = 0; i < 20; i++) {
      const el = strips.appendChild(document.createElement("div"));
      el.getBoundingClientRect = () => new DOMRect(64 * i + 40 - left, 320, 9, 100);
      slot(el, { kind: "meter", source: { track: i + 1 }, gap: 1, vertical: true });
    }
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 20 }, (_, i) => i + 1));
    frame();
    const tiles = [...strips.querySelectorAll("canvas")];
    const placed = () => tiles.map((c) => [c.style.left, c.style.width]);
    // Shown: the 1st to the 15th; the halves meet at the view's middle (content 510): the 1st to 8th and the 9th to 15th.
    expect(placed()).toEqual([
      ["40px", "457px"],
      ["552px", "393px"],
    ]);
    expect(drawn.map((d) => d.width)).toEqual([457, 393]);
    const scroll = (to: number) => {
      left = to;
      strips.dispatchEvent(new Event("scroll"));
      frame();
    };
    // 10 px: nothing comes in or goes, so nothing is drawn again or moved (the copies went with the content).
    scroll(10);
    expect(drawn).toHaveLength(2);
    // 30 px: the 16th comes in at the right: only the right half, in the same frame.
    scroll(30);
    expect(drawn.slice(2).map((d) => d.width)).toEqual([457]);
    expect(placed()).toEqual([
      ["40px", "457px"],
      ["552px", "457px"],
    ]);
    // 60 px: the 1st has gone at the left: only the left half.
    scroll(60);
    expect(drawn.slice(3).map((d) => d.width)).toEqual([393]);
    // 100 px: the 17th comes in; the view's middle has moved 80 from where the halves meet, under a quarter of the view: they stay.
    scroll(100);
    expect(drawn.slice(4).map((d) => d.width)).toEqual([521]);
    expect(placed()).toEqual([
      ["104px", "393px"],
      ["552px", "521px"],
    ]);
    // Within 100 ms of the scroll the halves stay (the steps of a wheel are one scroll).
    now += 50;
    engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, 20)));
    frame();
    expect(drawn).toHaveLength(5);
    // The scroll has stopped: the next frame that draws makes the halves again at the view's middle (content 590), both at once.
    now += 100;
    engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, 20)));
    frame();
    expect(drawn.slice(5).map((d) => d.width)).toEqual([457, 457]);
    expect(placed()).toEqual([
      ["104px", "457px"],
      ["616px", "457px"],
    ]);
    engine.destroy();
  });

  it("mixer in halves: a paint slot is called in the frames that build its half, not the other's (the finishing meters' numbers wait for them)", () => {
    const { drawn, frame } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    vi.stubGlobal("createImageBitmap", () => Promise.resolve({ close() {} }));
    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    const sources: MeterSource[] = [...Array.from({ length: 12 }, (_, i) => ({ track: i + 1 })), { ret: 0 }, { ret: 1 }, "master"];
    sources.forEach((source, i) => slot(box(new DOMRect(64 * i + 40, 320, 9, 100), strips), { kind: "meter", source, gap: 1, vertical: true }));
    // Right of the master, as 「仕上げのメーター」.
    const painted: number[] = [];
    slot(box(new DOMRect(950, 320, 40, 100), strips), { kind: "paint", paint: () => void painted.push(drawn.length) });
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 12 }, (_, i) => i + 1));
    const levels = (peak: number) =>
      engine.onTelemetry({
        seq: 0,
        sentUs: 0,
        keys: new Uint32Array(4),
        lastVelocity: 0,
        sustain: 0,
        modulation: 0,
        running: true,
        masterClipped: false,
        pitchBend: 0,
        loadPermille: 0,
        masterPeak: [peak, peak],
        position: null,
        returnPeaks: new Float32Array(4),
        trackPeaks: new Float32Array(24).fill(peak),
        mics: [],
        ...TELEMETRY_V5,
      });
    frame();
    // The first frame builds both halves: the left (the 1st–8th, 457 wide), then the right (438).
    expect(drawn.map((d) => d.width)).toEqual([457, 438]);
    expect(painted).toEqual([1]);
    levels(0.5);
    frame();
    expect(drawn.slice(2).map((d) => d.width)).toEqual([457]);
    expect(painted).toEqual([1]);
    frame();
    expect(drawn.slice(2).map((d) => d.width)).toEqual([457, 438]);
    expect(painted).toEqual([1, 3]);
    engine.destroy();
  });

  /**
   * The mixer with the master pinned at the right. The region box (x 0–1000) scrolls only up and down. In it the strips box
   * (x 0–660, data-gl-clip) scrolls sideways: 12 meters every 64 in its content. Right of it, the pinned part: the master's
   * meter (x 760) and a paint slot (as 「仕上げのメーター」).
   */
  function pinnedMixer() {
    let top = 0;
    let left = 0;
    const view = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    Object.defineProperty(view, "scrollTop", { configurable: true, get: () => top });
    const strips = view.appendChild(document.createElement("div"));
    strips.setAttribute("data-gl-clip", "");
    strips.getBoundingClientRect = () => new DOMRect(0, 300 - top, 660, 232);
    Object.defineProperty(strips, "scrollLeft", { configurable: true, get: () => left });
    for (let i = 0; i < 12; i++) {
      const el = strips.appendChild(document.createElement("div"));
      el.getBoundingClientRect = () => new DOMRect(64 * i + 40 - left, 320 - top, 9, 100);
      slot(el, { kind: "meter", source: { track: i + 1 }, gap: 1, vertical: true });
    }
    const pinned = view.appendChild(document.createElement("div"));
    const master = pinned.appendChild(document.createElement("div"));
    master.getBoundingClientRect = () => new DOMRect(760, 320 - top, 9, 100);
    slot(master, { kind: "meter", source: "master", gap: 1, vertical: true });
    const finish = pinned.appendChild(document.createElement("div"));
    finish.getBoundingClientRect = () => new DOMRect(800, 320 - top, 190, 100);
    slot(finish, { kind: "paint", paint: () => {} });
    return {
      view,
      strips,
      scrollSideways: (to: number) => {
        left = to;
        strips.dispatchEvent(new Event("scroll"));
      },
      scrollUp: (to: number) => {
        top = to;
        view.dispatchEvent(new Event("scroll"));
      },
    };
  }

  it("mixer with the master pinned at the right: the copies of the strips sit in the strips box (data-gl-clip) and the copy of the pinned part in the region box, so a sideways scroll draws again only a copy a strip came into or left, in the same frame, and an up-and-down scroll draws nothing. No copy is made while it scrolls", () => {
    const { made, drawn, frame } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    vi.stubGlobal("createImageBitmap", () => Promise.resolve({ close() {} }));
    const { view, strips, scrollSideways, scrollUp } = pinnedMixer();
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 12 }, (_, i) => i + 1));
    frame();

    expect(made).toHaveLength(1);
    expect(contextsMade()).toBe(1);
    // Two parts, each with a copy in the strips box and one in the region box (the left part has nothing pinned).
    const inStrips = [...strips.querySelectorAll(":scope > canvas")] as HTMLCanvasElement[];
    const inView = [...view.querySelectorAll(":scope > canvas")] as HTMLCanvasElement[];
    expect([inStrips.length, inView.length]).toEqual([2, 2]);
    expect(strips.style.position).toBe("relative");
    const tiles = [inStrips[0]!, inStrips[1]!, inView[1]!];
    const placed = () => tiles.map((c) => [c.style.left, c.style.top, c.style.width]);
    // Shown: the 1st to the 10th (the 11th, at 680, is right of the strips box), the master and the paint slot. The halves meet
    // at the middle (515): left, the 1st–8th (40 to 497); right, the 9th and the 10th (552 to 625) in the strips box and the
    // pinned part (760 to 990) in the region box, both with the same top and bottom.
    expect(placed()).toEqual([
      ["40px", "20px", "457px"],
      ["552px", "20px", "73px"],
      ["760px", "20px", "230px"],
    ]);
    expect(inView[0]!.style.width).toBe("0px");
    expect(drawn.map((d) => d.width)).toEqual([457, 230, 73]);
    const getContext = vi.mocked(HTMLCanvasElement.prototype.getContext);
    const contexts = getContext.mock.calls.length;

    // 10 px sideways: nothing comes in or goes, so nothing is drawn or placed again (the copies went with the content).
    scrollSideways(10);
    frame();
    expect(drawn).toHaveLength(3);
    expect(placed()).toEqual([
      ["40px", "20px", "457px"],
      ["552px", "20px", "73px"],
      ["760px", "20px", "230px"],
    ]);

    // 25 px: the 11th (655 to 664) comes in at the right of the strips box: only the strips' right copy, in the same frame.
    // It is drawn whole; the strips box clips it at its edge (660), so none is drawn over the master.
    scrollSideways(25);
    frame();
    expect(drawn.slice(3).map((d) => d.width)).toEqual([137]);
    expect(placed()).toEqual([
      ["40px", "20px", "457px"],
      ["552px", "20px", "137px"],
      ["760px", "20px", "230px"],
    ]);
    const right = drawn[3]!.rects.map((r) => [r[0]!, r[2]!]);
    expect(right.some(([x0, x1]) => x0 === 133 && x1 === 137)).toBe(true);
    expect(right.every(([, x1]) => x1! <= 137)).toBe(true);

    // The region box scrolls 16 up and down: every copy went with the content; nothing comes in or goes, nothing is drawn.
    scrollUp(16);
    frame();
    expect(drawn).toHaveLength(4);
    expect(placed()).toEqual([
      ["40px", "20px", "457px"],
      ["552px", "20px", "137px"],
      ["760px", "20px", "230px"],
    ]);
    expect(getContext.mock.calls.length).toBe(contexts);
    expect(made).toHaveLength(1);
    engine.destroy();
    expect(view.querySelectorAll("canvas")).toHaveLength(0);
  });

  it("mixer with the master pinned at the right: a change of the levels draws the copies of one part a frame, the right part's two in the same frame", () => {
    const { drawn, frame } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    vi.stubGlobal("createImageBitmap", () => Promise.resolve({ close() {} }));
    pinnedMixer();
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 12 }, (_, i) => i + 1));
    const levels = (track: number, master: number) =>
      engine.onTelemetry({
        seq: 0,
        sentUs: 0,
        keys: new Uint32Array(4),
        lastVelocity: 0,
        sustain: 0,
        modulation: 0,
        running: true,
        masterClipped: false,
        pitchBend: 0,
        loadPermille: 0,
        masterPeak: [master, master],
        position: null,
        returnPeaks: new Float32Array(4),
        trackPeaks: new Float32Array(24).fill(track),
        mics: [],
        ...TELEMETRY_V5,
      });
    levels(0, 0);
    frame();
    expect(drawn.map((d) => d.width)).toEqual([457, 230, 73]);
    levels(0.5, 0.5);
    frame();
    expect(drawn.slice(3).map((d) => d.width)).toEqual([457]);
    frame();
    expect(drawn.slice(3).map((d) => d.width)).toEqual([457, 230, 73]);
    frame();
    expect(drawn).toHaveLength(6);
    // Only the master: only the pinned copy, though the left part's turn came first.
    levels(0.5, 0.9);
    frame();
    expect(drawn.slice(6).map((d) => d.width)).toEqual([230]);
    engine.destroy();
  });

  it("mixer with the master pinned at the right: the copies of a part are drawn side by side in the WebGL canvas and only then copied from it, so the page reads the canvas once a part", () => {
    const { made, frame } = fakePage();
    vi.spyOn(performance, "now").mockReturnValue(1000);
    const copy = vi.fn((..._: unknown[]) => Promise.resolve({ close() {} }));
    vi.stubGlobal("createImageBitmap", copy);
    pinnedMixer();
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 12 }, (_, i) => i + 1));
    frame();

    const draw = vi.mocked(Renderer.prototype.draw);
    // Width and left of each picture: the left part (the 1st–8th), then the right part: the pinned part, the 9th and the 10th beside it.
    expect(draw.mock.calls.map((c) => [c[1], c[4] ?? 0])).toEqual([
      [457, 0],
      [230, 0],
      [73, 230],
    ]);
    expect(copy.mock.calls.map((c) => c.slice(1))).toEqual([
      [0, 0, 457, 100],
      [0, 0, 230, 100],
      [230, 0, 73, 100],
    ]);
    const [, pinned, strips] = draw.mock.invocationCallOrder;
    const [, first, second] = copy.mock.invocationCallOrder;
    expect(pinned! < strips! && strips! < first! && first! < second!).toBe(true);
    // As wide as the widest part: 457, against 230 + 73.
    expect([made[0]!.canvas.width, made[0]!.canvas.height]).toEqual([457, 100]);
    engine.destroy();
  });

  it("a scroll of a box inside the mixer's box (the strips left of the pinned master) shows the mixer surface, not the master surface", () => {
    const { made, frame } = fakePage();
    const now = vi.spyOn(performance, "now").mockReturnValue(1000);
    const bar = region(box(new DOMRect(0, 0, 1000, 48)), "masterMeter");
    slot(box(new DOMRect(820, 32, 100, 12), bar), { kind: "meter", source: "master", gap: 1 });
    const view = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    const strips = box(new DOMRect(0, 300, 660, 200), view);
    strips.setAttribute("data-gl-clip", "");
    const meter = box(new DOMRect(40, 320, 9, 100), strips);
    slot(meter, { kind: "meter", source: { track: 1 }, gap: 1, vertical: true });
    const engine = new Engine();
    engine.setTracks([1]);
    const telemetry = (track: number) => ({
      seq: 0,
      sentUs: 0,
      keys: new Uint32Array(4),
      lastVelocity: 0,
      sustain: 0,
      modulation: 0,
      running: true,
      masterClipped: false,
      pitchBend: 0,
      loadPermille: 0,
      masterPeak: [0.5, 0.5] as [number, number],
      position: null,
      returnPeaks: new Float32Array(4),
      trackPeaks: new Float32Array([track, track]),
      mics: [],
      ...TELEMETRY_V5,
    });
    engine.onTelemetry(telemetry(0.1));
    frame();
    const m = made.find((c) => c.canvas.parentElement === bar)!;
    const x = made.find((c) => c.canvas.parentElement === view)!;
    expect([m.calls.clear, x.calls.clear]).toEqual([1, 1]);
    // Only tracks changed: the mixer surface shows, so the master surface too.
    now.mockReturnValue(1040);
    engine.onTelemetry(telemetry(0.4));
    frame();
    expect([m.calls.clear, x.calls.clear]).toEqual([2, 2]);
    // The strips scrolled (the page paints the mixer's box anyway): the mixer surface shows, the master surface does not.
    now.mockReturnValue(1080);
    meter.getBoundingClientRect = () => new DOMRect(16, 320, 9, 100);
    engine.onTelemetry(telemetry(0.6));
    strips.dispatchEvent(new Event("scroll"));
    frame();
    expect([m.calls.clear, x.calls.clear]).toEqual([2, 3]);
    engine.destroy();
  });

  it("where copies cannot be made (no createImageBitmap), one WebGL surface, drawn once per 33 ms", () => {
    const { made, drawn, frame } = fakePage();
    const now = vi.spyOn(performance, "now").mockReturnValue(1000);
    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    const el = strips.appendChild(document.createElement("div"));
    el.getBoundingClientRect = () => new DOMRect(40, 320, 9, 100);
    slot(el, { kind: "meter", source: { track: 1 }, gap: 1, vertical: true });
    const engine = new Engine();
    engine.setTracks(Array.from({ length: 12 }, (_, i) => i + 1));
    frame();
    expect([...strips.querySelectorAll("canvas")]).toEqual([made[0]!.canvas]);
    expect(drawn).toHaveLength(1);
    const levels = (peak: number) =>
      engine.onTelemetry({
        seq: 0,
        sentUs: 0,
        keys: new Uint32Array(4),
        lastVelocity: 0,
        sustain: 0,
        modulation: 0,
        running: true,
        masterClipped: false,
        pitchBend: 0,
        loadPermille: 0,
        masterPeak: [0, 0],
        position: null,
        returnPeaks: new Float32Array(4),
        trackPeaks: new Float32Array(24).fill(peak),
        mics: [],
        ...TELEMETRY_V5,
      });
    now.mockReturnValue(1016);
    levels(0.5);
    frame();
    expect(drawn).toHaveLength(1);
    now.mockReturnValue(1033);
    frame();
    expect(drawn).toHaveLength(2);
    engine.destroy();
  });

  it("top band: the master surface covers up to the number box (cover). A frame that shows the mixer meters also shows the master surface, even unchanged", () => {
    const { made, frame } = fakePage();
    const now = vi.spyOn(performance, "now").mockReturnValue(1000);
    const bar = region(box(new DOMRect(0, 0, 1000, 48)), "masterMeter");
    slot(box(new DOMRect(300, 10, 80, 30), bar), { kind: "cover" });
    slot(box(new DOMRect(820, 6, 100, 38), bar), { kind: "cover" });
    slot(box(new DOMRect(820, 32, 100, 12), bar), { kind: "meter", source: "master", gap: 1 });
    const engine = new Engine();
    engine.setTracks([1]);
    const telemetry = (track: number) => ({
      seq: 0,
      sentUs: 0,
      keys: new Uint32Array(4),
      lastVelocity: 0,
      sustain: 0,
      modulation: 0,
      running: true,
      masterClipped: false,
      pitchBend: 0,
      loadPermille: 0,
      masterPeak: [0.5, 0.5] as [number, number],
      position: null,
      returnPeaks: new Float32Array(4),
      trackPeaks: new Float32Array([track, track]),
      mics: [],
      ...TELEMETRY_V5,
    });
    engine.onTelemetry(telemetry(0.1));
    frame();
    const m = made[0]!;
    expect([m.canvas.width, m.canvas.height, m.canvas.style.left, m.canvas.style.top]).toEqual([620, 38, "300px", "6px"]);
    expect(m.calls.clear).toBe(1);

    // Without the mixer: if the master is the same, it is not shown.
    engine.onTelemetry(telemetry(0.2));
    frame();
    expect(m.calls.clear).toBe(1);

    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    const meter = box(new DOMRect(40, 320, 9, 100), strips);
    slot(meter, { kind: "meter", source: { track: 1 }, gap: 1, vertical: true });
    frame();
    const x = made[1]!;
    expect([m.calls.clear, x.calls.clear]).toEqual([2, 1]);
    // Only tracks changed: the mixer surface shows, so the master surface too (the mixer is 30 Hz, so 33 ms later).
    now.mockReturnValue(1040);
    engine.onTelemetry(telemetry(0.4));
    frame();
    expect([m.calls.clear, x.calls.clear]).toEqual([3, 2]);
    // Nothing changed: neither is shown.
    now.mockReturnValue(1080);
    engine.onTelemetry(telemetry(0.4));
    frame();
    expect([m.calls.clear, x.calls.clear]).toEqual([3, 2]);
    // The mixer's own box scrolled (the page paints all of it anyway): its surface shows, the master surface does not.
    now.mockReturnValue(1120);
    meter.getBoundingClientRect = () => new DOMRect(16, 320, 9, 100);
    engine.onTelemetry(telemetry(0.6));
    strips.dispatchEvent(new Event("scroll"));
    frame();
    expect([m.calls.clear, x.calls.clear]).toEqual([3, 3]);
    engine.destroy();
  });

  it("a cover box between two pixels: the surface takes every pixel it touches (text there is repainted from the pixel above), a drawn slot is rounded", () => {
    const { made, frame } = fakePage();
    // The real top band: a band of 47 px under its line, the boxes centred at y 29.5 (the master's dB number starts there).
    const bar = region(box(new DOMRect(0, 24, 1000, 48)), "masterMeter");
    slot(box(new DOMRect(300.2, 29.5, 80, 36), bar), { kind: "cover" });
    slot(box(new DOMRect(820, 49.5, 100, 12), bar), { kind: "meter", source: "master", gap: 1 });
    const engine = new Engine();
    frame();
    const m = made[0]!;
    expect([m.canvas.style.left, m.canvas.style.top, m.canvas.width, m.canvas.height]).toEqual(["300px", "5px", 620, 37]);
    engine.destroy();
  });

  it("top band: the bars of the master's sound (E7) are a slot of the master surface inside its cover box. No new surface and no bigger one; drawn when the bands change, not when they stay", () => {
    const { made, drawn, frame } = fakePage();
    const bar = region(box(new DOMRect(0, 0, 1000, 48)), "masterMeter");
    slot(box(new DOMRect(300, 10, 80, 30), bar), { kind: "cover" });
    const master = box(new DOMRect(720, 6, 200, 38), bar);
    slot(master, { kind: "cover" });
    slot(box(new DOMRect(720, 6, 96, 38), master), { kind: "spectrum" });
    slot(box(new DOMRect(824, 32, 96, 12), master), { kind: "meter", source: "master", gap: 1 });
    const engine = new Engine();
    const telemetry = (spectrum: number[]) => ({
      seq: 0,
      sentUs: 0,
      keys: new Uint32Array(4),
      lastVelocity: 0,
      sustain: 0,
      modulation: 0,
      running: true,
      masterClipped: false,
      pitchBend: 0,
      loadPermille: 0,
      masterPeak: [0.5, 0.5] as [number, number],
      position: null,
      returnPeaks: new Float32Array(4),
      trackPeaks: new Float32Array(0),
      mics: [],
      ...TELEMETRY_V5,
      spectrum: Uint8Array.from({ length: 24 }, (_, i) => spectrum[i] ?? 0),
    });
    engine.onTelemetry(telemetry([255]));
    frame();
    expect(made).toHaveLength(1);
    const m = made[0]!;
    // From the number box to the master's right edge, as without the bars.
    expect([m.canvas.width, m.canvas.height, m.canvas.style.left, m.canvas.style.top]).toEqual([620, 38, "300px", "6px"]);
    const track1 = f32(rgb("color.track.1")).join();
    // The lowest band full (96 / 24 = 4 px wide, its last pixel left as ground), from the box's top (y 0 of the surface) down.
    expect(drawn.at(-1)!.rects.filter((r) => r.slice(4).join() === track1).map((r) => r.slice(0, 4))).toEqual([[420, 0, 423, 38]]);
    expect(m.calls.clear).toBe(1);

    // The same bands and the same master: nothing is drawn.
    engine.onTelemetry(telemetry([255]));
    frame();
    expect(m.calls.clear).toBe(1);
    // Only a band changed: the surface is drawn again.
    engine.onTelemetry(telemetry([255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128]));
    frame();
    expect(m.calls.clear).toBe(2);
    const track5 = f32(rgb("color.track.5")).join();
    expect(drawn.at(-1)!.rects.filter((r) => r.slice(4).join() === track5).map((r) => r.slice(0, 4))).toEqual([[512, 19, 515, 38]]);
    expect(made).toHaveLength(1);
    engine.destroy();
  });

  it("slots inside a box that scrolls its content (data-gl-clip) draw only what that box shows. The surface too goes only that far (the arrange track rows)", () => {
    const { made, drawn, frame } = fakePage();
    // Section box (y 100–400). The top 50 is a band that does not scroll; below it (y 150–400) is the scrolling box.
    const wrap = region(box(new DOMRect(0, 100, 300, 300)), "arrangeLanes");
    slot(box(new DOMRect(0, 100, 300, 50), wrap), { kind: "rects", rects: [{ x: 10, y: 10, w: 20, h: 20, color: "color.rec" }] });
    const view = box(new DOMRect(0, 150, 300, 250), wrap);
    view.setAttribute("data-gl-clip", "");
    // The content is 1000 tall, scrolled up by 120 (from y 30). Rectangles at content y 0, 100, 200, 900.
    const rows = box(new DOMRect(0, 30, 300, 1000), view);
    slot(rows, { kind: "rects", rects: [0, 100, 200, 900].map((y) => ({ x: 0, y, w: 50, h: 40, color: "color.accent.ink" as const })) });
    const engine = new Engine();
    frame();

    const c = made[0]!.canvas;
    expect(c.parentElement).toBe(wrap);
    // The surface fills the section box (from the top band to the bottom of the scrolling box). Content sticking out above the scrolling box does not grow it.
    expect([c.width, c.height, c.style.top]).toEqual([300, 300, "0px"]);
    const accent = f32(rgb("color.accent.ink")).join();
    const got = drawn.at(-1)!.rects.filter((r) => r.slice(4).join() === accent).map((r) => r.slice(0, 4));
    // Window y 30 (hidden), 130–170 (cut at the scrolling box top 150), 230–270, 930 (below the box). The surface's top left is y 100.
    expect(got).toEqual([
      [0, 50, 50, 70],
      [0, 130, 50, 170],
    ]);
    engine.destroy();
  });

  it("number of sections: at most 11 for any window height and band mix (the drawn EQ in the params panel). Walking through every mix makes 11 contexts", () => {
    const { made, frame } = fakePage();
    const engine = new Engine();
    // Always there. The input meter has one box, full or slim.
    const always: RegionName[] = ["inputMeter", "masterMeter"];
    // The arrange is either track rows (tall window, or no lower band) or the shrunk form (overview).
    const arrange: Record<"rows" | "overview", RegionName[]> = {
      rows: ["trackMeters", "arrangeLanes", "recordingClip"],
      overview: ["overview"],
    };
    const pianoRoll: RegionName[] = ["pianoRoll", "pianoRollKeys", "pianoRollLive"];
    let most = 0;
    let mostAt = "";
    for (const form of ["rows", "overview"] as const) {
      for (const pr of [false, true]) {
        for (const mixer of [false, true]) {
          for (const settings of [false, true]) {
            for (const eq of [false, true]) {
              const names = [
                ...always,
                ...arrange[form],
                ...(pr ? pianoRoll : []),
                ...(mixer ? (["mixerMeters"] as const) : []),
                ...(settings ? (["settings"] as const) : []),
                ...(eq ? (["eqGraph"] as const) : []),
              ];
              const open = names.map((name, i) => glRegion(box(new DOMRect(0, 10 * i, 100, 8)), name));
              frame();
              const count = document.querySelectorAll("canvas").length;
              expect(count).toBe(names.length);
              if (count > most) [most, mostAt] = [count, `${form} pianoRoll=${pr} mixer=${mixer} settings=${settings} eq=${eq}`];
              for (const r of open) r.destroy();
              frame();
              expect(document.querySelectorAll("canvas")).toHaveLength(0);
            }
          }
        }
      }
    }
    expect(most).toBe(11);
    expect(mostAt).toBe("rows pianoRoll=true mixer=true settings=true eq=true");
    expect(made).toHaveLength(11);
    expect(contextsMade()).toBe(11);
    expect(CONTEXT_BUDGET - most).toBe(1);
    engine.destroy();
  });

  it("contexts are made when the section box comes, and kept while the box exists even with no slots (not made at the moment of a key or a drag)", () => {
    const { made, drawn, frame } = fakePage();
    const engine = new Engine();
    const host = box(new DOMRect(0, 0, 400, 200));
    const r = glRegion(host, "pianoRollLive");
    frame();
    expect(made).toHaveLength(1);
    const canvas = made[0]!.canvas;
    expect(canvas.parentElement).toBe(host);
    expect([canvas.width, canvas.height]).toEqual([0, 0]);
    expect(drawn).toHaveLength(0);

    for (let i = 0; i < 3; i++) {
      const s = glSlot(box(new DOMRect(10, 20, 30, 8), host), { kind: "rects", rects: [{ x: 0, y: 0, w: 30, h: 8, color: "color.rec" }] });
      frame();
      expect([canvas.width, canvas.height]).toEqual([30, 8]);
      expect(drawn.at(-1)!.width).toBe(30);
      s.destroy();
      frame();
      expect(canvas.parentElement).toBe(host);
      expect([canvas.width, canvas.height]).toEqual([0, 0]);
    }
    expect(made).toHaveLength(1);
    expect(contextsMade()).toBe(1);

    // When the box goes, the context returns to the pool and the next section uses it.
    r.destroy();
    host.remove();
    frame();
    expect(canvas.parentElement).toBe(null);
    const next = box(new DOMRect(0, 0, 100, 10));
    actions.push(glRegion(next, "recordingClip"));
    frame();
    expect(canvas.parentElement).toBe(next);
    expect(contextsMade()).toBe(1);
    engine.destroy();
  });

  it("with spareAtStart, the frame that opens the first sections makes one context more, and the next section that opens takes it (the mixer's first open makes none)", () => {
    const { made, frame } = fakePage();
    const engine = new Engine();
    engine.spareAtStart = true;
    frame();
    expect(contextsMade()).toBe(0);
    slot(region(box(new DOMRect(0, 0, 400, 40)), "masterMeter"), { kind: "meter", source: "master", gap: 1 });
    frame();
    expect(contextsMade()).toBe(2);
    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    slot(box(new DOMRect(40, 320, 9, 100), strips), { kind: "meter", source: { track: 1 }, gap: 1, vertical: true });
    frame();
    expect(contextsMade()).toBe(2);
    expect(made[1]!.canvas.parentElement).toBe(strips);
    // Once only: the next section makes its own.
    slot(region(box(new DOMRect(0, 600, 400, 40)), "inputMeter"), { kind: "velocity" });
    frame();
    expect(contextsMade()).toBe(3);
    engine.destroy();
  });

  it("with spareAtStart and the mixer open at start-up, no context more", () => {
    const { frame } = fakePage();
    const engine = new Engine();
    engine.spareAtStart = true;
    slot(region(box(new DOMRect(0, 0, 400, 40)), "masterMeter"), { kind: "meter", source: "master", gap: 1 });
    const strips = region(box(new DOMRect(0, 300, 1000, 200)), "mixerMeters");
    slot(box(new DOMRect(40, 320, 9, 100), strips), { kind: "meter", source: { track: 1 }, gap: 1, vertical: true });
    frame();
    expect(contextsMade()).toBe(2);
    engine.destroy();
  });

  it("making a context over the budget fails in development and tests", () => {
    const { frame } = fakePage();
    const engine = new Engine();
    for (let i = 0; i <= CONTEXT_BUDGET; i++) {
      slot(region(box(new DOMRect(0, 10 * i, 100, 8)), "masterMeter"), { kind: "meter", source: "master", gap: 1 });
    }
    expect(frame).toThrow(/budget of 12/);
    expect(contextsMade()).toBe(CONTEXT_BUDGET);
    engine.destroy();
  });

  it("a slot outside its section fails in development and tests", () => {
    const { frame } = fakePage();
    const engine = new Engine();
    slot(box(new DOMRect(0, 0, 64, 4)), { kind: "velocity" });
    expect(frame).toThrow(/not inside any glRegion/);
    engine.destroy();
  });

  it("order of rectangles: CSS px become pixels. Later slots are on top", () => {
    const { drawn, frame } = fakePage();
    vi.stubGlobal("devicePixelRatio", 1.5);
    const lanes = region(box(new DOMRect(100, 100, 400, 200)), "arrangeLanes");
    const clip = box(new DOMRect(120, 110, 100, 40), lanes);
    const grid = { kind: "arrangeGrid", barPx: 1000, firstBarX: 0 } as const;
    slot(clip, {
      kind: "rects",
      rects: [
        { x: 0, y: 0, w: 100, h: 40, color: "color.track.1" },
        { x: 10.2, y: 3, w: 5, h: 2, color: "color.gray.0" },
      ],
    });
    // Even when marked first, they are drawn in page order.
    slot(lanes, grid);
    const engine = new Engine();
    frame();
    const rects = drawn.at(-1)!.rects;
    // The bar line (x = 0) first, the clip after. The clip box starts at (180, 165).
    expect(rects.map((r) => r.slice(0, 4))).toEqual([
      [0, 0, 2, 300],
      [30, 15, 180, 75],
      [45, 20, 53, 23],
    ]);
    expect(rects[1]!.slice(4)).toEqual(f32(rgb("color.track.1")));
    engine.destroy();
  });

  it("everyGlFrame: called at the start of the frame; slots changed there are drawn in the same frame. Frames go on until it stops", () => {
    const { drawn, frame } = fakePage();
    const engine = new Engine();
    const host = region(box(new DOMRect(0, 0, 100, 20)), "recordingClip");
    const a = glSlot(host, { kind: "rects", rects: [] });
    actions.push(a);
    frame();
    let calls = 0;
    const stop = everyGlFrame(() => {
      calls += 1;
      a.update({ kind: "rects", rects: [{ x: 0, y: 0, w: calls, h: 1, color: "color.rec" }] });
    });
    frame();
    expect(calls).toBe(1);
    expect(drawn.at(-1)!.rects[0]!.slice(0, 4)).toEqual([0, 0, 1, 1]);
    frame();
    expect(calls).toBe(2);
    expect(drawn.at(-1)!.rects[0]!.slice(0, 4)).toEqual([0, 0, 2, 1]);
    stop();
    frame();
    frame();
    expect(calls).toBe(2);
    engine.destroy();
  });

  it("section table: every section has a name, and the budget is below the WebKitGTK limit", () => {
    expect(Object.keys(REGIONS).length).toBeLessThanOrEqual(CONTEXT_BUDGET);
    expect(CONTEXT_BUDGET).toBeLessThan(16);
  });
});
