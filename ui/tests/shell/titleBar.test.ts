// The window's title and the row on the screen shown when the core cannot be reached.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { windowFrame } from "../../src/bridge";
import App from "../../src/shell/App.svelte";
import { windowTitle } from "../../src/shell/menu/windowTitle";
import { useLanguage } from "../../src/text";

vi.mock("../../src/shell/Surface.svelte", () => ({ default: () => {} }));
vi.mock("../../src/state/app.svelte", async () => {
  const fake = await import("../support/fake-app.svelte");
  return {
    ...fake,
    current: {
      state: null,
      rev: 0,
      failure: "meloet の本体につながりません",
      connected: false,
      telemetry: null,
      heardEntry: null,
    },
  };
});

describe("window title text", () => {
  afterEach(() => useLanguage("ja"));

  it("saved and never saved: the name and meloet; unsaved changes: ● first", () => {
    expect(windowTitle({ name: "はじめての曲", file: "neverSaved" })).toBe("はじめての曲 — meloet");
    expect(windowTitle({ name: "はじめての曲", file: "saved" })).toBe("はじめての曲 — meloet");
    expect(windowTitle({ name: "はじめての曲", file: "changed" })).toBe("● はじめての曲 — meloet");
  });

  it("follows a new name; with no song it is meloet alone", () => {
    expect(windowTitle({ name: "夏のうた", file: "saved" })).toBe("夏のうた — meloet");
    expect(windowTitle(null)).toBe("meloet");
  });

  it("keeps a long name whole (the row cuts it on the screen)", () => {
    const long = "あ".repeat(300);
    expect(windowTitle({ name: long, file: "changed" })).toBe(`● ${long} — meloet`);
  });

  it("in English the same form", () => {
    useLanguage("en");
    expect(windowTitle({ name: "My song", file: "changed" })).toBe("● My song — meloet");
  });
});

describe("the screen shown when the core cannot be reached", () => {
  let app: ReturnType<typeof mount> | null = null;
  const frame = windowFrame();
  beforeEach(() => {
    for (const name of ["minimize", "toggleMaximize", "close", "quit", "startMove", "setTitle"] as const) vi.spyOn(frame, name);
    app = mount(App, { target: document.body });
    flushSync();
  });
  afterEach(() => {
    if (app) unmount(app);
    app = null;
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  const button = (name: string) => document.querySelector<HTMLButtonElement>(`[data-test="failure-screen"] [data-test="window-${name}"]`)!;

  it("has the window's row at the top: the title meloet and the three buttons, no menu names", () => {
    const screen = document.querySelector('[data-test="failure-screen"]')!;
    expect(screen.firstElementChild!.querySelector('[data-test="window-title"]')!.textContent).toBe("meloet");
    expect(screen.querySelector('[data-test="menubar"]')).toBeNull();
    expect(screen.querySelector("pre.failure")!.textContent).toBe("meloet の本体につながりません");
    expect(["minimize", "maximize", "close"].map((n) => button(n).getAttribute("aria-label"))).toEqual(["最小化", "最大化", "閉じる"]);
    expect(frame.setTitle).toHaveBeenLastCalledWith("meloet");
  });

  it("「閉じる」 ends meloet without the core; the others work the window", () => {
    button("close").click();
    expect(frame.quit).toHaveBeenCalledTimes(1);
    expect(frame.close).not.toHaveBeenCalled();
    button("minimize").click();
    button("maximize").click();
    expect(frame.minimize).toHaveBeenCalledTimes(1);
    expect(frame.toggleMaximize).toHaveBeenCalledTimes(1);
  });

  it("a press on the title moves the window", () => {
    const title = document.querySelector('[data-test="failure-screen"] [data-test="window-title"]')!;
    title.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, detail: 1, button: 0 }));
    expect(frame.startMove).toHaveBeenCalledTimes(1);
  });
});
