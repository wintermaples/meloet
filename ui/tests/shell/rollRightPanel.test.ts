// Builds the whole screen at 1280×720 from the fake scene with the piano roll open (the form of glContexts.test.ts) and moves the
// right panel into the place of 「選んだノート」 and out again through the fake transport: the piano roll's WebGL regions keep their
// boxes and canvases, and no context is made (spec 3 “Right panel in the piano roll”; no getContext while a person plays).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** A fake WebGL2 and a rAF turned by hand. */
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
  const getContext = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(gl as never);
  const frame = () => {
    for (const f of frames.splice(0)) f(0);
  };
  return { frame, getContext };
}

const ROLL = ["pianoRoll", "pianoRollKeys", "pianoRollLive"] as const;

/** Each region of the piano roll: its box and its canvas. */
const rollRegions = () =>
  ROLL.map((name) => {
    const box = document.querySelector<HTMLElement>(`[data-gl-region="${name}"]`);
    return { box, canvas: box?.querySelector("canvas") ?? null };
  });

/** The piano roll's regions are still the boxes and canvases of `before`. */
function sameAs(before: ReturnType<typeof rollRegions>): void {
  for (const [i, r] of rollRegions().entries()) {
    expect(r.box).toBe(before[i]!.box);
    expect(r.canvas).toBe(before[i]!.canvas);
  }
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

describe("the right panel in the place of 「選んだノート」 keeps the piano roll's WebGL contexts", () => {
  beforeEach(async () => {
    vi.resetModules();
    (await import("../../scenes/install")).installFakeTransport();
    vi.stubGlobal("innerWidth", 1280);
    vi.stubGlobal("innerHeight", 720);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    history.replaceState(null, "", "/");
    document.body.innerHTML = "";
  });

  it("the shelf, then the params panel in front, then 「選んだノート」 again: the same boxes and canvases, no context made", async () => {
    const { flushSync, mount, unmount } = await import("svelte");
    const { default: App } = await import("../../src/shell/App.svelte");
    const { contextsMade, resetPool } = await import("../../src/gl/pool");
    const { send } = await import("../../src/state/app.svelte");
    resetPool();
    const { frame, getContext } = fakePage();
    const settle = async () => {
      for (let i = 0; i < 10; i++) {
        await new Promise((r) => setTimeout(r, 0));
        flushSync();
        frame();
      }
    };
    history.replaceState(null, "", "/?scene=pianoRoll&scale=100");
    const app = mount(App, { target: document.body });
    await settle();

    const before = rollRegions();
    for (const r of before) expect(r.canvas).not.toBeNull();
    const made = contextsMade();
    const asked = getContext.mock.calls.length;
    expect(q("[data-test=pr-inspector-fold]")).not.toBeNull();

    // P (the rail's heading), then U: the panel opened later is in front, 「選んだノート」 is its heading.
    q('nav.tabs [data-band="shelf"]')!.click();
    await settle();
    expect(q("[data-test=pr-inspector-fold]")).toBeNull();
    expect(text(q("[data-test=pr-inspector-open]"))).toMatch(/^▸ 選んだノート/);
    void send({ type: "toggleBand", band: "params" });
    await settle();
    expect(q("[data-test=pr-inspector-open]")).not.toBeNull();
    sameAs(before);

    // Pressing the heading folds both panels in one intent; the rail shows both headings again.
    q("[data-test=pr-inspector-open]")!.click();
    await settle();
    expect(q("[data-test=pr-inspector-fold]")).not.toBeNull();
    expect([...document.querySelectorAll<HTMLElement>("nav.tabs [data-band]")].map((b) => b.dataset.band)).toEqual(["shelf", "params"]);

    sameAs(before);
    // The params panel of this scene draws nothing in WebGL, so no region came or went.
    expect(contextsMade()).toBe(made);
    expect(getContext.mock.calls.length).toBe(asked);
    unmount(app);
  }, 60_000);
});
