// The transport's overflow part makes no WebGL region and no context, closed or open (the form of tests/shell/glContexts.test.ts):
// the whole screen from a scene that plays, with the transport too narrow for anything that can leave it.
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
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(gl as never);
  return () => {
    for (const f of frames.splice(0)) f(0);
  };
}

const settle = async (frame: () => void, flushSync: () => void) => {
  for (let i = 0; i < 10; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
    frame();
  }
};

const regions = () =>
  [...document.querySelectorAll("canvas")].map((c) => (c.parentElement as HTMLElement).dataset.glRegion).sort();

describe("the transport's overflow part and the WebGL contexts", () => {
  beforeEach(async () => {
    vi.resetModules();
    (await import("../../../scenes/install")).installFakeTransport();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    history.replaceState(null, "", "/");
    document.body.innerHTML = "";
  });

  it("no new region or context while the parts are in it, nor while its list is open", async () => {
    const { flushSync, mount, unmount } = await import("svelte");
    const { default: App } = await import("../../../src/shell/App.svelte");
    const { contextsMade, resetPool } = await import("../../../src/gl/pool");
    resetPool();
    // jsdom has no layout: the boxes of the transport get a width (the parts measured in its hidden ruler 10, the others 200),
    // the row none.
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.closest(".transport .ruler") ? 10 : this.closest(".transport") ? 200 : 0;
    });
    const frame = fakePage();
    history.replaceState(null, "", "/?scene=spectrum&scale=100");
    const app = mount(App, { target: document.body });
    await settle(frame, flushSync);
    const expected = ["arrangeLanes", "inputMeter", "masterMeter", "recordingClip", "trackMeters"];
    expect(regions()).toEqual(expected);
    const made = contextsMade();
    expect(made).toBe(expected.length + 1);

    const button = document.querySelector<HTMLButtonElement>('[data-test="transport-overflow"]')!;
    expect(button).not.toBeNull();
    expect(document.querySelector('.transport > [data-part="load"]')).toBeNull();
    button.click();
    await settle(frame, flushSync);
    const list = document.querySelector<HTMLElement>('[data-test="transport-overflow-list"]')!;
    expect([...list.querySelectorAll(".label")].map((e) => e.textContent)).toEqual(["重ねる", "弾き直し", "さっきのを残す", "処理の負荷"]);
    expect(regions()).toEqual(expected);
    expect(contextsMade()).toBe(made);
    expect(list.querySelector("canvas, [data-gl-slot], [data-gl-region]")).toBeNull();
    unmount(app);
  }, 60_000);
});
