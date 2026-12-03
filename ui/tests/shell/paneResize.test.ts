// The borders the person drags (spec 3): the one under the arrange, the one between two lower bands, and the left
// one of the right panel. While held only the screen moves; the release sends one setBandSizes with the sizes shown; Esc puts them back;
// a double click asks for the automatic sizes. Resizing reuses the WebGL regions: no context is made.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Command, LayoutView } from "../../src/bridge";
import { FakeBands } from "../../scenes";
import { dragRows, dragWidth, releaseSizes, resetSizes } from "../../src/shell/panes.svelte";

function laid(height: number, bottom: LayoutView["lower"][number]["band"][], width = 1280, side: "shelf" | "params" | null = null): LayoutView {
  const bands = new FakeBands(height, width);
  for (const b of bottom) bands.toggle(b);
  if (side) bands.toggle(side);
  return bands.layout();
}

describe("the rules of a drag", () => {
  it("the border under the arrange: the arrange keeps 40, the band its smallest", () => {
    const l = laid(800, ["pianoRoll"]);
    expect(l.lower).toEqual([{ band: "pianoRoll", height: 520 }]);
    expect(l.arrangeHeight).toBe(136);
    expect(l.lowerSmallest).toEqual([292]);
    expect(dragRows(l, 0, 50)).toEqual({ arrange: 186, lower: [{ band: "pianoRoll", height: 470 }] });
    expect(dragRows(l, 0, -50)).toEqual({ arrange: 86, lower: [{ band: "pianoRoll", height: 570 }] });
    expect(dragRows(l, 0, -1000)).toEqual({ arrange: 40, lower: [{ band: "pianoRoll", height: 616 }] });
    expect(dragRows(l, 0, 1000)).toEqual({ arrange: 136 + 520 - 292, lower: [{ band: "pianoRoll", height: 292 }] });
  });

  it("the border between two bands moves only them; a band lower than its smallest does not get lower", () => {
    const l = laid(1300, ["mixer", "history"]);
    expect(l.lower.map((b) => b.height)).toEqual([660, 248]);
    expect(dragRows(l, 1, -30)).toEqual({ arrange: l.arrangeHeight, lower: [{ band: "mixer", height: 630 }, { band: "history", height: 278 }] });
    expect(dragRows(l, 1, 30).lower.map((b) => b.height)).toEqual([660, 248]);
    expect(dragRows(l, 1, -1000).lower.map((b) => b.height)).toEqual([516, 392]);
    // The mixer alone at 720 with the lyrics strip: 512, under its 516.
    const strip = new FakeBands(720);
    strip.toggle("mixer");
    const low = strip.layout({ lyricsLane: false, lyricsStrip: true });
    expect(low.lower[0]!.height).toBe(512);
    expect(dragRows(low, 0, 20)).toEqual({ arrange: 40, lower: [{ band: "mixer", height: 512 }] });
  });

  it("the right panel: from size.shelf to what leaves the arrange its room", () => {
    const l = laid(800, [], 1600, "shelf");
    expect([l.rightWidth, l.rightWidthMax]).toEqual([320, 1600 - 704]);
    expect(dragWidth(l, -100)).toBe(420);
    expect(dragWidth(l, 100)).toBe(320);
    expect(dragWidth(l, -2000)).toBe(896);
    // The smallest window: the arrange keeps 680, so the panel still widens to 576.
    expect(dragWidth(laid(720, [], 1280, "shelf"), -2000)).toBe(1280 - 704);
  });

  it("the release sends every open band as shown, or nothing when nothing moved; the double click, automatic", () => {
    const l = laid(1300, ["mixer", "history"], 1600, "params");
    expect(releaseSizes(l, 0, {})).toEqual([]);
    expect(releaseSizes(l, 0, { rows: dragRows(l, 0, 0) })).toEqual([]);
    expect(releaseSizes(l, 1, { rows: dragRows(l, 1, -30) })).toEqual([
      { band: "mixer", size: 630 },
      { band: "history", size: 278 },
    ]);
    expect(releaseSizes(l, "right", { width: 320 })).toEqual([]);
    expect(releaseSizes(l, "right", { width: 500 })).toEqual([{ band: "params", size: 500 }]);
    expect(resetSizes(l, 0)).toEqual([
      { band: "mixer", size: null },
      { band: "history", size: null },
    ]);
    expect(resetSizes(l, 1)).toEqual(resetSizes(l, 0));
    expect(resetSizes(l, "right")).toEqual([{ band: "params", size: null }]);
  });

  it("the fake keeps the sizes as Rust does: wishes, brought into what fits", () => {
    const bands = new FakeBands(800, 1280);
    bands.toggle("pianoRoll");
    const auto = bands.layout();
    expect(bands.choose("pianoRoll", 400)).toBe(true);
    expect(bands.choose("pianoRoll", 400)).toBe(false);
    expect(bands.layout().lower[0]!.height).toBe(400);
    expect(bands.layout().arrangeHeight).toBe(800 - 144 - 400);
    bands.setHeight(1080);
    expect(bands.layout().lower[0]!.height).toBe(400);
    bands.setHeight(800);
    expect(bands.choose("pianoRoll", 600)).toBe(true);
    bands.setHeight(720);
    expect(bands.layout().lower[0]!.height).toBe(720 - 144 - 40);
    bands.setHeight(800);
    expect(bands.layout().lower[0]!.height).toBe(600);
    expect(bands.choose("pianoRoll", 9000)).toBe(true);
    expect(bands.chosen.get("pianoRoll")).toBe(616);
    expect(bands.choose("mixer", 600)).toBe(false);
    expect(bands.choose("shelf", 500)).toBe(false);
    expect(bands.choose("pianoRoll", null)).toBe(true);
    expect(bands.layout()).toEqual(auto);
  });
});

// ---- the whole screen, on the fake bridge ----

/** A fake WebGL2 and a rAF turned by hand (the form of arrange.gl.test.ts). */
function fakePage() {
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  const gl = new Proxy(
    {},
    {
      get: (_, name: string) => {
        if (name === "getShaderParameter" || name === "getProgramParameter") return () => true;
        return typeof name === "string" && /^[A-Z_0-9]+$/.test(name) ? 1 : () => ({});
      },
    },
  );
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(gl as never);
  return () => {
    for (const f of frames.splice(0)) f(0);
  };
}

interface Screen {
  frame: () => void;
  settle: () => Promise<void>;
  layout: () => LayoutView;
  send: (c: Command) => Promise<number | null>;
  contexts: () => number;
  unmount: () => void;
}

async function open(scene: string, scale: number, width: number, height: number): Promise<Screen> {
  vi.stubGlobal("innerWidth", width);
  vi.stubGlobal("innerHeight", height);
  const frame = fakePage();
  const { flushSync, mount, unmount } = await import("svelte");
  const { default: App } = await import("../../src/shell/App.svelte");
  const { current, send } = await import("../../src/state/app.svelte");
  const { contextsMade, resetPool } = await import("../../src/gl/pool");
  resetPool();
  history.replaceState(null, "", `/?scene=${scene}&scale=${scale}`);
  const app = mount(App, { target: document.body });
  const settle = async () => {
    for (let i = 0; i < 10; i++) {
      await new Promise((r) => setTimeout(r, 0));
      flushSync();
      frame();
    }
  };
  await settle();
  return {
    frame: () => {
      frame();
      flushSync();
    },
    settle,
    layout: () => current.state!.workspace.layout,
    send,
    contexts: contextsMade,
    unmount: () => unmount(app),
  };
}

function pointer(on: Element, type: string, x: number, y: number): void {
  on.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y, button: 0, pointerId: 1, bubbles: true, cancelable: true }));
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel)!;
const px = (el: HTMLElement, prop: "height" | "width") => Number.parseFloat(el.style[prop]);
const arrangeBox = () => q("section.overview, section.arrange");
const band = (name: string) => q(`[data-band=${name}]`);
const esc = () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));

describe("dragging on the screen", () => {
  beforeEach(async () => {
    vi.resetModules();
    (await import("../../scenes/install")).installFakeTransport();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    history.replaceState(null, "", "/");
    document.body.innerHTML = "";
  });

  it("the border under the arrange: only the screen moves while held, the release keeps it, no context is made", async () => {
    const s = await open("pianoRoll", 100, 1280, 800);
    expect(s.layout().lower).toEqual([{ band: "pianoRoll", height: 520 }]);
    expect(px(band("pianoRoll"), "height")).toBe(520);
    const made = s.contexts();
    const edge = q("[data-test=pane-border-0]");
    pointer(edge, "pointerdown", 600, 200);
    for (const y of [210, 230, 250]) {
      pointer(edge, "pointermove", 600, y);
      s.frame();
    }
    expect(px(band("pianoRoll"), "height")).toBe(470);
    expect(px(arrangeBox(), "height")).toBe(186);
    expect(s.layout().lower[0]!.height).toBe(520);
    expect(q(".edge.held")).not.toBeNull();
    pointer(edge, "pointerup", 600, 250);
    await s.settle();
    expect(s.layout().lower[0]!.height).toBe(470);
    expect(s.layout().arrangeHeight).toBe(186);
    expect(px(band("pianoRoll"), "height")).toBe(470);
    expect(q(".edge.held")).toBeNull();
    expect(s.contexts()).toBe(made);
    s.unmount();
  }, 60_000);

  it("Esc while held puts the size back and sends nothing; a double click gives the automatic size back", async () => {
    const s = await open("pianoRoll", 100, 1280, 800);
    const edge = q("[data-test=pane-border-0]");
    pointer(edge, "pointerdown", 600, 200);
    pointer(edge, "pointermove", 600, 300);
    s.frame();
    expect(px(band("pianoRoll"), "height")).toBe(420);
    esc();
    s.frame();
    expect(px(band("pianoRoll"), "height")).toBe(520);
    pointer(edge, "pointermove", 600, 320);
    pointer(edge, "pointerup", 600, 320);
    await s.settle();
    expect(s.layout().lower[0]!.height).toBe(520);
    expect(px(band("pianoRoll"), "height")).toBe(520);

    await s.send({ type: "setBandSizes", sizes: [{ band: "pianoRoll", size: 400 }] });
    await s.settle();
    expect(px(band("pianoRoll"), "height")).toBe(400);
    edge.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await s.settle();
    expect(s.layout().lower[0]!.height).toBe(520);
    expect(px(band("pianoRoll"), "height")).toBe(520);
    s.unmount();
  }, 60_000);

  it("a drag stops when the layout changes under it (a band opens, the window changes)", async () => {
    const s = await open("pianoRoll", 100, 1280, 1080);
    expect(s.layout().lower).toEqual([{ band: "pianoRoll", height: 760 }]);
    const edge = q("[data-test=pane-border-0]");
    pointer(edge, "pointerdown", 600, 200);
    pointer(edge, "pointermove", 600, 300);
    s.frame();
    expect(px(band("pianoRoll"), "height")).toBe(660);
    await s.send({ type: "toggleBand", band: "history" });
    await s.settle();
    pointer(edge, "pointermove", 600, 320);
    s.frame();
    const heights = s.layout().lower.map((b) => b.height);
    expect(heights).toEqual([1080 - 144 - 40 - 248, 248]);
    expect(px(band("pianoRoll"), "height")).toBe(heights[0]);
    pointer(edge, "pointerup", 600, 320);
    await s.settle();
    expect(s.layout().lower.map((b) => b.height)).toEqual(heights);
    s.unmount();
  }, 60_000);

  it("at 125 % the pointer's px are divided by the scale; the border between two bands moves both", async () => {
    const s = await open("mixer", 125, 1600, 1625);
    await s.send({ type: "toggleBand", band: "history" });
    await s.settle();
    // 1625 / 1.25 = 1300: the mixer 660 and the history 248.
    expect(s.layout().lower.map((b) => b.height)).toEqual([660, 248]);
    const edge = q("[data-test=pane-border-1]");
    pointer(edge, "pointerdown", 600, 900);
    pointer(edge, "pointermove", 600, 850);
    s.frame();
    expect(px(band("mixer"), "height")).toBe((660 - 40) * 1.25);
    expect(px(band("history"), "height")).toBe((248 + 40) * 1.25);
    pointer(edge, "pointerup", 600, 850);
    await s.settle();
    expect(s.layout().lower.map((b) => b.height)).toEqual([620, 288]);
    s.unmount();
  }, 60_000);

  it("the right panel's left border: one width for the shelf and the params panel", async () => {
    const s = await open("shelf", 100, 1600, 800);
    expect(px(band("shelf"), "width")).toBe(320);
    const edge = q("[data-test=pane-border-right]");
    pointer(edge, "pointerdown", 1256, 300);
    pointer(edge, "pointermove", 1156, 300);
    s.frame();
    expect(px(band("shelf"), "width")).toBe(420);
    pointer(edge, "pointerup", 1156, 300);
    await s.settle();
    expect(s.layout().rightWidth).toBe(420);
    await s.send({ type: "toggleBand", band: "params" });
    await s.settle();
    expect(px(band("params"), "width")).toBe(420);
    q("[data-test=pane-border-right]").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await s.settle();
    expect(px(band("params"), "width")).toBe(320);
    s.unmount();
  }, 60_000);
});
