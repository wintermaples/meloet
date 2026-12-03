// Warp (docs/architecture.md 27-6): the screen's arithmetic against Rust's table, where the onsets are drawn,
// the wave of a warped clip, the fake, the group 「ワープ」 of the panel, and a dragged onset.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command, WarpMarkerView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { fakeOnsets, fakeWarpCommand } from "../../../scenes";
import { clipBox, type LaneDims, type View } from "../../../src/geom/lanes";
import { audioDrag } from "../../../src/features/arrange/audioDrag.svelte";
import { waveArea } from "../../../src/features/arrange/audioClipGeom";
import { clipFrameAt, clipTickAt } from "../../../src/model/follow";
import * as W from "../../../src/features/arrange/wave";
import WarpMarks from "../../../src/features/arrange/WarpMarks.svelte";
import { clipOnsetMarks, magnet, markAt, markRects, MARK_OFF, MARK_ON, onGrid, timingOf, warpedFrameAt, warpedTickOf } from "../../../src/features/arrange/warp";
import { SNAP_GRIDS, warpUi } from "../../../src/state/warpUi.svelte";
import ClipPanel from "../../../src/features/params/ClipPanel.svelte";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import type { GlRect } from "../../../src/gl/slot";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import { mapOf } from "../../../src/time/bars";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import { atOf, besideOnset, srcAt, warpMoved, WARP_SPEED_MOST, type Marker } from "../../../src/time/warpMap";
// Written by `cargo test -p meloet-protocol` from the model's map and its dragged markers.
import table from "../../fixtures/warp-table.json";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const markersOf = (pairs: number[][]): Marker[] => pairs.map(([src, at]) => ({ src: src!, at: at! }));

describe("the map of the warp markers", () => {
  it("is Rust's at every place of the table, both ways", () => {
    expect(table.maps).toHaveLength(5);
    for (const { markers, samples } of table.maps) {
      const list = markersOf(markers);
      for (const [x, src, at] of samples as [number, number, number][]) {
        expect(srcAt(list, x), `${JSON.stringify(markers)} ${x}`).toBeCloseTo(src, 9);
        expect(atOf(list, x), `${JSON.stringify(markers)} ${x}`).toBeCloseTo(at, 9);
      }
    }
  });

  it("a dragged marker lands where Rust puts it, to the frame, and cannot be where Rust says it cannot", () => {
    expect(table.moves).toHaveLength(5 * 7 * 10);
    let moved = 0;
    for (const { markers, move, result } of table.moves) {
      const got = warpMoved(markersOf(markers), move);
      expect(got === null ? null : got.map((m) => [m.src, m.at]), `${JSON.stringify(markers)} ${JSON.stringify(move)}`).toEqual(result);
      if (result) moved++;
    }
    expect(moved).toBeGreaterThan(100);
  });

  it("no markers: nothing moves; a drag holds its neighbours and stops at twice and half the speed", () => {
    expect(srcAt([], 123.5)).toBe(123.5);
    expect(atOf([], -4)).toBe(-4);
    const got = warpMoved([], { src: 2000, at: 2300, before: 1000, after: 3000 })!;
    expect(got).toEqual([
      { src: 1000, at: 1000 },
      { src: 2000, at: 2300 },
      { src: 3000, at: 3000 },
    ]);
    expect(srcAt(got, 999)).toBe(999);
    expect(srcAt(got, 2300)).toBe(2000);
    expect(WARP_SPEED_MOST).toBe(2);
    expect(warpMoved([], { src: 2000, at: 0, before: 1000, after: 3000 })![1]!.at).toBe(1500);
    expect(warpMoved([], { src: 2000, at: 9e9, before: 1000, after: 3000 })![1]!.at).toBe(2500);
    // The markers given are not changed.
    const mine: Marker[] = [{ src: 1500, at: 1600 }];
    warpMoved(mine, { src: 2000, at: 1700, before: 1000, after: 3000 });
    expect(mine).toEqual([{ src: 1500, at: 1600 }]);
  });

  it("the onsets beside one, and the ends of the take where there is none", () => {
    expect(besideOnset([100, 500, 900], 500, 0, 2000)).toEqual({ before: 100, after: 900 });
    expect(besideOnset([100, 500, 900], 100, 0, 2000)).toEqual({ before: 0, after: 500 });
    expect(besideOnset([100, 500, 900], 900, 40, 2000)).toEqual({ before: 500, after: 2040 });
    expect(besideOnset([100, 500, 900], 501, 0, 2000)).toBeNull();
  });
});

/** The clip of the scene `warp`: a file brought in (44.1 kHz, not following) over bars 5 and 6 of a song at 96. */
function warpScene(name = "warp"): { state: AppState; clip: ClipView; onsets: number[] } {
  const state = fakeScene(name)!.state;
  const clip = state.song.tracks.flatMap((t) => t.clips).find((c) => c.audio !== null)!;
  const sel = state.params.selected;
  const onsets = sel?.kind === "clip" && sel.warp ? sel.warp.onsets : [];
  return { state, clip, onsets };
}

describe("where a warped clip's audio and onsets are", () => {
  const V: View = { pxPerTick: 0.02, scrollX: 4 * BAR * 0.02 - 10, width: 800 };

  it("ticks and frames go both ways, for a clip that follows the tempo and one that does not", () => {
    const { state, clip } = warpScene();
    const map = mapOf(state.timeline);
    const free = timingOf(clip);
    expect(free.source).toBeNull();
    for (const tick of [4 * BAR, 4 * BAR + 333, 6 * BAR]) {
      expect(clipTickAt(map, null, free, clipFrameAt(map, null, free, tick))).toBeCloseTo(tick, 6);
    }
    const following = timingOf(fakeScene("stretch")!.state.song.tracks.flatMap((t) => t.clips).find((c) => c.audio !== null)!);
    expect(following.source).not.toBeNull();
    for (const tick of [4 * BAR, 5 * BAR + 77]) {
      expect(clipTickAt(map, following.source, following, clipFrameAt(map, following.source, following, tick))).toBeCloseTo(tick, 6);
    }
  });

  it("an onset moved by a marker is drawn, and heard, at the marker's place", () => {
    const { state, clip, onsets } = warpScene();
    const map = mapOf(state.timeline);
    const t = timingOf(clip);
    const late = onsets[1]!;
    const line = 4 * BAR + TPQ / 2;
    expect(warpedTickOf(map, t.source, t, [], late)).toBeGreaterThan(line + 50);
    const at = Math.round(clipFrameAt(map, t.source, t, line));
    const moved = warpMoved([], { src: late, at, ...besideOnset(onsets, late, 0, clip.audio!.frames)! })!;
    expect(warpedTickOf(map, t.source, t, moved, late)).toBeCloseTo(line, 0);
    expect(warpedFrameAt(map, t.source, t, moved, line)).toBeCloseTo(late, 0);
    // The onsets beside it are where they were.
    for (const other of [onsets[0]!, onsets[2]!]) {
      expect(warpedTickOf(map, t.source, t, moved, other)).toBeCloseTo(warpedTickOf(map, t.source, t, [], other), 6);
    }
  });

  it("on the grid an onset is accent, off it gray.10; only those inside the clip and the view are marks", () => {
    const { state, clip, onsets } = warpScene();
    const map = mapOf(state.timeline);
    const marks = clipOnsetMarks(map, V, clip, onsets, [], TPQ / 2);
    expect(marks.length).toBe(onsets.length);
    expect(marks.map((m) => m.onGrid)).toEqual(onsets.map((_, i) => [0, 2, 4, 5].includes(i % 7)));
    expect(marks[0]!.x).toBeCloseTo(10, 6);
    const area = waveArea({ trackH: 160, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 }, { x0: 10, x1: 317, y0: 3, y1: 156 });
    const rects: GlRect[] = [];
    markRects(rects, area, marks, 1);
    expect(rects.every((r) => r.w === 1 && r.y === area.top && r.h === area.bottom - area.top)).toBe(true);
    expect(rects.filter((r) => r.color === MARK_ON).length).toBe(marks.filter((m) => m.onGrid && m.x >= area.x0).length);
    expect(rects.some((r) => r.color === MARK_OFF)).toBe(true);
    expect([MARK_ON, MARK_OFF]).toEqual(["color.accent", "color.gray.10"]);
    // Scrolled away: no marks.
    expect(clipOnsetMarks(map, { ...V, scrollX: 20 * BAR * V.pxPerTick }, clip, onsets, [], TPQ / 2)).toEqual([]);
    // The nearest mark within reach.
    expect(markAt(marks, marks[2]!.x + 2, 3)).toBe(marks[2]);
    expect(markAt(marks, marks[2]!.x + 4, 3)).toBeNull();
  });

  it("a tick is on the grid within a hundredth of a quarter note, and sticks to a line that is near", () => {
    const map = mapOf({ tempoBpm: 120, meterNum: 4, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
    expect(onGrid(map, 960 + 19, 960)).toBe(true);
    expect(onGrid(map, 960 + 20, 960)).toBe(false);
    expect(onGrid(map, 1920 - 5, 480)).toBe(true);
    expect(magnet(map, 1000, 960, 50)).toBe(960);
    expect(magnet(map, 1011, 960, 50)).toBe(1011);
    expect(magnet(map, 1900, 960, 50)).toBe(1920);
    expect(SNAP_GRIDS.map((g) => [g.division, g.ticks])).toEqual([
      [4, 1920],
      [8, 960],
      [16, 480],
    ]);
  });

  it("the grid's lines are those the piano roll draws: counted again from the head of each time signature, as core snaps onsets", () => {
    // One bar of 2/4, then 4/4; a grid of a 4/4 bar. Lines: 0, the 4/4 head 2·TPQ, then every 4·TPQ from it.
    const twoThenFour = mapOf({ tempoBpm: 120, meterNum: 2, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [{ bar: 1, meterNum: 4, meterDen: 4 }] });
    expect(onGrid(twoThenFour, 2 * TPQ, BAR)).toBe(true);
    expect(onGrid(twoThenFour, 2 * TPQ + BAR, BAR)).toBe(true);
    expect(onGrid(twoThenFour, BAR, BAR)).toBe(false);
    expect(onGrid(twoThenFour, 2 * BAR, BAR)).toBe(false);
    expect(magnet(twoThenFour, BAR + 2 * TPQ - 40, BAR, 50)).toBe(BAR + 2 * TPQ);
    expect(magnet(twoThenFour, BAR + 30, BAR, 50)).toBe(BAR + 30);
    // One bar of 3/8, then 4/4, a grid of a quarter: the quarters of the 4/4 begin at 3/8 of a whole.
    const threeEighths = mapOf({ tempoBpm: 120, meterNum: 3, meterDen: 8, headRamp: false, tempoPoints: [], meterChanges: [{ bar: 1, meterNum: 4, meterDen: 4 }] });
    const head = (3 * TPQ) / 2;
    expect(onGrid(threeEighths, head + TPQ, TPQ)).toBe(true);
    expect(onGrid(threeEighths, 2 * TPQ, TPQ)).toBe(false);
    expect(magnet(threeEighths, 2 * TPQ + 10, TPQ, 50)).toBe(2 * TPQ + 10);
    expect(magnet(threeEighths, head + TPQ + 10, TPQ, 50)).toBe(head + TPQ);
    // Between the last quarter of the 3/8 bar and the 4/4 head, which is nearer.
    expect(magnet(threeEighths, head - 30, TPQ, 50)).toBe(head);
  });

  it("the wave reads the file through the markers and is cut at each of them", () => {
    const { state, clip, onsets } = warpScene();
    const map = mapOf(state.timeline);
    const plain = W.waveClipOf(clip)!;
    expect(plain.timing.warp).toEqual([]);
    const late = onsets[1]!;
    const at = Math.round(clipFrameAt(map, null, plain.timing, 4 * BAR + TPQ / 2));
    const warp = warpMoved([], { src: late, at, ...besideOnset(onsets, late, 0, clip.audio!.frames)! })!;
    const warped = W.waveClipOf({ ...clip, audio: { ...clip.audio!, warp } })!;
    expect(W.frameAtTick(map, warped.timing, 4 * BAR + TPQ / 2)).toBeCloseTo(late, 0);
    expect(W.frameAtTick(map, warped.timing, 5 * BAR)).toBeCloseTo(W.frameAtTick(map, plain.timing, 5 * BAR), 6);
    // A drag's markers win over the clip's own.
    const dragged = W.waveClipOf(clip, { clip: clip.id, warp })!;
    expect(dragged.timing.warp).toBe(warp);
    // Not warped: one straight part. Warped: a cut at each of the three markers.
    const frame = (t: W.WaveTiming) => (tick: number) => W.frameAtTick(map, t, tick);
    expect(W.warpedParts(map, plain.timing, frame(plain.timing), 4 * BAR, 6 * BAR, 1)).toEqual([4 * BAR, 6 * BAR]);
    const cuts = W.warpedParts(map, warped.timing, frame(warped.timing), 4 * BAR, 6 * BAR, 1);
    expect(cuts).toHaveLength(4);
    expect(cuts[1]).toBeCloseTo(4 * BAR + TPQ / 2, 0);
    for (let i = 0; i + 1 < cuts.length; i++) {
      const [a, b] = [cuts[i]!, cuts[i + 1]!];
      const mid = (a + b) / 2;
      expect(frame(warped.timing)(mid)).toBeCloseTo((frame(warped.timing)(a) + frame(warped.timing)(b)) / 2, 3);
    }
  });
});

describe("the fake", () => {
  const selectedWarp = (s: AppState) => (s.params.selected?.kind === "clip" ? s.params.selected.warp : null);

  it("its onsets are eighth notes of the song's tempo, some a little off, inside the audio", () => {
    const onsets = fakeOnsets({ firstFrame: 0, frames: 5 * 44100, sampleRate: 44100 }, 96);
    expect(onsets).toHaveLength(16);
    expect(onsets[0]).toBe(0);
    expect(onsets[2]).toBe(Math.round(2 * 13781.25));
    expect(onsets[1]! - 13781.25).toBeCloseTo(0.04 * 44100, 0);
    expect(onsets.every((o, i) => i === 0 || o > onsets[i - 1]!)).toBe(true);
  });

  it("「ワープ」 on and off, a dragged onset as one step with a new take, 「頭を拍に寄せる」 and 「ワープを消す」", () => {
    let state = fakeScene("stretchNoTempo")!.state;
    const fake = {
      send(command: Command): void {
        for (const c of fakeWarpCommand(state, command) ?? []) state = { ...state, [c.section]: c.value };
      },
    };
    const clipOf = () => state.song.tracks.flatMap((t) => t.clips).find((c) => c.audio !== null)!;
    expect(selectedWarp(state)).toBeNull();
    fake.send({ type: "showWarp", on: true });
    const warp = selectedWarp(state)!;
    expect(warp).toMatchObject({ state: "ready", take: clipOf().takeId, tempoGuessCenti: 9600 });

    const steps = state.song.undoCount;
    const before = clipOf().takeId;
    fake.send({ type: "moveWarpMarker", clip: clipOf().id, take: before, onset: warp.onsets[1]!, tick: 4 * BAR + TPQ / 2 });
    expect(state.song.undoCount).toBe(steps + 1);
    expect(clipOf().takeId).not.toBe(before);
    expect(clipOf().audio!.warp.map((m) => m.src)).toEqual([warp.onsets[0], warp.onsets[1], warp.onsets[2]]);
    expect(selectedWarp(state)!.take).toBe(clipOf().takeId);
    // The old take, an onset that is none: nothing.
    fake.send({ type: "moveWarpMarker", clip: clipOf().id, take: before, onset: warp.onsets[3]!, tick: 4 * BAR + TPQ });
    fake.send({ type: "moveWarpMarker", clip: clipOf().id, take: clipOf().takeId, onset: 7, tick: 4 * BAR + TPQ });
    expect(state.song.undoCount).toBe(steps + 1);

    fake.send({ type: "snapOnsets", clip: clipOf().id, take: clipOf().takeId, grid: TPQ / 2 });
    expect(state.song.undoCount).toBe(steps + 2);
    const map = mapOf(state.timeline);
    const t = timingOf(clipOf());
    for (const onset of warp.onsets.slice(1, -1)) {
      expect(onGrid(map, warpedTickOf(map, t.source, t, clipOf().audio!.warp, onset), TPQ / 2), `${onset}`).toBe(true);
    }
    fake.send({ type: "clearWarp", clip: clipOf().id, take: clipOf().takeId });
    expect(clipOf().audio!.warp).toEqual([]);
    expect(state.song.undoCount).toBe(steps + 3);
    fake.send({ type: "showWarp", on: false });
    expect(selectedWarp(state)).toBeNull();
  });

  it("「頭を拍に寄せる」 puts the onsets on the screen's lines, counted again from the head of each time signature", () => {
    // One bar of 3/8 before the 4/4: the quarters of the 4/4 begin at 3/8 of a whole, not at the song's head.
    let state = structuredClone(fakeScene("stretchNoTempo")!.state);
    state.timeline.meterNum = 3;
    state.timeline.meterDen = 8;
    state.timeline.meterChanges = [{ bar: 1, meterNum: 4, meterDen: 4 }];
    const send = (command: Command) => {
      for (const c of fakeWarpCommand(state, command) ?? []) state = { ...state, [c.section]: c.value };
    };
    const clipOf = () => state.song.tracks.flatMap((t) => t.clips).find((c) => c.audio !== null)!;
    send({ type: "showWarp", on: true });
    send({ type: "snapOnsets", clip: clipOf().id, take: clipOf().takeId, grid: TPQ });
    const map = mapOf(state.timeline);
    const t = timingOf(clipOf());
    const inner = clipOf().audio!.warp.slice(1, -1);
    expect(inner.length).toBeGreaterThan(2);
    for (const m of inner) expect(onGrid(map, warpedTickOf(map, t.source, t, clipOf().audio!.warp, m.src), TPQ), `${m.src}`).toBe(true);
  });

  it("the scenes: found, still looked for, and snapped", () => {
    expect(selectedWarp(warpScene().state)).toMatchObject({ state: "ready" });
    expect(selectedWarp(warpScene("warpListening").state)).toMatchObject({ state: "listening", onsets: [], tempoGuessCenti: null });
    const snapped = warpScene("warpSnapped");
    expect(snapped.clip.audio!.warp.length).toBeGreaterThan(8);
    expect(fakeWarpCommand(snapped.state, { type: "undo" } as Command)).toBeNull();
  });
});

describe("the group 「ワープ」 of the panel", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    warpUi.grid = TPQ / 2;
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });
  function show(state: AppState): void {
    app.setState(state);
    const sel = state.params.selected;
    if (sel?.kind !== "clip") throw new Error("no clip in the panel");
    mounted = mount(ClipPanel, { target, props: { sel } });
    flushSync();
  }
  const q = (test: string) => target.querySelector<HTMLElement>(`[data-test=${test}]`);
  const press = (test: string) => {
    q(test)!.click();
    flushSync();
  };
  const sentOf = (type: Command["type"]) => app.sent.filter((c) => c.type === type);

  it("off: only the switch, which turns it on", () => {
    show(fakeScene("stretchNoTempo")!.state);
    expect(q("clip-warp")!.textContent).toContain("音の頭を見せる");
    expect(q("clip-switch-warp")!.getAttribute("aria-checked")).toBe("false");
    expect(q("clip-onsets")).toBeNull();
    expect(q("clip-snap")).toBeNull();
    press("clip-switch-warp");
    expect(app.sent.at(-1)).toEqual({ type: "showWarp", on: true });
  });

  it("on: how many onsets, the tempo they suggest, the grid, 「頭を拍に寄せる」 and 「ワープを消す」", () => {
    const { state, clip } = warpScene();
    show(state);
    expect(q("clip-switch-warp")!.getAttribute("aria-checked")).toBe("true");
    expect(q("clip-onsets")!.textContent).toContain("音の頭");
    expect(q("clip-onsets")!.textContent).toContain("16 個");
    expect(q("clip-tempo-guess")!.textContent).toContain("テンポの見立て");
    expect(q("clip-tempo-guess")!.textContent).toContain("96.00");
    expect(q("clip-snap")!.textContent!.trim()).toBe("頭を拍に寄せる");
    expect(["4", "8", "16"].map((d) => q(`clip-snap-grid-${d}`)!.textContent!.trim())).toEqual(["1/4", "1/8", "1/16"]);
    expect(q("clip-snap-grid-8")!.classList.contains("on")).toBe(true);
    press("clip-snap");
    expect(app.sent.at(-1)).toEqual({ type: "snapOnsets", clip: clip.id, take: clip.takeId, grid: 960 });
    press("clip-snap-grid-16");
    expect(warpUi.grid).toBe(480);
    expect(q("clip-snap-grid-16")!.classList.contains("on")).toBe(true);
    press("clip-snap");
    expect(app.sent.at(-1)).toMatchObject({ type: "snapOnsets", grid: 480 });
    // Nothing to take away yet.
    expect((q("clip-warp-clear") as HTMLButtonElement).disabled).toBe(true);
    press("clip-switch-warp");
    expect(app.sent.at(-1)).toEqual({ type: "showWarp", on: false });
  });

  it("while the onsets are looked for nothing can be snapped; with markers 「ワープを消す」 takes them away", () => {
    show(warpScene("warpListening").state);
    expect(q("clip-onsets")!.textContent).toContain("さがしています");
    expect(q("clip-tempo-guess")!.textContent).toContain("—");
    expect((q("clip-snap") as HTMLButtonElement).disabled).toBe(true);
    unmount(mounted!);
    const { state, clip } = warpScene("warpSnapped");
    show(state);
    expect((q("clip-warp-clear") as HTMLButtonElement).disabled).toBe(false);
    press("clip-warp-clear");
    expect(sentOf("clearWarp")).toEqual([{ type: "clearWarp", clip: clip.id, take: clip.takeId }]);
  });

  it("every new text has its English, and the three steps have names", () => {
    const keys = ["clipParams.groupWarp", "clipParams.snapOnsets", "clipParams.tempoGuess", "clipParams.onsets", "clipParams.warpShow", "clipParams.onsetsCount", "clipParams.onsetsListening", "clipParams.clearWarp", "msg.warpDragging"];
    for (const k of keys) {
      expect((texts as Record<string, unknown>)[k], k).toBeTruthy();
      expect((enTexts as Record<string, unknown>)[k], k).toBeTruthy();
    }
    for (const k of ["warpAudio", "snapOnsets", "clearWarp"] as const) {
      expect(stepNames[k].text).toBeTruthy();
      expect(enStepNames[k]).toBeTruthy();
    }
  });
});

describe("an onset dragged in the arrange", () => {
  const D: LaneDims = { trackH: 160, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 };
  const V: View = { pxPerTick: 0.02, scrollX: 4 * BAR * 0.02 - 10, width: 800 };
  let mounted: Record<string, unknown> | null = null;
  let lanes: HTMLElement;
  let scene: ReturnType<typeof warpScene>;
  let row = 0;

  beforeEach(() => {
    app.reset();
    warpUi.grid = TPQ / 2;
    audioDrag.now = null;
    lanes = document.createElement("div");
    document.body.append(lanes);
    scene = warpScene();
    app.setState(scene.state);
    row = scene.state.song.tracks.findIndex((t) => t.clips.some((c) => c.id === scene.clip.id));
    mounted = mount(WarpMarks, { target: lanes, props: { view: V, dims: D, tracks: scene.state.song.tracks, busy: false } });
    flushSync();
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    lanes.remove();
    audioDrag.now = null;
    dragReading.text = null;
  });

  const area = () => waveArea(D, clipBox(V, D, row, scene.clip.start, scene.clip.end));
  const marks = (markers: readonly WarpMarkerView[] = scene.clip.audio!.warp) => clipOnsetMarks(mapOf(scene.state.timeline), V, scene.clip, scene.onsets, markers, warpUi.grid);
  function pointer(type: string, x: number, y: number): void {
    lanes.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, buttons: type === "pointerup" ? 0 : 1 }));
    flushSync();
  }
  const moves = () => app.sent.filter((c) => c.type === "moveWarpMarker");

  it("only the screen moves first; release sends one intent; the start is a gray.7 line", () => {
    const late = marks()[1]!;
    const y = (area().top + area().bottom) / 2;
    expect(late.onGrid).toBe(false);
    pointer("pointerdown", late.x, y);
    // To a little left of the eighth-note line: it sticks to the line.
    const line = (4 * BAR + TPQ / 2) * V.pxPerTick - V.scrollX;
    pointer("pointermove", line - 2, y);
    expect(moves()).toHaveLength(0);
    const now = audioDrag.now!;
    expect(now.clip).toBe(scene.clip.id);
    expect(now.warp!.map((m) => m.src)).toEqual([scene.onsets[0], scene.onsets[1], scene.onsets[2]]);
    const dragged = marks(now.warp!)[1]!;
    expect(dragged.x).toBeCloseTo(line, 1);
    expect(dragged.onGrid).toBe(true);
    expect(dragReading.text).toBe("ドラム の音の頭 5. 1. 0960（ドラッグ中）・ 離すと決まります ・ やめるには Esc");
    const origin = lanes.querySelector<HTMLElement>("[data-test=warp-origin]")!;
    expect(origin.style.left).toBe(`${Math.round(late.x)}px`);

    pointer("pointerup", line - 2, y);
    const sent = moves();
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ type: "moveWarpMarker", clip: scene.clip.id, take: scene.clip.takeId, onset: scene.onsets[1] });
    expect((sent[0] as { tick: number }).tick).toBeCloseTo(4 * BAR + TPQ / 2, 0);
    expect(dragReading.text).toBeNull();
    expect(lanes.querySelector("[data-test=warp-origin]")).toBeNull();
  });

  it("Esc gives the drag up; a press without a move, and a press away from every onset, send nothing", () => {
    const late = marks()[1]!;
    const y = (area().top + area().bottom) / 2;
    pointer("pointerdown", late.x, y);
    pointer("pointermove", late.x - 30, y);
    expect(audioDrag.now).not.toBeNull();
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(audioDrag.now).toBeNull();
    pointer("pointerup", late.x - 30, y);
    pointer("pointerdown", late.x, y);
    pointer("pointerup", late.x, y);
    const between = (marks()[1]!.x + marks()[2]!.x) / 2;
    pointer("pointerdown", between, y);
    pointer("pointermove", between + 20, y);
    pointer("pointerup", between + 20, y);
    // In the strip of the fade handles the onsets are not held.
    pointer("pointerdown", late.x, area().top + 2);
    pointer("pointermove", late.x - 20, area().top + 2);
    pointer("pointerup", late.x - 20, area().top + 2);
    expect(moves()).toHaveLength(0);
    expect(audioDrag.now).toBeNull();
  });

  it("a drag far past the next onset stops where the audio would be twice as fast", () => {
    const late = marks()[1]!;
    const y = (area().top + area().bottom) / 2;
    pointer("pointerdown", late.x, y);
    pointer("pointermove", late.x + 500, y);
    const [, moved, next] = audioDrag.now!.warp!;
    expect(next!.at - moved!.at).toBe(Math.ceil((next!.src - moved!.src) / 2));
    pointer("pointerup", late.x + 500, y);
    expect(moves()).toHaveLength(1);
  });
});
