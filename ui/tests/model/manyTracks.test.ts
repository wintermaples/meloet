// Songs of more tracks than the speed is promised for (docs/architecture.md 27-1): the mixer builds only the strips near
// the view (at any count: building all of them made the frame that opens it long), and above 128 tracks the arrange only the clips
// of the rows near it (a song of 1024 took 93 s to show its mixer and 12 s to show itself). Up to 128 every row is built, as before.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeScene } from "../../scenes";
import Arrange from "../../src/features/arrange/Arrange.svelte";
import { rowsMeeting } from "../../src/geom/lanes";
import { byKey, inView, MANY_TRACKS, runsKept, runsNear, spanAt, spansHeight, spansMeeting, type Run } from "../../src/model/manyTracks";
import { metrics } from "../../src/state/metrics.svelte";
import MixerStrips from "../../src/features/mixer/MixerStrips.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../src/time/ticks";
import * as app from "../support/fake-app.svelte";
import { take } from "../support/pianoroll-fixture";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));
const asked = new Set<number>();
vi.mock("../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../src/bridge")>()),
  takeNotes: (id: number) => {
    asked.add(id);
    return Promise.resolve(take([[0, TPQ, 60]], id));
  },
}));

describe("what is built of a long line", () => {
  it("builds the items near the view and the kept ones, with one gap for each run between", () => {
    const items = Array.from({ length: 20 }, (_, i) => i * 10);
    const runs = runsNear(items, 5, 8, [1, 15, 6, 99]);
    expect(runs.map((r) => (r.kind === "gap" ? `gap ${r.at}+${r.count}` : `${r.at}=${r.item}`))).toEqual([
      "gap 0+1",
      "1=10",
      "gap 2+3",
      "5=50",
      "6=60",
      "7=70",
      "gap 8+7",
      "15=150",
      "gap 16+4",
    ]);
    expect(runsNear(items, 0, 20, [])).toHaveLength(20);
    expect(runsNear([], 0, 3, [0])).toEqual([]);
  });

  it("gives an item that stays at its place the entry it had, so a built strip or row is not worked out again", () => {
    const items = Array.from({ length: 20 }, (_, i) => ({ i }));
    const kept = new WeakMap<{ i: number }, Run<{ i: number }>>();
    const first = runsKept(items, 5, 10, [], kept);
    const moved = runsKept(items, 7, 12, [], kept);
    const one = (runs: Run<{ i: number }>[], i: number) => runs.find((r) => r.kind === "one" && r.at === i);
    for (const i of [7, 8, 9]) expect(one(moved, i)).toBe(one(first, i));
    expect(one(moved, 10)).toEqual({ kind: "one", at: 10, item: items[10] });
    // The same item at another place (the rows were reordered) gets a new entry.
    const swapped = [items[1]!, items[0]!, ...items.slice(2)];
    expect(runsKept(swapped, 0, 2, [], kept)[0]).toEqual({ kind: "one", at: 0, item: items[1] });
  });

  it("finds the rows whose spans (with what is under them) meet a band of heights, and their heights", () => {
    // Row 1 has two lanes under it (64 + 2 × 48), row 3 a folder row above it (24 + 64).
    const bottoms = [64, 224, 288, 376, 440];
    expect(spansMeeting(bottoms, 0, 64)).toEqual({ from: 0, to: 1 });
    expect(spansMeeting(bottoms, 200, 290)).toEqual({ from: 1, to: 4 });
    expect(spansMeeting(bottoms, 440, 900)).toEqual({ from: 5, to: 5 });
    expect(spansMeeting(bottoms, -100, 1)).toEqual({ from: 0, to: 1 });
    expect(spansHeight(bottoms, 0, 2)).toBe(224);
    expect(spansHeight(bottoms, 2, 3)).toBe(440 - 224);
    expect(spansHeight(bottoms, 3, 0)).toBe(0);
    expect([-5, 0, 63, 64, 300, 1000].map((y) => spanAt(bottoms, y))).toEqual([0, 0, 0, 1, 3, 4]);
    expect(spanAt([], 10)).toBe(-1);
    expect([...byKey([3, 1, 4, 1, 5], (n) => n % 2)]).toEqual([
      [1, [3, 1, 1, 5]],
      [0, [4]],
    ]);
  });

  it("finds the items a view shows, with some more on each side", () => {
    expect(inView(0, 0, 100, 1024, 3)).toEqual({ from: 0, to: 3 });
    expect(inView(1050, 500, 100, 1024, 3)).toEqual({ from: 7, to: 19 });
    expect(inView(1e9, 500, 100, 1024, 3)).toEqual({ from: 1024, to: 1024 });
  });

  it("finds the track rows that meet a band of heights, rows of their own heights", () => {
    const d = { trackH: 64, inset: 0, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 20 };
    expect(rowsMeeting(d, 1024, -600, 1200)).toEqual({ from: 0, to: 19 });
    expect(rowsMeeting(d, 1024, 6400, 6464)).toEqual({ from: 100, to: 101 });
    expect(rowsMeeting(d, 10, 6400, 7000)).toEqual({ from: 10, to: 10 });
    const tall = { ...d, tops: [0, 64, 300, 364], heights: [64, 64, 64, 64] };
    expect(rowsMeeting(tall, 4, 130, 299)).toEqual({ from: 2, to: 2 });
    expect(rowsMeeting(tall, 4, 127, 301)).toEqual({ from: 1, to: 3 });
  });
});

describe("the mixer of many tracks", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  /** jsdom's ResizeObserver never tells; here a test tells every one when it gives the view its width. */
  let sized: (() => void)[] = [];
  beforeEach(() => {
    app.reset();
    target = document.createElement("div");
    document.body.append(target);
    sized = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(tell: () => void) {
          sized.push(tell);
        }
        observe(): void {}
        unobserve(): void {}
        disconnect(): void {}
      },
    );
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
    vi.unstubAllGlobals();
  });

  /** The box of the strips that scroll sideways (left of the master). */
  function show(scene: string): HTMLElement {
    app.setState(fakeScene(scene)!.state);
    mounted = mount(MixerStrips, { target });
    flushSync();
    return target.querySelector<HTMLElement>("[data-test=mixer-strips]")!;
  }
  /** jsdom lays nothing out: the view is given its width by hand, and the observers are told. */
  function widen(view: HTMLElement, width: number): void {
    Object.defineProperty(view, "clientWidth", { configurable: true, value: width });
    for (const tell of sized) tell();
    flushSync();
  }
  /** The view, 1000 wide, scrolled to `left`. */
  function scrollTo(view: HTMLElement, left: number): void {
    if (view.clientWidth !== 1000) widen(view, 1000);
    Object.defineProperty(view, "scrollLeft", { configurable: true, value: left });
    view.dispatchEvent(new Event("scroll"));
    flushSync();
  }
  const trackStrips = () => [...target.querySelectorAll<HTMLElement>('[data-strip^="track-"]')];
  const numbers = () => trackStrips().map((s) => Number(s.querySelector("[data-test=mixer-head]")!.textContent!.trim().split(/\s+/)[0]));
  const pitch = () => metrics.px("size.strip") + 2 * metrics.px("space.1") + metrics.px("line.hair");

  it("a view that is not laid out (no width) builds every strip up to 128 tracks, with no gap", () => {
    show(`manyTracks${MANY_TRACKS}`);
    expect(trackStrips()).toHaveLength(MANY_TRACKS);
    expect(target.querySelector(".gap")).toBeNull();
  });

  it("with 64 tracks builds only the strips the view shows and 3 more on each side; the scroll width stays", () => {
    const view = show("manyTracks64");
    const p = pitch();
    widen(view, 1000);
    const shown = Math.ceil(1000 / p);
    expect(numbers()).toEqual(Array.from({ length: shown + 3 }, (_, i) => i + 1));
    const gaps = [...target.querySelectorAll<HTMLElement>(".gap")].map((g) => parseFloat(g.style.width));
    expect(gaps).toHaveLength(1);
    expect(gaps[0]! + trackStrips().length * p).toBeCloseTo(64 * p, 6);
    scrollTo(view, 30 * p);
    expect(numbers()).toEqual(Array.from({ length: shown + 6 }, (_, i) => 28 + i));
  });

  it("before the view's sizes are read, builds the strips the window could show, not every strip", () => {
    vi.stubGlobal("innerWidth", 500);
    app.setState(fakeScene("manyTracks64")!.state);
    // mount puts the strips in the page; its effects (the first size read) wait for the flush.
    mounted = mount(MixerStrips, { target });
    expect(trackStrips()).toHaveLength(Math.ceil(500 / pitch()) + 3);
  });

  it("with 1024 tracks builds the strips the view shows and 3 more on each side; a gap stands for the others", () => {
    const view = show("manyTracks1024");
    expect(trackStrips().length).toBeLessThanOrEqual(3);
    const p = pitch();
    scrollTo(view, 100 * p + p / 2);
    const shown = Math.ceil((100 * p + p / 2 + 1000) / p);
    expect(numbers()).toEqual(Array.from({ length: shown + 3 - 97 }, (_, i) => 98 + i));
    const gaps = [...target.querySelectorAll<HTMLElement>(".gap")].map((g) => parseFloat(g.style.width));
    expect(gaps).toHaveLength(2);
    expect(gaps[0]).toBeCloseTo(97 * p, 6);
    expect(gaps[0]! + gaps[1]! + trackStrips().length * p).toBeCloseTo(1024 * p, 6);
    // The returns and the master are always there.
    expect(target.querySelector('[data-strip="master"]')).not.toBeNull();
    expect(target.querySelector('[data-strip="return-a"]')).not.toBeNull();
  });

  it("keeps the strip a press began in while the view scrolls away, until the press ends", () => {
    const view = show("manyTracks1024");
    const p = pitch();
    scrollTo(view, 100 * p);
    const strip = trackStrips().find((s) => s.querySelector("[data-test=mixer-head]")!.textContent!.trim().startsWith("102"))!;
    strip.querySelector("[data-test=mixer-head]")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    scrollTo(view, 0);
    expect(numbers()).toContain(102);
    expect(numbers()).toContain(1);
    strip.querySelector("[data-test=mixer-head]")!.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    flushSync();
    expect(numbers()).not.toContain(102);
  });

  it("lets go of the strip a press began in when the button is let go outside the strips", () => {
    const view = show("manyTracks1024");
    const p = pitch();
    scrollTo(view, 100 * p);
    const strip = trackStrips().find((s) => s.querySelector("[data-test=mixer-head]")!.textContent!.trim().startsWith("102"))!;
    strip.querySelector("[data-test=mixer-head]")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    scrollTo(view, 0);
    expect(numbers()).toContain(102);
    document.body.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    flushSync();
    expect(numbers()).not.toContain(102);
  });

  it("keeps the strip holding the focus while the view scrolls away", () => {
    const view = show("manyTracks1024");
    const p = pitch();
    scrollTo(view, 100 * p);
    const strip = trackStrips().find((s) => s.querySelector("[data-test=mixer-head]")!.textContent!.trim().startsWith("103"))!;
    const fader = strip.querySelector<HTMLElement>("[data-test=mixer-fader]")!;
    fader.focus();
    flushSync();
    scrollTo(view, 0);
    expect(numbers()).toContain(103);
    fader.blur();
    flushSync();
    expect(numbers()).not.toContain(103);
  });
});

describe("the arrange of many tracks", () => {
  const proto = HTMLElement.prototype;
  const had = { w: Object.getOwnPropertyDescriptor(proto, "clientWidth"), h: Object.getOwnPropertyDescriptor(proto, "clientHeight") };
  beforeAll(() => {
    Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 });
    Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => 600 });
  });
  afterAll(() => {
    if (had.w) Object.defineProperty(proto, "clientWidth", had.w);
    if (had.h) Object.defineProperty(proto, "clientHeight", had.h);
  });
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    asked.clear();
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });

  /** The takes the arrange asks for when it shows the song (the clips it draws), as rows of the song. */
  function askedRows(scene: string): number[] {
    const state = fakeScene(scene)!.state;
    // The scene has the mixer open: the arrange alone, with its rows.
    state.workspace.layout = { ...state.workspace.layout, arrangeOverview: false, lower: [] };
    app.setState(state);
    mounted = mount(Arrange, { target });
    flushSync();
    const rowOfTake = new Map(state.song.tracks.flatMap((t, row) => t.clips.map((c) => [c.takeId, row] as const)));
    return [...new Set([...asked].map((id) => rowOfTake.get(id)!))].sort((a, b) => a - b);
  }

  it("up to 128 tracks draws the clips of every row", () => {
    expect(askedRows(`manyTracks${MANY_TRACKS}`)).toHaveLength(MANY_TRACKS);
  });

  it("with 1024 tracks draws only the clips of the rows that meet three view heights", () => {
    const rows = askedRows("manyTracks1024");
    const near = Math.ceil((2 * 600) / metrics.px("size.track"));
    expect(rows).toEqual(Array.from({ length: near }, (_, i) => i));
  });

  const heads = () => [...target.querySelectorAll<HTMLElement>("[data-test=track-head]")].map((h) => Number(h.dataset.row));
  const laneRows = () => target.querySelectorAll(".lanes .lane").length;
  /** The empty boxes standing for the rows left out, heads side and time side. */
  const gaps = () =>
    [".tracks", ".lanes"].map((side) =>
      [...target.querySelector(side)!.children].filter((e) => e instanceof HTMLElement && !e.className && e.style.height).map((e) => parseFloat((e as HTMLElement).style.height)),
    );
  function wheel(dy: number): void {
    target.querySelector(".arrange .head")!.dispatchEvent(new WheelEvent("wheel", { deltaY: dy, bubbles: true, cancelable: true }));
    flushSync();
  }

  it("up to 128 tracks builds the head and the row of every track", () => {
    askedRows(`manyTracks${MANY_TRACKS}`);
    expect(heads()).toHaveLength(MANY_TRACKS);
    expect(laneRows()).toBe(MANY_TRACKS);
    expect(gaps()).toEqual([[], []]);
  });

  it("with 1024 tracks builds the heads and rows that meet three view heights; an empty box as tall as the others stands for them", () => {
    askedRows("manyTracks1024");
    const h = metrics.px("size.track");
    const near = Math.ceil((2 * 600) / h);
    expect(heads()).toEqual(Array.from({ length: near }, (_, i) => i));
    expect(laneRows()).toBe(near);
    expect(gaps()).toEqual([[(1024 - near) * h], [(1024 - near) * h]]);

    // Five view heights down: the rows from one height above to two below.
    wheel(5 * 600);
    const from = Math.floor((4 * 600) / h);
    const to = Math.ceil((7 * 600) / h);
    expect(heads()).toEqual(Array.from({ length: to - from }, (_, i) => from + i));
    expect(laneRows()).toBe(to - from);
    expect(gaps()).toEqual([
      [from * h, (1024 - to) * h],
      [from * h, (1024 - to) * h],
    ]);
  });

  it("keeps the head holding the focus, and the row a press began in, while the view scrolls away", () => {
    askedRows("manyTracks1024");
    const h = metrics.px("size.track");
    const shown = Math.ceil((22 * 600) / h) - Math.floor((19 * 600) / h);
    target.querySelector<HTMLElement>('[data-test=track-head][data-row="3"] button')!.focus();
    flushSync();
    // A press that is not a clip drag or a box select (those stop the wheel), in row 5.
    const lanes = target.querySelector(".lanes")!;
    lanes.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 1, clientY: 5 * h + 10 }));
    flushSync();
    wheel(20 * 600);
    expect(heads()).toContain(3);
    expect(heads()).not.toContain(4);
    expect(laneRows()).toBe(shown + 1);
    (document.activeElement as HTMLElement).blur();
    lanes.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 1 }));
    flushSync();
    expect(heads()).not.toContain(3);
    expect(heads()).toHaveLength(shown);
    expect(laneRows()).toBe(shown);
  });

  it("lets go of the row a press began in when the button is let go outside the rows", () => {
    askedRows("manyTracks1024");
    const h = metrics.px("size.track");
    const shown = Math.ceil((22 * 600) / h) - Math.floor((19 * 600) / h);
    target.querySelector(".lanes")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 1, clientY: 5 * h + 10 }));
    flushSync();
    wheel(20 * 600);
    expect(laneRows()).toBe(shown + 1);
    document.body.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 1 }));
    flushSync();
    expect(laneRows()).toBe(shown);
  });
});
