// The volume line inside a vocal clip and 「大きさをそろえる」 (docs/architecture.md 27-16): the screen's line against
// Rust's table, where it is drawn and held, the fake, the group 「音量の線」 of the panel, and the gestures in the arrange.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command, LevelPointView } from "../../../src/bridge";
import { LEVEL_MOST_DB_DEFAULT, LEVEL_STRENGTH_DEFAULT } from "../../../src/bridge/types";
import { fakeScene } from "../../../scenes/fake";
import { fakeEvenLine, fakeLevelCommand, fakeWords } from "../../../scenes/fakeLevel";
import { clipBox, tickToX, type LaneDims, type View } from "../../../src/geom/lanes";
import { audioDrag } from "../../../src/features/arrange/audioDrag.svelte";
import { gainLineY, waveArea } from "../../../src/features/arrange/audioClipGeom";
import { hasLevel, levelDbAt, levelMarks, levelPointAt, levelRects, movedLine, onLevelLine, pointOnLine, shownLevel } from "../../../src/features/arrange/level";
import LevelLine from "../../../src/features/arrange/LevelLine.svelte";
import { levelAsk, levelUi } from "../../../src/features/params/levelUi.svelte";
import ClipPanel from "../../../src/features/params/ClipPanel.svelte";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import type { GlRect } from "../../../src/gl/slot";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
// Written by `cargo test -p meloet-protocol` from the model's line.
import table from "../../fixtures/level-table.json";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const D: LaneDims = { trackH: 160, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 };
const V: View = { pxPerTick: 0.02, scrollX: 4 * BAR * 0.02 - 10, width: 800 };

function levelScene(name = "level") {
  const state = fakeScene(name)!.state;
  const row = state.song.tracks.findIndex((t) => t.clips.some((c) => c.audio !== null));
  const clip = state.song.tracks[row]!.clips[0]!;
  return { state, row, clip };
}

const resetUi = () => {
  levelUi.strength = LEVEL_STRENGTH_DEFAULT;
  levelUi.mostDb = LEVEL_MOST_DB_DEFAULT;
  levelUi.targetDb = null;
  levelUi.into = "clip";
};

describe("the line", () => {
  it("is Rust's at every place of the table", () => {
    expect(table.lines).toHaveLength(4);
    for (const { points, samples } of table.lines) {
      for (const [tick, db] of samples as [number, number][]) expect(levelDbAt(points, tick), `${JSON.stringify(points)} ${tick}`).toBeCloseTo(db, 9);
    }
  });

  it("with a drag laid over: its own line, or the volume of a group that moves with it", () => {
    const { clip } = levelScene();
    const a = clip.audio!;
    expect(shownLevel(clip, null)).toEqual({ gainDb: -3, points: a.level });
    const line: LevelPointView[] = [{ tick: 0, db: 4 }];
    expect(shownLevel(clip, { clip: clip.id, level: line }).points).toEqual(line);
    expect(shownLevel(clip, { clip: clip.id, gainDb: 2 }).gainDb).toBe(2);
    expect(shownLevel(clip, { clip: 999, gainDb: 2, shift: { clips: [clip.id], byDb: -1.5 } }).gainDb).toBe(-4.5);
    expect(hasLevel(clip, null)).toBe(true);
    expect(hasLevel({ ...clip, audio: { ...a, level: [] } }, null)).toBe(false);
    expect(hasLevel({ ...clip, audio: { ...a, level: [] } }, { clip: clip.id, level: line })).toBe(true);
  });

  it("is drawn with the squares of its points; while dragged the line as it was is gray.7 under it", () => {
    const { clip, row } = levelScene();
    const box = clipBox(V, D, row, clip.start, clip.end);
    const rects: GlRect[] = [];
    levelRects(rects, V, D, box, clip, null, 6);
    const squares = rects.filter((r) => r.w === 6 && r.h === 6);
    expect(squares.length).toBeGreaterThan(4);
    expect(squares.every((r) => r.color === "color.gray.10")).toBe(true);
    expect(rects.filter((r) => r.color === "color.accent.ink").length).toBeGreaterThan(squares.length);
    expect(rects.some((r) => r.color === "color.gray.7")).toBe(false);
    const moved: GlRect[] = [];
    levelRects(moved, V, D, box, clip, { clip: clip.id, gainDb: 0 }, 6);
    expect(moved.some((r) => r.color === "color.gray.7")).toBe(true);
    // A clip without points draws nothing here: its plain gain line is the HTML one.
    const plain: GlRect[] = [];
    levelRects(plain, V, D, box, { ...clip, audio: { ...clip.audio!, level: [] } }, null, 6);
    expect(plain).toEqual([]);
  });

  it("a point is held by its square, the line near it; squares too near the one before have none", () => {
    const { clip, row } = levelScene();
    const area = waveArea(D, clipBox(V, D, row, clip.start, clip.end));
    const marks = levelMarks(V, area, clip, null, 12);
    const m = marks.find((x) => x.square)!;
    expect(m.x).toBeCloseTo(tickToX(V, clip.start + m.tick), 9);
    expect(m.y).toBeCloseTo(gainLineY(area, -3 + m.db), 9);
    expect(levelPointAt(marks, m.x + 2, m.y - 2, 3)).toBe(m.index);
    expect(levelPointAt(marks, m.x + 5, m.y, 3)).toBe(-1);
    expect(onLevelLine(V, area, clip, null, m.x + 1, m.y, 3)).toBe(true);
    expect(onLevelLine(V, area, clip, null, m.x + 1, m.y + 20, 3)).toBe(false);
    // Zoomed far out, the points of a word lie closer than two squares: one of them has none.
    const far: View = { ...V, pxPerTick: 0.002, scrollX: 0 };
    const crowded = levelMarks(far, waveArea(D, clipBox(far, D, row, clip.start, clip.end)), clip, null, 12);
    expect(crowded.some((x) => !x.square)).toBe(true);
  });

  it("a dragged point stays between its neighbours and inside the clip; a press on the line puts one on it", () => {
    const area = { x0: 0, x1: 500, top: 20, bottom: 60, mid: 40 };
    const line: LevelPointView[] = [
      { tick: 0, db: 0 },
      { tick: 1000, db: 3 },
      { tick: 2000, db: 0 },
    ];
    const zero = gainLineY(area, 0);
    expect(movedLine(line, 1, 5000, zero, area, 0, 3000)[1]).toEqual({ tick: 1999, db: 0 });
    expect(movedLine(line, 1, -50, zero, area, -3, 3000)[1]).toEqual({ tick: 1, db: 3 });
    expect(movedLine(line, 2, 9000, area.top, area, 0, 3000)[2]).toEqual({ tick: 3000, db: 12 });
    expect(movedLine(line, 0, -9, area.bottom, area, 0, 3000)[0]).toEqual({ tick: 0, db: -60 });
    const { clip } = levelScene();
    const x = tickToX(V, clip.start + 1234);
    const at = pointOnLine(V, clip, x);
    expect(at.tick).toBe(1234);
    expect(at.db).toBeCloseTo(levelDbAt(clip.audio!.level, 1234), 2);
    expect(pointOnLine(V, { ...clip, audio: { ...clip.audio!, level: [] } }, x)).toEqual({ tick: 1234, db: 0 });
  });
});

describe("the fake", () => {
  it("puts, moves and takes away points, and evens the made-up words into the clip", () => {
    const { state, clip } = levelScene();
    const bare: AppState = structuredClone(state);
    bare.song.tracks.flatMap((t) => t.clips).find((c) => c.id === clip.id)!.audio!.level = [];
    const lineOf = (changes: ReturnType<typeof fakeLevelCommand>) => {
      const song = changes!.find((c) => c.section === "song")!.value as AppState["song"];
      return song.tracks.flatMap((t) => t.clips).find((c) => c.id === clip.id)!.audio!.level;
    };
    const length = clip.end - clip.start;
    const added = lineOf(fakeLevelCommand(bare, { type: "addLevelPoint", clip: clip.id, tick: TPQ, db: 2 }));
    expect(added).toEqual([
      { tick: 0, db: 0 },
      { tick: TPQ, db: 2 },
      { tick: length, db: 0 },
    ]);
    const first = clip.audio!.level[0]!;
    const moved = lineOf(fakeLevelCommand(state, { type: "moveLevelPoint", clip: clip.id, from: first.tick, tick: first.tick + 10, db: 1 }));
    expect(moved[0]).toEqual({ tick: first.tick + 10, db: 1 });
    expect(lineOf(fakeLevelCommand(state, { type: "deleteLevelPoint", clip: clip.id, tick: first.tick }))).toHaveLength(clip.audio!.level.length - 1);
    expect(lineOf(fakeLevelCommand(state, { type: "clearLevel", clip: clip.id }))).toEqual([]);
    const evened = fakeLevelCommand(bare, { type: "evenLevel", clip: clip.id, ask: { strength: 100, mostDb: 12, targetDb: null, into: "clip" } })!;
    expect(lineOf(evened)).toEqual(fakeEvenLine(fakeWords(clip), 100, 12, null));
    expect(evened.find((c) => c.section === "status")!.value).toEqual({ message: { id: "levelEvened", clip: clip.name, words: fakeWords(clip).length } });
    expect(fakeLevelCommand(state, { type: "back" })).toBeNull();
  });

  it("the made-up line: flat over each word, toward the middle by the strength, no further than the limit", () => {
    const words: [number, number, number][] = [
      [0, 100, -20],
      [200, 300, -26],
      [400, 500, -14],
      [600, 700, -14],
    ];
    expect(fakeEvenLine(words, 100, 12, null)).toEqual([
      { tick: 0, db: 0 },
      { tick: 100, db: 0 },
      { tick: 200, db: 6 },
      { tick: 300, db: 6 },
      { tick: 400, db: -6 },
      { tick: 700, db: -6 },
    ]);
    expect(fakeEvenLine(words, 50, 2, null)[2]).toEqual({ tick: 200, db: 2 });
  });
});

describe("the group 「音量の線」 of the panel", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    resetUi();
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

  it("how many points, 「線を消す」, and 「大きさをそろえる」 with the settings of the panel", () => {
    const { state, clip } = levelScene();
    show(state);
    expect(q("clip-level-points")!.textContent).toContain(`${clip.audio!.level.length} 個`);
    expect(q("clip-level-strength")!.textContent).toContain("強さ");
    expect(q("clip-level-strength")!.textContent).toContain("60 %");
    expect(q("clip-level-most")!.textContent).toContain("± 6.0 dB");
    expect(q("clip-level-target")!.textContent).toContain("まんなか");
    expect(q("clip-level-into-clip")!.classList.contains("on")).toBe(true);
    press("clip-even");
    expect(app.sent.at(-1)).toEqual({ type: "evenLevel", clip: clip.id, ask: { strength: 60, mostDb: 6, targetDb: null, into: "clip" } });
    press("clip-level-into-track");
    expect(levelUi.into).toBe("trackVolume");
    expect(levelAsk().into).toBe("trackVolume");
    press("clip-level-clear");
    expect(app.sent.at(-1)).toEqual({ type: "clearLevel", clip: clip.id });
  });

  it("while it measures it says so and cannot be pressed again; a clip with no line has none to clear", () => {
    show(levelScene("levelListening").state);
    expect(q("clip-even-level")!.textContent).toContain("言葉をはかっています");
    expect((q("clip-even") as HTMLButtonElement).disabled).toBe(true);
    unmount(mounted!);
    show(levelScene("levelAccompaniment").state);
    expect(q("clip-even-level")!.textContent).toContain("伴奏をはかっています 40 %");
    unmount(mounted!);
    const plain = fakeScene("stretch")!.state;
    show(plain);
    expect(q("clip-level-points")!.textContent).toContain("なし");
    expect((q("clip-level-clear") as HTMLButtonElement).disabled).toBe(true);
  });

  it("the target is typed: a value in dB, empty for 「まんなか」; into the lane it is over the accompaniment", () => {
    show(levelScene().state);
    q("clip-value-level-target")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    const input = target.querySelector<HTMLInputElement>("[data-test=clip-level-target] input")!;
    input.value = "-18";
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    flushSync();
    expect(levelUi.targetDb).toBe(-18);
    expect(q("clip-value-level-target")!.textContent).toContain("−18.0 dB");
    levelUi.into = "trackVolume";
    levelUi.targetDb = 3;
    flushSync();
    expect(q("clip-value-level-target")!.textContent).toContain("伴奏より +3.0 dB");
  });

  it("every new text has its English, and the five steps have names", () => {
    const keys = Object.keys(texts).filter((k) => k.startsWith("clipParams.level") || k === "clipParams.groupLevel" || k === "clipParams.evenLevel" || k.startsWith("msg.level"));
    expect(keys.length).toBeGreaterThan(20);
    for (const k of keys) expect((enTexts as Record<string, unknown>)[k], k).toBeTruthy();
    for (const k of ["addLevelPoint", "moveLevelPoint", "deleteLevelPoint", "clearLevel", "evenLevel"] as const) {
      expect(stepNames[k].text).toBeTruthy();
      expect(enStepNames[k]).toBeTruthy();
    }
    expect(stepNames.evenLevel.text).toBe("大きさをそろえる");
  });
});

describe("the line held in the arrange", () => {
  let mounted: Record<string, unknown> | null = null;
  let lanes: HTMLElement;
  let scene: ReturnType<typeof levelScene>;

  beforeEach(() => {
    app.reset();
    audioDrag.now = null;
    lanes = document.createElement("div");
    document.body.append(lanes);
    scene = levelScene();
    app.setState(scene.state);
    mount_(scene.clip);
  });
  function mount_(clip: ClipView): void {
    const tracks = scene.state.song.tracks;
    mounted = mount(LevelLine, { target: lanes, props: { view: V, dims: D, tracks, selected: new Set([clip.id]), busy: false } });
    flushSync();
  }
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    lanes.remove();
    audioDrag.now = null;
    dragReading.text = null;
  });

  const area = () => waveArea(D, clipBox(V, D, scene.row, scene.clip.start, scene.clip.end));
  function pointer(type: string, x: number, y: number, more: MouseEventInit = {}): void {
    lanes.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, buttons: type === "pointerup" ? 0 : 1, ...more }));
    flushSync();
  }
  const sent = (type: Command["type"]) => app.sent.filter((c) => c.type === type);

  it("a point dragged: only the screen moves first, release sends one intent", () => {
    const m = levelMarks(V, area(), scene.clip, null, 12).find((x) => x.square)!;
    pointer("pointerdown", m.x, m.y);
    pointer("pointermove", m.x + 15, m.y - 6);
    expect(sent("moveLevelPoint")).toHaveLength(0);
    const now = audioDrag.now!;
    expect(now.clip).toBe(scene.clip.id);
    expect(now.level![m.index]!.tick).toBeGreaterThan(m.tick);
    expect(dragReading.text).toMatch(/^歌 テイク 1 の音量の点 [+−]?\d+\.\d dB（ドラッグ中）・ 離すと決まります ・ やめるには Esc$/);
    expect(lanes.querySelector("[data-test=level-reading]")!.textContent!.trim()).toMatch(/^[+−]?\d+\.\d dB$/);
    pointer("pointerup", m.x + 15, m.y - 6);
    expect(sent("moveLevelPoint")).toEqual([
      { type: "moveLevelPoint", clip: scene.clip.id, from: m.tick, tick: now.level![m.index]!.tick, db: now.level![m.index]!.db },
    ]);
    expect(dragReading.text).toBeNull();
    expect(lanes.querySelector("[data-test=level-reading]")).toBeNull();
  });

  it("Esc gives the drag up; a press without a move sends nothing", () => {
    const m = levelMarks(V, area(), scene.clip, null, 12).find((x) => x.square)!;
    pointer("pointerdown", m.x, m.y);
    pointer("pointermove", m.x, m.y + 10);
    expect(audioDrag.now).not.toBeNull();
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(audioDrag.now).toBeNull();
    pointer("pointerup", m.x, m.y + 10);
    pointer("pointerdown", m.x, m.y);
    pointer("pointerup", m.x, m.y);
    expect(sent("moveLevelPoint")).toHaveLength(0);
  });

  it("twice on a point takes it away; Alt and a press on the line puts one; the line dragged is the clip's volume", () => {
    const marks = levelMarks(V, area(), scene.clip, null, 12);
    const m = marks.find((x) => x.square)!;
    lanes.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, clientX: m.x, clientY: m.y }));
    expect(sent("deleteLevelPoint")).toEqual([{ type: "deleteLevelPoint", clip: scene.clip.id, tick: m.tick }]);
    // Halfway to the next point, on the line.
    const n = marks.find((x) => x.square && x.index > m.index + 1) ?? marks[marks.length - 1]!;
    const x = (m.x + n.x) / 2 + 3;
    const shown = shownLevel(scene.clip, null);
    const y = gainLineY(area(), shown.gainDb + levelDbAt(shown.points, (x + V.scrollX) / V.pxPerTick - scene.clip.start));
    pointer("pointerdown", x, y, { altKey: true });
    pointer("pointerup", x, y);
    const added = sent("addLevelPoint");
    expect(added).toHaveLength(1);
    expect(added[0]).toMatchObject({ type: "addLevelPoint", clip: scene.clip.id });
    // Without Alt: the clip's volume, as the plain gain line.
    pointer("pointerdown", x, y);
    pointer("pointermove", x, y - 8);
    expect(audioDrag.now!.gainDb).toBeGreaterThan(-3);
    pointer("pointerup", x, y - 8);
    expect(sent("setClipField")).toHaveLength(1);
    expect(sent("setClipField")[0]).toMatchObject({ type: "setClipField", clip: scene.clip.id, field: "gainDb" });
  });
});
