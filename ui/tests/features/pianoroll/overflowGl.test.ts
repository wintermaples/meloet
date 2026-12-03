// Builds the whole screen at 1280×720 from the fake scene with the take switch and the params panel in front (LA-Worst720), folds
// the piano roll's tool row and CC tab row into their overflow parts and opens their lists: the piano roll's WebGL regions keep
// their boxes and canvases, and no context is made (no getContext while a person plays).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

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
const rollRegions = () =>
  ROLL.map((name) => {
    const box = document.querySelector<HTMLElement>(`[data-gl-region="${name}"]`);
    return { box, canvas: box?.querySelector("canvas") ?? null };
  });
const q = (sel: string) => document.querySelector<HTMLElement>(sel);

describe("the piano roll's overflow parts keep its WebGL contexts", () => {
  beforeEach(async () => {
    vi.resetModules();
    (await import("../../../scenes/install")).installFakeTransport();
    vi.stubGlobal("innerWidth", 1280);
    vi.stubGlobal("innerHeight", 720);
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    history.replaceState(null, "", "/");
    document.body.innerHTML = "";
  });

  it("the rows fold, both lists open and a row is pressed: the same boxes and canvases, no context made", async () => {
    const { flushSync, mount, unmount } = await import("svelte");
    const { default: App } = await import("../../../src/shell/App.svelte");
    const { contextsMade, resetPool } = await import("../../../src/gl/pool");
    const { send } = await import("../../../src/state/app.svelte");
    const { ccLanes } = await import("../../../src/features/pianoroll/band.svelte");
    const { closeMenu } = await import("../../../src/parts/menu/openMenu");
    resetPool();
    const { frame, getContext } = fakePage();
    const settle = async () => {
      for (let i = 0; i < 10; i++) {
        await new Promise((r) => setTimeout(r, 0));
        flushSync();
        frame();
      }
    };
    // jsdom has no layout (every width 0, so everything fits) until the copies the rows measure their parts with get a width.
    let narrow = false;
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
      return narrow && this.dataset.r !== undefined ? 50 : 0;
    });
    history.replaceState(null, "", "/?scene=pianoRollTakes&scale=100");
    const app = mount(App, { target: document.body });
    await settle();

    const before = rollRegions();
    for (const r of before) expect(r.canvas).not.toBeNull();
    const made = contextsMade();
    const asked = getContext.mock.calls.length;
    expect(q("[data-test=pr-take]")).not.toBeNull();
    expect(q("[data-test=pr-tool-overflow]")).toBeNull();
    expect(q("[data-test=pr-cc-overflow]")).toBeNull();

    // The rows measure again when what they show changes: the grid (an intent through the fake), the chosen CC number.
    narrow = true;
    void send({ type: "setGrid", division: 8, triplet: false });
    ccLanes.other = 7;
    await settle();
    expect(q("[data-test=pr-scale-lock]")).toBeNull();
    expect(q("[data-test=pr-cc-sustain]")).toBeNull();

    q("[data-test=pr-tool-overflow]")!.click();
    await settle();
    // 「三連符」 (the fake turns it on).
    [...document.querySelectorAll<HTMLElement>("[data-test=pr-tool-overflow-list] button.row")].find((b) => b.textContent?.includes("三連符"))!.click();
    await settle();
    q("[data-test=pr-tool-overflow]")!.click();
    await settle();
    expect(q("[data-test=pr-tool-overflow-list]")).not.toBeNull();
    closeMenu();
    q("[data-test=pr-cc-overflow]")!.click();
    await settle();
    expect(q("[data-test=pr-cc-overflow-list]")).not.toBeNull();
    closeMenu();
    await settle();

    for (const [i, r] of rollRegions().entries()) {
      expect(r.box).toBe(before[i]!.box);
      expect(r.canvas).toBe(before[i]!.canvas);
    }
    expect(contextsMade()).toBe(made);
    expect(getContext.mock.calls.length).toBe(asked);
    unmount(app);
  }, 60_000);
});
