// What a region draws is built in arrays of its own: a large picture in one region leaves the others' arrays (and the GPU buffers sized by them) small.
import { afterEach, expect, it, vi } from "vitest";
import { FLOATS_PER_RECT, type Batch } from "../../src/gl/batch";
import { Engine } from "../../src/gl/engine";
import { resetPool } from "../../src/gl/pool";
import { Renderer } from "../../src/gl/renderer";
import { glRegion, glSlot, type GlRect } from "../../src/gl/slot";
import * as app from "../support/fake-app.svelte";

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const actions: { destroy(): void }[] = [];

afterEach(() => {
  for (const a of actions.splice(0)) a.destroy();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

function box(rect: DOMRect, parent: HTMLElement = document.body): HTMLElement {
  const el = parent.appendChild(document.createElement("div"));
  el.getBoundingClientRect = () => rect;
  return el;
}

it("a region with thousands of rectangles does not hand its large arrays to the regions drawn after it", () => {
  resetPool();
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
  const sizes = new Map<Renderer, number[]>();
  const draw = Renderer.prototype.draw;
  vi.spyOn(Renderer.prototype, "draw").mockImplementation(function (this: Renderer, batch: Batch, width: number, height: number) {
    sizes.set(this, [...(sizes.get(this) ?? []), batch.data.length]);
    draw.call(this, batch, width, height);
  });
  const frame = () => {
    for (const f of frames.splice(0)) f(0);
  };

  const roll = box(new DOMRect(0, 0, 1000, 400));
  actions.push(glRegion(roll, "pianoRoll"));
  const notes = (shift: number): GlRect[] =>
    Array.from({ length: 10_000 }, (_, i) => ({ x: (i % 500) * 2 + shift, y: Math.floor(i / 500) * 4, w: 1, h: 2, color: "color.gray.10" }));
  const picture = glSlot(box(new DOMRect(0, 0, 1000, 400), roll), { kind: "rects", rects: notes(0) });
  actions.push(picture);
  const heads = box(new DOMRect(0, 500, 200, 100));
  actions.push(glRegion(heads, "trackMeters"));
  actions.push(glSlot(box(new DOMRect(12, 520, 180, 9), heads), { kind: "meter", source: "master", gap: 1 }));

  const engine = new Engine();
  frame();
  // The roll's picture changes every frame (a scroll), and the meter moves with the sound.
  for (let k = 1; k <= 6; k++) {
    picture.update({ kind: "rects", rects: notes(k % 2) });
    engine.onTelemetry(app.telemetryWith({ masterPeak: [0.1 * k, 0.1 * k] }));
    frame();
  }
  const [rollSizes, meterSizes] = [...sizes.values()] as [number[], number[]];
  expect(rollSizes.length).toBeGreaterThan(3);
  expect(Math.min(...rollSizes)).toBeGreaterThanOrEqual(10_000 * FLOATS_PER_RECT);
  expect(meterSizes.length).toBeGreaterThan(3);
  expect(meterSizes.every((n) => n === 256 * FLOATS_PER_RECT)).toBe(true);
  engine.destroy();
});
