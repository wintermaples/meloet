// Round 14, songs of more tracks than the speed is promised for (docs/architecture.md 27-1): above 128 tracks the mixer builds only
// the strips near the view and the arrange only the clips of the rows near it (a song of 1024 took 93 s to show its mixer and 12 s
// to show itself). Up to 128 every strip and row is built, as before.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeScene } from "../src/bridge/fake";
import Arrange from "../src/components/Arrange.svelte";
import { rowsMeeting } from "../src/components/arrangeGeom";
import { inView, MANY_TRACKS, runsNear } from "../src/components/manyTracks";
import { metrics } from "../src/components/metrics.svelte";
import MixerStrips from "../src/components/mixer/MixerStrips.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../src/time/ticks";
import * as app from "./fake-app.svelte";
import { take } from "./pianoroll-fixture";

vi.mock("../src/state/app.svelte", () => import("./fake-app.svelte"));
const asked = new Set<number>();
vi.mock("../src/bridge", async (original) => ({
  ...(await original<typeof import("../src/bridge")>()),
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
  beforeEach(() => {
    app.reset();
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });

  function show(scene: string): HTMLElement {
    app.setState(fakeScene(scene)!.state);
    mounted = mount(MixerStrips, { target });
    flushSync();
    return target.querySelector<HTMLElement>("[data-test=mixer-view]")!;
  }
  /** jsdom lays nothing out: the view is given its width and place by hand. */
  function scrollTo(view: HTMLElement, left: number): void {
    Object.defineProperty(view, "clientWidth", { configurable: true, value: 1000 });
    Object.defineProperty(view, "scrollLeft", { configurable: true, value: left });
    view.dispatchEvent(new Event("scroll"));
    flushSync();
  }
  const trackStrips = () => [...target.querySelectorAll<HTMLElement>('[data-strip^="track-"]')];
  const numbers = () => trackStrips().map((s) => Number(s.querySelector("[data-test=mixer-head]")!.textContent!.trim().split(/\s+/)[0]));
  const pitch = () => metrics.px("size.strip") + 2 * metrics.px("space.1") + metrics.px("line.hair");

  it("up to 128 tracks builds every strip, with no gap", () => {
    show(`manyTracks${MANY_TRACKS}`);
    expect(trackStrips()).toHaveLength(MANY_TRACKS);
    expect(target.querySelector(".gap")).toBeNull();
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
    expect(target.querySelectorAll("[data-test=track-head]")).toHaveLength(1024);
  });
});
