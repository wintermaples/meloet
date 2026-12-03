// 「効果 ▾」 right of 「モニター」 in the input meter, its window (「リバーブ」, 「明るさ」 and the line), its numbers, the
// fit of the meter, and the fake.
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import InputMeter from "../../../src/features/input/InputMeter.svelte";
import { fxAt, fxFrac, fxStep, fxText, parseFx } from "../../../src/features/input/monitorFx";
import { cancelDrag } from "../../../src/state/drag.svelte";
import { closeMenu, menuVisible } from "../../../src/parts/menu/openMenu";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const VOCAL = fakeScene("r13V2")!.state.song.tracks.find((x) => x.kind.kind === "vocal")!.id;

describe("the numbers and the wording", () => {
  it("「リバーブ」 is 0 to 100 % in whole percent, 「明るさ」 −6.0 to +6.0 dB by tenths", () => {
    expect([fxAt("reverb", 0), fxAt("reverb", 1), fxAt("reverb", 0.304), fxAt("reverb", -2), fxAt("reverb", 3)]).toEqual([0, 100, 30, 0, 100]);
    expect([fxAt("brightnessDb", 0), fxAt("brightnessDb", 1), fxAt("brightnessDb", 0.5), fxAt("brightnessDb", 0.626)]).toEqual([-6, 6, 0, 1.5]);
    expect([fxFrac("reverb", 30), fxFrac("brightnessDb", -6), fxFrac("brightnessDb", 3)]).toEqual([0.3, 0, 0.75]);
    expect([fxText("reverb", 30), fxText("brightnessDb", 1.5), fxText("brightnessDb", 0), fxText("brightnessDb", -2)]).toEqual([
      "30 %",
      "+1.5 dB",
      "0.0 dB",
      "−2.0 dB",
    ]);
    expect([fxStep("reverb", 100, 1), fxStep("reverb", 30, -1), fxStep("brightnessDb", 1.5, 1), fxStep("brightnessDb", -6, -1)]).toEqual([100, 29, 1.6, -6]);
    expect(["30", "30 %", "２５", "140", "x"].map((s) => parseFx("reverb", s))).toEqual([30, 30, 25, 100, undefined]);
    expect(["+1.5", "−2 dB", "-0.04", "9", ""].map((s) => parseFx("brightnessDb", s))).toEqual([1.5, -2, 0, 6, undefined]);
  });

  it("is the spec's", () => {
    expect([t("meter.monitorFx"), t("meter.monitorFxReverb"), t("meter.monitorFxBrightness")]).toEqual(["効果 ▾", "リバーブ", "明るさ"]);
    expect(t("meter.monitorFxNote")).toBe("録音には入りません。聞こえる声だけにかかります");
  });
});

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
let frames: FrameRequestCallback[] = [];
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  // jsdom lays nothing out: a wide row, so everything has its room.
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 4000 });
});
afterEach(() => {
  if (menuVisible()) closeMenu();
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  document.body.innerHTML = "";
  delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
  vi.unstubAllGlobals();
});

const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const scene = (name: string, edit: (s: AppState) => void = () => {}): AppState => {
  const s = structuredClone(fakeScene(name)!.state);
  edit(s);
  return s;
};

function show(state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(InputMeter, { target });
  flushSync();
}
async function open(state: AppState): Promise<HTMLElement> {
  show(state);
  q('[data-test="monitor-fx-open"]')!.click();
  flushSync();
  await tick();
  app.sent.length = 0;
  return q('[data-test="monitor-fx-window"]')!;
}
function nextFrame(): void {
  const run = frames;
  frames = [];
  for (const cb of run) cb(0);
  flushSync();
}
function pointer(el: Element, type: string, clientX: number): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY: 5, button: 0 }));
  flushSync();
}
/** The bar is 0 to 200 px. */
function sizeBar(el: HTMLElement): void {
  el.getBoundingClientRect = () => ({ left: 0, right: 200, width: 200, top: 0, bottom: 12, height: 12, x: 0, y: 0, toJSON: () => ({}) });
}
const bar = (key: string) => q(`[data-test="monitor-fx-${key}"]`)!;
const valueText = (key: string) => text(q(`[data-test="monitor-fx-${key}-value"]`));
const fx = (reverb: number, brightnessDb: number, commit: boolean): Command => ({
  type: "setMonitorEffects",
  track: VOCAL,
  effects: { reverb, brightnessDb },
  commit,
});

describe("「効果 ▾」 in the input meter", () => {
  it("sits right of 「モニター」 and is usable only while it is on", () => {
    show(scene("r13V2"));
    const half = q('[data-test="meter-mic-half"]')!;
    const parts = [...half.children].map((c) => c.getAttribute("data-test")).filter((x) => x === "mic-monitor" || x === "monitor-fx-open");
    expect(parts).toEqual(["mic-monitor", "monitor-fx-open"]);
    const button = q('[data-test="monitor-fx-open"]')!;
    expect([text(button), button.getAttribute("aria-disabled")]).toEqual(["効果 ▾", null]);

    show(scene("vocalTrack"));
    const off = q('[data-test="monitor-fx-open"]')!;
    expect(off.getAttribute("aria-disabled")).toBe("true");
    off.click();
    flushSync();
    expect(q('[data-test="monitor-fx-window"]')).toBeNull();
  });

  it("its window: the two bars with their values and the line; the monitor going off closes it", async () => {
    const win = await open(scene("r13V2"));
    const rows = [...win.querySelectorAll(".row")].map((r) => [...r.children].map(text).filter(Boolean).join(" "));
    expect(rows).toEqual(["リバーブ 30 %", "明るさ +1.5 dB", "録音には入りません。聞こえる声だけにかかります"]);
    expect(q('[data-test="monitor-fx-open"]')!.getAttribute("aria-expanded")).toBe("true");
    const off = scene("r13V2", (s) => {
      const kind = s.song.tracks.find((x) => x.id === VOCAL)!.kind;
      if (kind.kind === "vocal") kind.monitor = false;
    });
    app.setState(off);
    flushSync();
    expect(q('[data-test="monitor-fx-window"]')).toBeNull();
  });

  it("a drag: only the sound at most once a frame, commit: true on release, the other value as it is", async () => {
    await open(scene("r13V2"));
    sizeBar(bar("reverb"));
    pointer(bar("reverb"), "pointerdown", 100);
    pointer(bar("reverb"), "pointermove", 110);
    expect(valueText("reverb")).toBe("55 %");
    expect(q('[data-test="monitor-fx-from"]')).not.toBeNull();
    nextFrame();
    pointer(bar("reverb"), "pointermove", 150);
    pointer(bar("reverb"), "pointermove", 160);
    nextFrame();
    nextFrame();
    pointer(bar("reverb"), "pointerup", 170);
    expect(app.sent).toEqual([fx(55, 1.5, false), fx(80, 1.5, false), fx(85, 1.5, true)]);
    expect(q('[data-test="monitor-fx-from"]')).toBeNull();
    expect(valueText("reverb")).toBe("85 %");
  });

  it("Esc during a drag puts the sound back with the value from before; ← → step by 0.1 dB", async () => {
    await open(scene("r13V2"));
    sizeBar(bar("brightnessDb"));
    pointer(bar("brightnessDb"), "pointerdown", 0);
    nextFrame();
    expect(cancelDrag()).toBe(true);
    flushSync();
    pointer(bar("brightnessDb"), "pointerup", 0);
    expect(app.sent).toEqual([fx(30, -6, false), fx(30, 1.5, true)]);
    expect(valueText("brightnessDb")).toBe("+1.5 dB");

    app.sent.length = 0;
    const key = (k: string) => bar("brightnessDb").dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
    key("ArrowRight");
    flushSync();
    key("ArrowLeft");
    key("ArrowLeft");
    flushSync();
    expect(app.sent).toEqual([fx(30, 1.6, true), fx(30, 1.5, true), fx(30, 1.4, true)]);
  });

  it("the window closing during a drag puts the sound back with the value from before; the release then sends nothing", async () => {
    await open(scene("r13V2"));
    sizeBar(bar("reverb"));
    pointer(bar("reverb"), "pointerdown", 100);
    pointer(bar("reverb"), "pointermove", 110);
    nextFrame();
    closeMenu();
    flushSync();
    expect(q('[data-test="monitor-fx-reverb"]')).toBeNull();
    pointer(document.body, "pointerup", 170);
    expect(app.sent).toEqual([fx(55, 1.5, false), fx(30, 1.5, true)]);
  });
});

describe("the fake", () => {
  it("keeps the values with no step, only while 「モニター」 is on, and not for a drag", async () => {
    const fake = createFakeTransport(structuredClone(fakeScene("r13V2")!.state));
    let state: AppState | null = null;
    await fake.subscribe(
      () => {},
      () => {},
    );
    const snapshot = async () => (state = (await fake.snapshot()).state);
    await snapshot();
    const undo = state!.song.undoCount;
    const kept = () => state!.song.tracks.find((x) => x.id === VOCAL)!.monitorEffects;
    await fake.send(fx(70, -3.04, false));
    await snapshot();
    expect(kept()).toEqual({ reverb: 30, brightnessDb: 1.5 });
    await fake.send(fx(70, -3.04, true));
    await snapshot();
    expect([kept(), state!.song.undoCount, state!.song.file]).toEqual([{ reverb: 70, brightnessDb: -3 }, undo, "changed"]);
    await fake.send({ type: "toggleMonitor", track: VOCAL });
    await fake.send(fx(10, 0, true));
    await snapshot();
    expect(kept()).toEqual({ reverb: 70, brightnessDb: -3 });
  });
});
