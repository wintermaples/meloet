// The input meter's readings that change with a key (the held notes, velocity, the pedal, the wheels) are under the region's
// canvas (`cover`), which the key draws in the same frame: WebKit repaints the keys and the readings as one rectangle. Apart,
// the keys' canvas, shorter than the readings, would cut each reading into three, and the first key down, which colours every
// reading, would make more than 10 rectangles: WebKit then repaints one rectangle around all that changed, with the status
// line's held notes most of the window (docs/architecture.md 7, "WebKit that paints on the CPU").
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import InputMeter from "../../../src/features/input/InputMeter.svelte";
import { watchSlots, type GlSlot } from "../../../src/gl/slot";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const slots = new Map<HTMLElement, GlSlot>();
let stopWatch: () => void = () => {};
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  slots.clear();
  stopWatch = watchSlots({
    attach: (node, slot) => slots.set(node, slot),
    update: (node, slot) => slots.set(node, slot),
    detach: (node) => slots.delete(node),
  });
  // jsdom lays nothing out: a row wide enough for every part.
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.classList.contains("meter") && !this.classList.contains("ruler") ? 4000 : 0;
  });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  stopWatch();
  target.remove();
  vi.restoreAllMocks();
});

function show(meter: "slim" | "full"): void {
  const s: AppState = structuredClone(fakeScene("typedKeys")!.state);
  s.workspace.layout.meter = meter;
  app.setState(s);
  mounted = mount(InputMeter, { target });
  flushSync();
}
const row = () => target.querySelector<HTMLElement>(".meter:not(.ruler)")!;
const inRow = (el: Element) => el.closest(".ruler") === null;
/** The value box of each reading of the row (not of its hidden copy). */
function readings(): Record<string, HTMLElement | undefined> {
  const value = (test: string) =>
    [...row().querySelectorAll<HTMLElement>(`[data-test="${test}"]`)].filter(inRow).map((el) => (el.matches(".value") ? el : el.querySelector<HTMLElement>(".value")!))[0];
  return { held: value("held"), velocity: value("velocity"), sustain: value("sustain"), pitchBend: value("pitch-bend"), modulation: value("modulation") };
}

describe("the input meter's readings that change with a key are under its canvas", () => {
  for (const meter of ["slim", "full"] as const) {
    it(`${meter}: the held notes, velocity, pedal and wheels are cover slots of the row's region, beside the keys`, () => {
      show(meter);
      const shown = readings();
      for (const [name, el] of Object.entries(shown)) {
        expect(el, name).toBeDefined();
        expect(slots.get(el!), name).toEqual({ kind: "cover" });
        expect(el!.closest("[data-gl-region]")?.getAttribute("data-gl-region"), name).toBe("inputMeter");
      }
      expect([...slots.values()].some((s) => s.kind === "keyboard")).toBe(true);
    });
  }

  it("the hidden copy that measures has no slot (its boxes would stretch the canvas)", () => {
    show("slim");
    const ruler = target.querySelector(".ruler")!;
    expect(ruler.querySelector("[data-gl-slot]")).toBeNull();
    expect([...slots.keys()].some((node) => ruler.contains(node))).toBe(false);
  });

  it("a key changes no slot: the readings stay under the canvas while they change", () => {
    show("slim");
    const before = new Map(slots);
    app.emit({ type: "note", on: true, note: 61, velocity: 90, tUs: 0 });
    app.setTelemetry(app.telemetryWith({ keys: [61], lastVelocity: 90, sustain: 127, pitchBend: 100, modulation: 5 }));
    flushSync();
    expect(readings().held!.classList.contains("held")).toBe(true);
    expect(readings().sustain!.classList.contains("live")).toBe(true);
    expect(slots.size).toBe(before.size);
    for (const [node, slot] of slots) expect(before.get(node)).toBe(slot);
  });
});
