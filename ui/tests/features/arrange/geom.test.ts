// Shape math of the arrange (arrangeGeom.ts, geom/lanes.ts, geom/ruler.ts, the bars of time/bars.ts). Clip pictures, how tags show, ruler drag → command, page turning, overview.
import { describe, expect, it } from "vitest";
import { NO_SENDS_PRE, sendsOf } from "../../../src/bridge/sends";
import type { TrackView } from "../../../src/bridge";
import * as G from "../../../src/features/arrange/arrangeGeom";
import * as Lanes from "../../../src/geom/lanes";
import * as Ruler from "../../../src/geom/ruler";
import * as TimeBars from "../../../src/time/bars";
import type { GlRect } from "../../../src/gl/slot";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import { TempoMap } from "../../../src/time/tempoMap";

const BAR = 4 * TPQ;
/** 1 bar is 64 px (100 %, mock.arrange.bar). */
const view = (scrollX = 0, width = 1000): Lanes.View => ({
  pxPerTick: 64 / BAR,
  scrollX,
  width,
});
const dims: Lanes.LaneDims = {
  trackH: 64,
  inset: 3,
  hair: 1,
  mark: 2,
  nameH: 16,
  pad: 4,
  noteH: 2,
};

const clip = (id: number, fromBar: number, toBar: number, takes = 1) => ({
  id,
  name: `c${id}`,
  start: (fromBar - 1) * BAR,
  end: (toBar - 1) * BAR,
  take: 1,
  takes,
  takeId: 100 + id,
  takeOffset: 0,
  noteCount: 0,
  audio: null,
  comp: [],
});
const track = (number: number, clips: ReturnType<typeof clip>[], color = number): TrackView => ({
  id: number,
  number,
  name: "ピアノ",
  color,
  muted: false,
  soloed: false,
  kind: { kind: "keys" },
  sound: { kind: "builtin", instrument: "sine" },
  standIn: null,
  drumKeys: null,
  keyNames: null,
  gainDb: 0,
  pan: 0,
  sends: sendsOf(null, null),
  sendDefaults: sendsOf(null, null),
  sendsPre: [...NO_SENDS_PRE],
  output: { kind: "master" },
  slots: [null, null, null, null],
  lanes: [],
  clips,
  arp: { on: false, shape: "up", rate: "sixteenth", triplet: false, octaves: 1, hold: false },
  monitorEffects: null,
  voice: null,
  keysIn: null,
  freeze: null,
});

describe("clip picture (spec 2 (Clip), mock Main)", () => {
  it("box: inset above and below inside the row. Down to just above the bottom line (line.hair)", () => {
    expect(Lanes.clipBox(view(), dims, 1, 4 * BAR, 8 * BAR)).toEqual({
      x0: 256,
      x1: 512,
      y0: 67,
      y1: 124,
    });
    expect(Lanes.clipBox(view(64), dims, 0, 0, BAR)).toEqual({
      x0: -64,
      x1: 0,
      y0: 3,
      y1: 60,
    });
  });

  it("normal: border gray.6, top edge line.mark in the track color, face gray.4", () => {
    const out: GlRect[] = [];
    G.paintClip(out, view(), dims, Lanes.clipBox(view(), dims, 0, 0, BAR), G.CLIP_PLAIN("color.track.1"), []);
    expect(out).toEqual([
      { x: 0, y: 3, w: 64, h: 57, color: "color.gray.6" },
      { x: 0, y: 3, w: 64, h: 2, color: "color.track.1" },
      { x: 1, y: 5, w: 62, h: 54, color: "color.gray.4" },
    ]);
  });

  it("selected: border and top edge accent. Recording: border, top edge and contents rec", () => {
    expect(G.CLIP_SELECTED).toEqual({
      frame: "color.accent.ink",
      top: "color.accent.ink",
      note: "color.gray.8",
    });
    expect(G.CLIP_RECORDING).toEqual({
      frame: "color.rec",
      top: "color.rec",
      note: "color.rec",
    });
    expect(Lanes.trackColor({ color: 7 })).toBe("color.track.2");
  });

  it("notes: below the name line, in the key range of that take. Higher keys on top. Length across", () => {
    const out: GlRect[] = [];
    const notes = [
      { start: 0, length: TPQ, key: 60 },
      { start: 2 * TPQ, length: TPQ / 2, key: 72 },
      { start: 3 * TPQ, length: 2 * TPQ, key: 66 },
    ];
    G.paintClip(out, view(), dims, Lanes.clipBox(view(), dims, 0, 0, BAR), G.CLIP_PLAIN("color.track.1"), notes);
    const drawn = out.slice(3);
    // top is 3 + 2 + 16 + 4 = 25, bottom is 60 − 1 − 4 − 2 = 53.
    expect(drawn).toEqual([
      { x: 1, y: 53, w: 15, h: 2, color: "color.gray.8" },
      { x: 32, y: 25, w: 8, h: 2, color: "color.gray.8" },
      { x: 48, y: 39, w: 15, h: 2, color: "color.gray.8" },
    ]);
  });

  it("muted track: only the inside lines gray.7. Border, color strip and background stay (even when selected)", () => {
    const notes = [{ start: 0, length: TPQ, key: 60 }];
    for (const colors of [G.CLIP_PLAIN("color.track.1"), G.CLIP_SELECTED]) {
      const plain: GlRect[] = [];
      const muted: GlRect[] = [];
      G.paintClip(plain, view(), dims, Lanes.clipBox(view(), dims, 0, 0, BAR), colors, notes);
      G.paintClip(muted, view(), dims, Lanes.clipBox(view(), dims, 0, 0, BAR), G.clipColorsFor(colors, true), notes);
      expect(muted.slice(0, 3)).toEqual(plain.slice(0, 3));
      expect(muted.slice(3).map((r) => r.color)).toEqual(["color.gray.7"]);
      expect(G.clipColorsFor(colors, false)).toBe(colors);
    }
  });

  it("nothing is drawn outside the visible width, and edges that go outside have no border. With only one key, the middle", () => {
    const out: GlRect[] = [];
    G.paintClip(
      out,
      view(128, 200),
      dims,
      Lanes.clipBox(view(128, 200), dims, 0, 0, 8 * BAR),
      G.CLIP_PLAIN("color.track.1"),
      [
        { start: 0, length: 100, key: 60 },
        { start: 4 * BAR, length: TPQ, key: 60 },
      ],
    );
    expect(out[0]).toEqual({
      x: -1,
      y: 3,
      w: 202,
      h: 57,
      color: "color.gray.6",
    });
    expect(out[2]).toEqual({
      x: -1,
      y: 5,
      w: 202,
      h: 54,
      color: "color.gray.4",
    });
    expect(out.slice(3)).toEqual([{ x: 128, y: 39, w: 16, h: 2, color: "color.gray.8" }]);
  });

  it("take notes start from clip.start + takeOffset. Notes outside the clip are dropped", () => {
    const take = {
      starts: [0, 2 * TPQ, 9 * TPQ],
      lengths: [TPQ, TPQ, TPQ],
      keys: [60, 62, 64],
    };
    const shapes = G.takeShapes({ start: BAR, end: 2 * BAR, takeOffset: -2 * TPQ }, take);
    expect(shapes).toEqual([{ start: BAR, length: TPQ, key: 62 }]);
  });

  it("notes being recorded: held keys (length null) go up to the current position", () => {
    const live = [
      { lap: 0, index: 0, key: 60, velocity: 80, start: 100, length: 50 },
      { lap: 0, index: 1, key: 64, velocity: 80, start: 300, length: null },
    ];
    expect(G.liveShapes(live, 500)).toEqual([
      { start: 100, length: 50, key: 60 },
      { start: 300, length: 200, key: 64 },
    ]);
    // when drawing only the growing end: notes that ended before it are not made into shapes.
    expect(G.liveShapes(live, 500, 200)).toEqual([{ start: 300, length: 200, key: 64 }]);
  });
});

describe("take tag (spec 2 (Take mark and switch))", () => {
  it("no tag with one take. 「2/3」 with two or more. Under width 28, only a 6×6 square", () => {
    expect(G.takeMark({ takes: 1 }, 10, 28)).toBe("none");
    expect(G.takeMark({ takes: 3 }, 28, 28)).toBe("tag");
    expect(G.takeMark({ takes: 3 }, 27.5, 28)).toBe("square");
  });
});

describe("ruler drag → command (the owner's decision: the loop is a ruler drag)", () => {
  const v = view();

  it("the bar line number is the nearest line. Even when scrolled", () => {
    expect(Ruler.barLineAt(v, 250, BAR)).toBe(5);
    expect(Ruler.barLineAt(v, 290, BAR)).toBe(6);
    expect(Ruler.barLineAt(view(640), 10, BAR)).toBe(11);
    expect(Ruler.barLineAt(v, -50, BAR)).toBe(1);
  });

  it("new drag: from the line where it was pressed to the current line. Also backwards, and at least 1 bar", () => {
    const d = Ruler.startRulerDrag(v, 256, BAR, null, 8);
    expect(d).toEqual({ kind: "range", anchor: 5 });
    expect(Ruler.dragRange(d, v, 512, BAR)).toEqual({ from: 5, to: 9 });
    expect(Ruler.dragRange(d, v, 130, BAR)).toEqual({ from: 3, to: 5 });
    expect(Ruler.dragRange(d, v, 270, BAR)).toEqual({ from: 5, to: 6 });
    expect(Ruler.dragRange(d, v, 245, BAR)).toEqual({ from: 4, to: 5 });
  });

  it("pressing near an edge of the range moves that edge", () => {
    const loop = { from: 5, to: 9 };
    const right = Ruler.startRulerDrag(v, 515, BAR, loop, 8);
    expect(right).toEqual({ kind: "edge", fixed: 5 });
    expect(Ruler.dragRange(right, v, 704, BAR)).toEqual({ from: 5, to: 12 });
    const left = Ruler.startRulerDrag(v, 250, BAR, loop, 8);
    expect(left).toEqual({ kind: "edge", fixed: 9 });
    expect(Ruler.dragRange(left, v, 64, BAR)).toEqual({ from: 2, to: 9 });
    expect(Ruler.startRulerDrag(v, 384, BAR, loop, 8)).toEqual({
      kind: "range",
      anchor: 7,
    });
  });

  it("on release: setLoop if it moved, locate if only pressed (no snap when step is null)", () => {
    const d = Ruler.startRulerDrag(v, 256, BAR, null, 8);
    expect(Ruler.rulerCommand(d, v, 256, 512, BAR, 4, BAR)).toEqual({
      type: "setLoop",
      fromBar: 5,
      toBar: 9,
    });
    expect(Ruler.rulerCommand(d, v, 300, 302, BAR, 4, null)).toEqual({
      type: "locate",
      tick: (300 * BAR) / 64,
    });
    expect(Ruler.rulerCommand(d, view(64), 0, 0, BAR, 4, null)).toEqual({
      type: "locate",
      tick: BAR,
    });
  });

  it("locate on a press snaps to the lines shown on the ruler: the nearer bar start, beats when zoomed in", () => {
    const d = Ruler.startRulerDrag(v, 256, BAR, null, 8);
    // 300 px is 300 / 64 bars. With bar steps, the nearer of the start of bar 5 (4 * BAR) and the start of bar 6 (5 * BAR).
    expect(Ruler.rulerCommand(d, v, 300, 300, BAR, 4, BAR)).toEqual({ type: "locate", tick: 5 * BAR });
    expect(Ruler.rulerCommand(d, v, 300, 300, BAR, 4, TPQ)).toEqual({ type: "locate", tick: 19 * TPQ });
    expect(Ruler.rulerCommand(d, v, 300, 300, BAR, 4, 2 * BAR)).toEqual({ type: "locate", tick: 4 * BAR });
  });

  it("snap step: usually 1 bar, every numbered bar when numbers are skipped, a beat when one beat is wider than the gap between numbers", () => {
    expect(Ruler.rulerStep(64, BAR, TPQ, 1, 32)).toBe(BAR);
    expect(Ruler.rulerStep(16, BAR, TPQ, 2, 32)).toBe(2 * BAR);
    expect(Ruler.rulerStep(8, BAR, TPQ, 4, 32)).toBe(4 * BAR);
    expect(Ruler.rulerStep(127, BAR, TPQ, 1, 32)).toBe(BAR);
    expect(Ruler.rulerStep(128, BAR, TPQ, 1, 32)).toBe(TPQ);
    // in 6/8 one beat is an eighth note (TPQ / 2).
    expect(Ruler.rulerStep(192, 3 * TPQ, TPQ / 2, 1, 32)).toBe(TPQ / 2);
  });

  it("beat lines are drawn under the same condition as the ruler snapping to beats", () => {
    for (const [barPx, perBar, perBeat] of [[127, BAR, TPQ], [128, BAR, TPQ], [64, BAR, TPQ], [191, 3 * TPQ, TPQ / 2], [192, 3 * TPQ, TPQ / 2]]) {
      expect(Ruler.beatsShown(barPx, perBar, perBeat, 32)).toBe(Ruler.rulerStep(barPx, perBar, perBeat, 1, 32) === perBeat);
    }
    expect(Ruler.beatsShown(127, BAR, TPQ, 32)).toBe(false);
    expect(Ruler.beatsShown(128, BAR, TPQ, 32)).toBe(true);
  });

  it("loop range (ticks) → bar line numbers", () => {
    expect(TimeBars.loopBars({ start: 4 * BAR, end: 8 * BAR }, BAR)).toEqual({
      from: 5,
      to: 9,
      start: 4 * BAR,
      end: 8 * BAR,
    });
    expect(TimeBars.loopBars(null, BAR)).toBeNull();
  });

  it("a loop range off the bar lines (markers 5.3 and 7.2 in 4/4): drawn at its ticks, numbered as the status line (5–8)", () => {
    const range = { start: 4 * BAR + 2 * TPQ, end: 6 * BAR + TPQ };
    const map = new TempoMap({ tempoBpm: 120, meterNum: 4, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
    for (const grid of [BAR, map]) expect(TimeBars.loopBars(range, grid)).toEqual({ from: 5, to: 8, ...range });
    // Grabbing the drawn right end keeps the left end at the bar line that holds it (5), as SetLoop takes bar lines.
    const loop = TimeBars.loopBars(range, BAR)!;
    expect(Ruler.startRulerDrag(v, Lanes.tickToX(v, range.end) + 2, BAR, loop, 8)).toEqual({ kind: "edge", fixed: 5 });
    expect(Ruler.startRulerDrag(v, Lanes.tickToX(v, range.start) - 2, BAR, loop, 8)).toEqual({ kind: "edge", fixed: 8 });
  });
});

describe("horizontal scroll and page turning (the owner's decision)", () => {
  it("when the line reaches the right end, turn one screen. Do not move if it is visible. If it went back, go to that screen", () => {
    expect(Lanes.followScroll(500, 0, 1000)).toBe(0);
    expect(Lanes.followScroll(1000, 0, 1000)).toBe(1000);
    expect(Lanes.followScroll(2500, 0, 1000)).toBe(2000);
    expect(Lanes.followScroll(1300, 2000, 1000)).toBe(1000);
    expect(Lanes.followScroll(10, 2000, 1000)).toBe(0);
    expect(Lanes.followScroll(10, 2000, 0)).toBe(2000);
  });

  it("wheel: never left of 0. To the right, until the last thing in the song is in the middle of the screen", () => {
    const tracks = [track(1, [clip(1, 1, 21)])];
    const v = { pxPerTick: 64 / BAR, width: 1000 };
    const max = G.scrollMax(TimeBars.songEnd(tracks, null), 0, v);
    expect(max).toBe(20 * 64 - 500);
    expect(G.wheelScroll(100, -300, max)).toBe(0);
    expect(G.wheelScroll(700, 300, max)).toBe(max);
    // if page turning is already ahead, only go back from there.
    expect(G.wheelScroll(2000, 10, max)).toBe(2000);
    // the play position past the last clip counts too.
    expect(G.scrollMax(TimeBars.songEnd(tracks, null), 30 * BAR, v)).toBe(30 * 64 - 500);
  });

  it("the song's end: the last clip of any track, or the loop range's end when it is later", () => {
    const tracks = [track(1, [clip(1, 1, 5), clip(2, 9, 13)]), track(2, [clip(3, 2, 17)])];
    expect(TimeBars.songEnd(tracks, null)).toBe(16 * BAR);
    expect(TimeBars.songEnd(tracks, { start: 0, end: 20 * BAR })).toBe(20 * BAR);
    expect(TimeBars.songEnd([], null)).toBe(0);
  });
});

describe("the play line's box (architecture 7: its old and new places are one repaint rectangle)", () => {
  // 64 px a bar at 120 quarter notes a minute: 32 px a second.
  it("reaches back as far as the line moves in LINE_REACH_S, at least LINE_REACH_MIN and at most LINE_REACH_MAX px", () => {
    expect(Lanes.lineReach(64 / BAR, 120, 1)).toBe(Lanes.LINE_REACH_MIN);
    // 256 px a bar: 240 a minute is 256 px a second, 25.6 px in 0.1 s, rounded up; 300 a minute is 320 px a second.
    expect(Lanes.lineReach(256 / BAR, 240, 1)).toBe(26);
    expect(Lanes.lineReach(256 / BAR, 300, 1)).toBe(32);
    expect(Lanes.lineReach(256 / BAR, 3000, 1)).toBe(Lanes.LINE_REACH_MAX);
  });

  it("is a whole number of device pixels, and wider than a move of 2 device px between two paints", () => {
    const reach = Lanes.lineReach(181 / BAR, 133, 1.25);
    expect(Number.isInteger(Math.round(reach * 1.25 * 1e9) / 1e9)).toBe(true);
    expect(reach).toBeGreaterThanOrEqual((181 / BAR) * ((133 * TPQ) / 60) * Lanes.LINE_REACH_S);
    expect(Lanes.lineReach(8 / BAR, 30, 1.25) * 1.25).toBeGreaterThan(2);
  });

  it("the fastest tempo of the song: the head's or a point's", () => {
    expect(TimeBars.fastestTempo({ tempoBpm: 120, tempoPoints: [] })).toBe(120);
    expect(
      TimeBars.fastestTempo({
        tempoBpm: 90,
        tempoPoints: [
          { tick: BAR, tempoBpm: 150, ramp: true },
          { tick: 2 * BAR, tempoBpm: 100, ramp: false },
        ],
      }),
    ).toBe(150);
  });
});

describe("the clip that was pressed", () => {
  const tracks = [track(1, [clip(1, 1, 5), clip(3, 5, 9)]), track(2, [clip(4, 2, 3)])];
  it("its id inside a clip box, null in a gap or outside the rows", () => {
    expect(G.clipAt(view(), dims, tracks, 300, 30)).toBe(3);
    expect(G.clipAt(view(), dims, tracks, 100, 64 + 30)).toBe(4);
    expect(G.clipAt(view(), dims, tracks, 300, 1)).toBeNull();
    expect(G.clipAt(view(), dims, tracks, 600, 30)).toBeNull();
    expect(G.clipAt(view(), dims, tracks, 100, 64 * 3)).toBeNull();
  });
});

describe("the moving picture of a clip move", () => {
  // Row 0 has two bands under it (48 + 24), row 2 is a 160 row.
  const rows: Lanes.LaneDims = { ...dims, tops: [0, 136, 200], heights: [64, 64, 160] };
  it("each clip is drawn on the row it lands on, with that row's top and height", () => {
    expect(Lanes.movedClipBox(view(), rows, 3, 0, 1, 0, BAR)).toEqual(Lanes.clipBox(view(), rows, 1, 0, BAR));
    expect(Lanes.movedClipBox(view(), rows, 3, 1, 1, 0, BAR)).toEqual({ x0: 0, x1: 64, y0: 203, y1: 200 + 160 - 1 - 3 });
    // A group of rows 0 and 1 moved one row down: the clip of row 0 is not shifted by the grabbed clip's px (136).
    expect(Lanes.movedClipBox(view(), rows, 3, 0, 1, 0, BAR).y0).toBe(139);
  });
  it("past the last or the first row (a move that cannot be made), rows of trackH go on", () => {
    expect(Lanes.movedClipBox(view(), rows, 3, 2, 1, 0, BAR)).toEqual({ x0: 0, x1: 64, y0: 360 + 3, y1: 360 + 64 - 1 - 3 });
    expect(Lanes.movedClipBox(view(), rows, 3, 0, -1, BAR, 2 * BAR)).toEqual({ x0: 64, x1: 128, y0: -64 + 3, y1: -1 - 3 });
  });
});

describe("the play line and the clip being recorded", () => {
  it("start of a pass: the first pass from where recording began, from the second pass the loop start", () => {
    expect(TimeBars.lapStart(1000, 0, { start: 2 * BAR, end: 4 * BAR })).toBe(1000);
    expect(TimeBars.lapStart(1000, 2, { start: 2 * BAR, end: 4 * BAR })).toBe(2 * BAR);
  });

  it("finished bars go to the big surface. The small surface is from 1 bar before them up to now (never wider than 2 bars)", () => {
    expect(TimeBars.recordingSplit(2 * BAR, 2 * BAR + 100, BAR)).toEqual({
      commit: 2 * BAR,
      tailFrom: 2 * BAR,
    });
    expect(TimeBars.recordingSplit(2 * BAR, 2 * BAR + BAR + 5, BAR)).toEqual({
      commit: 2 * BAR + BAR,
      tailFrom: 2 * BAR,
    });
    expect(TimeBars.recordingSplit(2 * BAR, 2 * BAR + 3 * BAR + 5, BAR)).toEqual({
      commit: 2 * BAR + 3 * BAR,
      tailFrom: 2 * BAR + 2 * BAR,
    });
  });
});

describe("overview (spec 3: height under 136)", () => {
  const base = { overviewH: 40, lineH: 4, gap: 2, hair: 1 };
  const tracks = [track(1, [clip(1, 1, 5)]), track(2, [clip(2, 5, 9)])];

  it("for each track, clip lines (the track color). A gap between neighboring clips", () => {
    expect(G.overviewRects(view(), tracks, 40, base, null)).toEqual([
      { x: 0, y: 15, w: 254, h: 4, color: "color.track.1" },
      { x: 256, y: 21, w: 254, h: 4, color: "color.track.2" },
    ]);
  });

  it("when tall, it stretches vertically. If the rows do not fit, they get smaller", () => {
    const tall = G.overviewRects(view(), tracks, 80, base, null);
    expect(tall.map((r) => [r.y, r.h])).toEqual([
      [30, 8],
      [42, 8],
    ]);
    const many = Array.from({ length: 16 }, (_, i) => track(i + 1, [clip(i + 1, 1, 2)]));
    const squeezed = G.overviewRects(view(), many, 40, base, null);
    expect(squeezed).toHaveLength(16);
    expect(squeezed.at(-1)!.y + squeezed.at(-1)!.h).toBeLessThanOrEqual(40);
  });

  it("the part being recorded is a rec line", () => {
    const out = G.overviewRects(view(), tracks, 40, base, {
      track: 2,
      from: 9 * BAR,
      now: 10 * BAR,
    });
    expect(out.at(-1)).toEqual({
      x: 576,
      y: 21,
      w: 62,
      h: 4,
      color: "color.rec",
    });
  });
});
