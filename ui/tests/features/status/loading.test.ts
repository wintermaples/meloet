// 「読みこみ中 ▾」 on the status line and its list: there while something loads or startup commands are registered; where
// it goes when the width is not enough; what the list says; Esc closes it.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { statusFit } from "../../../src/features/status/statusFit";
import { handleKeydown } from "../../../src/commands/keydown";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
// Rust's clock is the screen's performance.now() here.
vi.mock("../../../src/bridge", async (original) => ({ ...(await original<object>()), clockOffsetUs: () => Promise.resolve(0) }));

const scene = (name: string): AppState => structuredClone(fakeScene(name)!.state);

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const words = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const button = () => q('[data-test="status-loading"]');
function open(): void {
  button()!.click();
  flushSync();
}

describe("the item on the status line", () => {
  it("not there when nothing loads and there is no startup command", () => {
    show(StatusLine, scene("empty"));
    expect(button()).toBeNull();
  });

  it("「読みこみ中 ▾」 while a plugin of the song loads, a scan runs or the start waits; left of 「窓」 and the buffer", () => {
    show(StatusLine, scene("startupCommands"));
    expect(words(button())).toBe("読みこみ中▾");
    const after = [...q("footer.status")!.children].slice([...q("footer.status")!.children].indexOf(button()!) + 1).map((e) => e.getAttribute("data-test"));
    expect(after).toEqual(["status-buffer", "status-scale"]);
    for (const edit of [(s: AppState) => (s.plugins.scan = { state: "running", done: 0, total: 3 }), (s: AppState) => (s.plugins.startupWaitUntilUs = 1)]) {
      if (mounted) unmount(mounted);
      const s = scene("empty");
      edit(s);
      show(StatusLine, s);
      expect(words(button())).toBe("読みこみ中▾");
    }
  });

  it("with only startup commands, 「起動時のコマンド 2 ▾」 so their state can be seen", () => {
    const s = scene("empty");
    s.plugins.startupCommands = structuredClone(scene("startupCommands").plugins.startupCommands);
    show(StatusLine, s);
    expect(words(button())).toBe("起動時のコマンド 2▾");
  });

  it("hidden after inputs and output and before the buffer when the width is not enough", () => {
    const base = { gap: 16, left: 300, scale: 60, right: { output: 160, inputs: 140, loading: 90, buffer: 80 } };
    // 300 + 2 × 16 + 60 + (160 + 16) + (140 + 16) + (90 + 16) + (80 + 16) = 926
    const all = 926;
    expect(statusFit({ ...base, available: all })).toEqual({ inputs: true, output: true, loading: true, buffer: true });
    expect(statusFit({ ...base, available: all - 156 - 176 })).toEqual({ inputs: false, output: false, loading: true, buffer: true });
    expect(statusFit({ ...base, available: all - 156 - 176 - 1 })).toEqual({ inputs: false, output: false, loading: false, buffer: true });
  });
});

describe("the list", () => {
  it("the plugins still loading and where, the scan's progress, and each startup command with its state", () => {
    show(StatusLine, scene("startupCommands"));
    open();
    expect(button()!.getAttribute("aria-expanded")).toBe("true");
    const menu = q('[data-test="loading-menu"]')!;
    expect(words(menu.querySelector(".head"))).toBe("読みこみのようす");
    expect(qa('[data-test="loading-plugin"]').map(words)).toEqual(["Surge XT 5 Surge XT"]);
    expect(words(q('[data-test="loading-scan"]'))).toBe("スキャン中 37 / 112");
    expect(q('[data-test="loading-wait"]')).toBeNull();
    expect(qa('[data-test="loading-startup"]').map(words)).toEqual([
      '"C:\\Program Files\\UJAM\\UJAM\\UJAM.exe" --disable-gpu 動いています',
      "license-helper --check 終わりました（コード 1）",
    ]);
    open();
    expect(q('[data-test="loading-menu"]')).toBeNull();
  });

  it("the seconds left of the wait, counted on the screen's clock", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "performance"] });
    const s = scene("startupWait");
    show(StatusLine, s);
    const now = performance.now() * 1000;
    s.plugins.startupWaitUntilUs = now + 8_000_000;
    app.setState({ ...s });
    flushSync();
    open();
    await vi.advanceTimersByTimeAsync(300);
    flushSync();
    expect(words(q('[data-test="loading-wait"]'))).toBe("起動時のコマンドを待っています ・ あと 8 秒");
    await vi.advanceTimersByTimeAsync(3_000);
    flushSync();
    expect(words(q('[data-test="loading-wait"]'))).toBe("起動時のコマンドを待っています ・ あと 5 秒");
  });

  it("Esc closes it before anything else (no intent); it closes by itself when nothing is left to show", () => {
    show(StatusLine, scene("startupCommands"));
    open();
    const deps = { state: () => app.current.state, send: app.send };
    handleKeydown(new KeyboardEvent("keydown", { key: "Escape", cancelable: true }), deps);
    flushSync();
    expect(q('[data-test="loading-menu"]')).toBeNull();
    expect(app.sent).toEqual([]);
    open();
    const quiet = scene("empty");
    app.setState(quiet);
    flushSync();
    expect(button()).toBeNull();
    expect(q('[data-test="loading-menu"]')).toBeNull();
  });
});
