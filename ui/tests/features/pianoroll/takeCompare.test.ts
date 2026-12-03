// Keys takes compared note by note (docs/architecture.md 27-22): the notes that go and come (noteDiff.ts) in the picture
// and under the pointer, the intents, the row of the takes, the fake's steps, and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, TakeCompareView } from "../../../src/bridge";
import { createFakeTransport, encodeTake, fakeScene } from "../../../scenes/fake";
import { fakeCompare, fakeTakeIds, r8Takes, R8_CLIP, R8_TAKES } from "../../../scenes/fakeR8";
import { decodeTake } from "../../../src/bridge/take";
import * as G from "../../../src/model/notes";
import {
  COME_CHANGED,
  COME_MOVED,
  COME_NEW,
  comingAt,
  comingInBox,
  diffOfTakes,
  differCount,
  goingColor,
  medianRows,
  medianTakeCommand,
  takeFromTakeCommand,
  togglePicked,
} from "../../../src/features/pianoroll/noteDiff";
import { paintRoll, type RollPicture } from "../../../src/features/pianoroll/paint";
import { pickedComing, setPickedComing } from "../../../src/features/pianoroll/takeCompare.svelte";
import TakeRow from "../../../src/features/pianoroll/TakeRow.svelte";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import { stepNameText } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";
import { GEOM, take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BOX = { x0: 0, y0: 0, x1: 696, y1: 492 };
const SIZES = { noteH: 11, edge: 2, velBar: 3, velCap: 7, velFull: 64, velMid: 36, endMark: 16, drumGap: 8 };
const CLIP = { start: 0, end: 16 * TPQ };
const colorOf = (r: number[]) => [r[4], r[5], r[6]].join(",");
const is = (c: readonly number[]) => Array.from(Float32Array.from(c)).join(",");
const WHITE = is(rgb("color.gray.10"));

/** The shown take: C5 at beat 0, B4 at beat 1 (only here), A4 at beat 2, G4 at beat 3. */
const MINE = take([
  [0, TPQ, 72, 100],
  [TPQ, TPQ, 71, 100],
  [2 * TPQ, TPQ, 69, 100],
  [3 * TPQ, TPQ, 67, 100],
]);
/** The other take: the same C5; A4 a 16th late; G4 soft; F4 at beat 4 (only there). */
const THEIRS = take(
  [
    [0, TPQ, 72, 100],
    [2 * TPQ + 200, TPQ, 69, 100],
    [3 * TPQ, TPQ, 67, 60],
    [4 * TPQ, TPQ, 65, 100],
  ],
  9,
);
const COMPARE: TakeCompareView = {
  other: 9,
  number: 2,
  offset: 0,
  onlyMine: [1],
  onlyTheirs: [3],
  changed: [
    { mine: 2, theirs: 1, moved: true, velocity: false },
    { mine: 3, theirs: 2, moved: false, velocity: true },
  ],
};

describe("the notes that go and come", () => {
  const d = diffOfTakes(COMPARE, 4, THEIRS, CLIP);

  it("holds only the notes of the other take that differ, by their index there, and marks the notes that go", () => {
    expect(Array.from(d.ids)).toEqual([1, 2, 3]);
    expect(Array.from(d.kinds)).toEqual([COME_MOVED, COME_CHANGED, COME_NEW]);
    expect(Array.from(d.coming.take.starts)).toEqual([2 * TPQ + 200, 3 * TPQ, 4 * TPQ]);
    expect(Array.from(d.goes!)).toEqual([0, 1, 0, 0]);
    expect(differCount(COMPARE)).toBe(4);
    // Nothing goes: no flags at all.
    expect(diffOfTakes({ ...COMPARE, onlyMine: [] }, 4, THEIRS, CLIP).goes).toBeNull();
  });

  it("reads the other take from its own tick 0, and leaves out notes that start outside the clip", () => {
    const moved = diffOfTakes({ ...COMPARE, offset: -TPQ }, 4, THEIRS, { start: 4 * TPQ, end: 7 * TPQ + 1 });
    // Tick 0 of the other take is at 3 beats: its notes are at 5.x, 6 and 7 beats.
    expect(G.noteStart(moved.coming, 2)).toBe(7 * TPQ);
    const seen: number[] = [];
    G.eachNoteIn(moved.coming, 0, 100 * TPQ, (k) => seen.push(moved.ids[k]!));
    expect(seen).toEqual([1, 2, 3]);
    const cut = diffOfTakes({ ...COMPARE, offset: -TPQ }, 4, THEIRS, { start: 4 * TPQ, end: 7 * TPQ });
    const inside: number[] = [];
    G.eachNoteIn(cut.coming, 0, 100 * TPQ, (k) => inside.push(cut.ids[k]!));
    expect(inside).toEqual([1, 2]);
  });

  function draw(over: Partial<RollPicture>): number[][] {
    const p: RollPicture = {
      g: GEOM,
      sizes: SIZES,
      scale: { root: 0, mode: "major", lock: false, highlight: false },
      meter: { num: 4, den: 4 },
      step: TPQ / 4,
      shown: G.shownOf(MINE, 0),
      origin: null,
      selected: null,
      live: null,
      drag: null,
      eraseHover: -1,
      ...over,
    };
    const out = new Batch();
    out.clip(BOX.x0, BOX.y0, BOX.x1, BOX.y1);
    paintRoll(out, BOX, p, null, 1);
    return out.rects();
  }
  /** The row of a key in the picture (12 px a row, C5 at the top). */
  const rowY = (key: number) => (72 - key) * 12;
  const whiteAt = (rects: number[][], key: number) => rects.filter((r) => colorOf(r) === WHITE && r[1]! >= rowY(key) && r[3]! <= rowY(key) + 11);

  it("draws a note that comes as a white frame after the notes, dashed when it is the same note at another place", () => {
    const plain = draw({});
    const rects = draw({ diff: d });
    const added = rects.slice(plain.length);
    // Nothing before the notes changed place: the frames come last.
    expect(rects.length).toBeGreaterThan(plain.length);
    // F4 (only there): the four sides of a frame from 1 px right of beat 4 (160) to 1 px left of beat 5 (200).
    const f4 = whiteAt(added, 65).map((r) => r.slice(0, 4));
    expect(f4).toEqual([
      [161, 84, 199, 85],
      [161, 94, 199, 95],
      [161, 84, 162, 95],
      [198, 84, 199, 95],
    ]);
    // G4 (another strength): a whole frame too, over the note that is there.
    expect(whiteAt(added, 67)).toHaveLength(4);
    // A4 (late): dashes of 3 with gaps of 2 along the top and the bottom, and the two ends.
    const a4 = whiteAt(added, 69);
    const top = a4.filter((r) => r[3]! - r[1]! === 1 && r[1] === rowY(69));
    expect(top.length).toBeGreaterThan(4);
    expect(top[0]!.slice(0, 4)).toEqual([85, 36, 88, 37]);
    expect(top[1]![0]).toBe(90);
    expect(a4.filter((r) => r[3]! - r[1]! === 11)).toHaveLength(2);
  });

  it("draws a note that goes faint, unless it is selected", () => {
    const face = (rects: number[][], key: number) => rects.find((r) => r[1] === rowY(key) && r[3] === rowY(key) + 11 && r[0] !== 0 && r[2]! - r[0]! > 20)!;
    const plain = draw({});
    const rects = draw({ diff: d });
    const b4 = face(plain, 71).slice(4, 7) as [number, number, number];
    const faint = goingColor(b4);
    face(rects, 71)
      .slice(4, 7)
      .forEach((v, i) => expect(v).toBeCloseTo(faint[i]!, 5));
    expect(colorOf(face(rects, 71))).not.toBe(colorOf(face(plain, 71)));
    expect(colorOf(face(rects, 72))).toBe(colorOf(face(plain, 72)));
    const selected = draw({ diff: d, selected: Uint8Array.from([0, 1, 0, 0]) });
    expect(colorOf(face(selected, 71))).toBe(WHITE);
  });

  it("draws a picked note that comes with the face of a selected note", () => {
    const rects = draw({ diff: d, picked: new Set([3]) });
    const f4 = rects.filter((r) => r[1] === rowY(65) && r[3] === rowY(65) + 11 && r[0] === 161 && r[2] === 199);
    expect(f4.map(colorOf)).toEqual([WHITE]);
  });

  it("finds the notes that come under the pointer and in a box, never the notes the takes share", () => {
    // 40 px a beat, 12 px a row.
    expect(comingAt(d, GEOM, 4 * 40 + 10, rowY(65) + 5)).toBe(3);
    expect(comingAt(d, GEOM, 3 * 40 + 10, rowY(67) + 5)).toBe(2);
    // C5 is in both takes and does not differ.
    expect(comingAt(d, GEOM, 10, rowY(72) + 5)).toBeNull();
    expect(comingAt(d, GEOM, 4 * 40 + 10, rowY(64) + 5)).toBeNull();
    expect(comingInBox(d, GEOM, 0, 0, 696, 492)).toEqual([1, 2, 3]);
    expect(comingInBox(d, GEOM, 4 * 40 + 5, rowY(65) + 2, 3 * 40 + 5, rowY(67) + 2)).toEqual([2, 3]);
  });
});

describe("the intents", () => {
  it("「こちらをもらう」 names both takes by id and the notes by their index in each", () => {
    expect(takeFromTakeCommand(7, 9, [2], [3])).toEqual({ type: "takeFromTake", take: 7, other: 9, mine: [2], theirs: [3] });
    expect(takeFromTakeCommand(7, 9, [], [3])).toMatchObject({ mine: [], theirs: [3] });
    expect(takeFromTakeCommand(7, 9, [], [])).toBeNull();
  });

  it("「真ん中をとる」 takes every take but those left out, and needs two", () => {
    expect(medianRows(3, [2])).toEqual([
      { number: 1, checked: true },
      { number: 2, checked: false },
      { number: 3, checked: true },
    ]);
    expect(medianTakeCommand(7, 4, [])).toEqual({ type: "medianTake", take: 7, numbers: [1, 2, 3, 4] });
    expect(medianTakeCommand(7, 3, [2])).toEqual({ type: "medianTake", take: 7, numbers: [1, 3] });
    expect(medianTakeCommand(7, 3, [1, 2])).toBeNull();
  });

  it("picked notes are kept in order, and only for the pair of takes they were picked in", () => {
    expect(togglePicked([1, 5], 3)).toEqual([1, 3, 5]);
    expect(togglePicked([1, 3, 5], 3)).toEqual([1, 5]);
    const pr = { take: 7, compare: COMPARE };
    setPickedComing(pr, [3, 1, 3]);
    expect(pickedComing(pr)).toEqual([1, 3]);
    // An edit gave the shown take a new id; another take is compared; the compare ended.
    expect(pickedComing({ take: 8, compare: COMPARE })).toEqual([]);
    expect(pickedComing({ take: 7, compare: { ...COMPARE, other: 10 } })).toEqual([]);
    expect(pickedComing({ take: 7, compare: null })).toEqual([]);
    setPickedComing(pr, []);
    expect(pickedComing(pr)).toEqual([]);
  });
});

describe("the row of the takes", () => {
  let host: HTMLElement;
  let row: Record<string, unknown> | null = null;
  beforeEach(() => {
    app.reset();
    host = document.createElement("div");
    document.body.append(host);
  });
  afterEach(() => {
    if (row) void unmount(row);
    row = null;
    host.remove();
    shown.setShown({ clip: null, track: null, take: null });
  });

  function open(scene: string, edit: (s: AppState) => void = () => {}): AppState {
    const s = structuredClone(fakeScene(scene)!.state) as AppState;
    edit(s);
    app.setState(s);
    const track = s.song.tracks.find((t) => t.clips.some((c) => c.id === s.arrange.pianoRollClip)) ?? null;
    const clip = track?.clips.find((c) => c.id === s.arrange.pianoRollClip) ?? null;
    shown.setShown({ clip, track, take: null });
    row = mount(TakeRow, { target: host });
    flushSync();
    return s;
  }
  const part = (name: string) => document.querySelector<HTMLElement>(`[data-test="${name}"]`);
  const press = (name: string) => {
    part(name)!.click();
    flushSync();
  };

  it("is there only for a clip of notes with two takes or more", () => {
    open("pianoRoll");
    expect(part("pr-take-row")).toBeNull();
  });

  it("offers the take before the shown one, and compares with it", () => {
    open("r14R8Off");
    expect(part("pr-take-compare")!.textContent).toBe("テイク 1 とくらべる");
    expect(part("pr-take-compare")!.getAttribute("aria-pressed")).toBe("false");
    expect(part("pr-take-differ")).toBeNull();
    expect(part("pr-take-from")!.getAttribute("aria-disabled")).toBe("true");
    press("pr-take-compare");
    expect(app.sent).toEqual([{ type: "compareTake", clip: R8_CLIP, number: 1 }]);
    // The list names the other takes.
    press("pr-take-compare-menu");
    const rows = [...document.querySelectorAll('[data-test="pr-take-compare-list"] button')];
    expect(rows.map((b) => b.textContent!.trim())).toEqual(["テイク 1", "テイク 3", "テイク 4"]);
    (rows[2] as HTMLElement).click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "compareTake", clip: R8_CLIP, number: 4 });
    expect(document.querySelector('[data-test="pr-take-compare-list"]')).toBeNull();
  });

  it("while comparing says how many notes differ, ends on a press, and takes what is selected", () => {
    const s = open("r14R8", (s) => (s.pianoRoll.selectedNotes = [{ start: 2, end: 3 }]));
    expect(part("pr-take-compare")!.textContent).toBe("テイク 4 とくらべる");
    expect(part("pr-take-compare")!.getAttribute("aria-pressed")).toBe("true");
    expect(part("pr-take-differ")!.textContent).toBe("違う音 5 個");
    expect(part("pr-take-from")!.getAttribute("aria-disabled")).toBeNull();
    press("pr-take-from");
    expect(app.sent).toEqual([{ type: "takeFromTake", take: s.pianoRoll.take, other: R8_TAKES[3], mine: [2], theirs: [] }]);
    press("pr-take-compare");
    expect(app.sent.at(-1)).toEqual({ type: "compareTake", clip: R8_CLIP, number: null });
  });

  it("「真ん中をとる…」 lists the takes, all taken; a press leaves one out, and the last row makes the take", () => {
    const s = open("r14R8");
    press("pr-take-median");
    const rows = () => [...document.querySelectorAll<HTMLButtonElement>('[data-test="pr-take-median-list"] button')];
    expect(rows().map((b) => b.textContent!.trim())).toEqual(["テイク 1", "テイク 2", "テイク 3", "テイク 4", "4 個のテイクから作る"]);
    expect(rows().map((b) => b.getAttribute("aria-checked"))).toEqual(["true", "true", "true", "true", null]);
    rows()[2]!.click();
    flushSync();
    expect(rows()[2]!.getAttribute("aria-checked")).toBe("false");
    expect(rows()[4]!.textContent!.trim()).toBe("3 個のテイクから作る");
    expect(app.sent).toEqual([]);
    rows()[4]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "medianTake", take: s.pianoRoll.take, numbers: [1, 2, 4] }]);
    expect(document.querySelector('[data-test="pr-take-median-list"]')).toBeNull();
  });

  it("with one take left the last row cannot be pressed", () => {
    open("r14R8");
    press("pr-take-median");
    const rows = () => [...document.querySelectorAll<HTMLButtonElement>('[data-test="pr-take-median-list"] button')];
    for (const i of [0, 1, 2]) {
      rows()[i]!.click();
      flushSync();
    }
    expect(rows()[4]!.disabled).toBe(true);
  });
});

describe("the fake", () => {
  async function opened() {
    const transport = createFakeTransport(fakeScene("r14R8Off")!.state);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    const clip = () => s.song.tracks[0]!.clips.find((c) => c.id === R8_CLIP)!;
    const notes = async (id: number) => {
      const t = decodeTake(await transport.takeNotes(id));
      return Array.from(t.starts, (start, i) => [start, t.keys[i]!, t.velocities[i]!]);
    };
    return { run, state: () => s, clip, notes };
  }

  it("the scene's takes differ as the card's sample: one late, one soft, one only here, two only there", () => {
    const [, two, , four] = r8Takes();
    const c = fakeCompare(two!, four!, 4);
    expect(c.onlyMine).toHaveLength(1);
    expect(c.onlyTheirs).toHaveLength(2);
    expect(c.changed.map((p) => [p.moved, p.velocity])).toEqual([
      [true, false],
      [false, true],
    ]);
    expect(decodeTake(encodeTake(two!)).starts.length).toBe(two!.notes.length);
  });

  it("comparing is not a step; taking is one, with a new take in the same place", async () => {
    const f = await opened();
    const undo = f.state().song.undoCount;
    await f.run({ type: "compareTake", clip: R8_CLIP, number: 4 });
    const compare = f.state().pianoRoll.compare!;
    expect([compare.other, compare.number]).toEqual([R8_TAKES[3], 4]);
    expect(f.state().song.undoCount).toBe(undo);
    // Its own number, and a number it does not have.
    await f.run({ type: "compareTake", clip: R8_CLIP, number: 2 });
    expect(f.state().pianoRoll.compare).toBeNull();
    await f.run({ type: "compareTake", clip: R8_CLIP, number: 9 });
    expect(f.state().pianoRoll.compare).toBeNull();
    await f.run({ type: "compareTake", clip: R8_CLIP, number: 4 });

    const before = f.clip();
    const late = compare.changed.find((p) => p.moved)!;
    await f.run({ type: "takeFromTake", take: before.takeId, other: compare.other, mine: [late.mine, ...compare.onlyMine], theirs: compare.onlyTheirs });
    const after = f.clip();
    expect(f.state().song.undoCount).toBe(undo + 1);
    expect([after.take, after.takes]).toEqual([2, 4]);
    expect(after.takeId).not.toBe(before.takeId);
    expect(fakeTakeIds(R8_CLIP)[1]).toBe(after.takeId);
    expect(f.state().pianoRoll.take).toBe(after.takeId);
    // Only the soft note still differs.
    const now = f.state().pianoRoll.compare!;
    expect([now.onlyMine, now.onlyTheirs, now.changed.map((p) => p.velocity)]).toEqual([[], [], [true]]);
    // The notes that came are selected: the late one and the two only there.
    expect(G.indexesOf(f.state().pianoRoll.selectedNotes)).toHaveLength(3);
    // An intent for the take from before does nothing.
    await f.run({ type: "takeFromTake", take: before.takeId, other: compare.other, mine: [0], theirs: [] });
    expect(f.state().song.undoCount).toBe(undo + 1);
  });

  it("the middle is one step: a new take at the end, shown, with the notes in more than half of the takes", async () => {
    const f = await opened();
    const undo = f.state().song.undoCount;
    const before = f.clip();
    await f.run({ type: "medianTake", take: before.takeId, numbers: [1, 2, 3, 4] });
    const after = f.clip();
    expect(f.state().song.undoCount).toBe(undo + 1);
    expect([after.take, after.takes]).toEqual([5, 5]);
    const made = await f.notes(after.takeId);
    // The eight notes of the phrase; the notes one take alone has are left out.
    expect(made.map((n) => n[1])).toEqual([60, 64, 67, 64, 65, 69, 72, 69]);
    // The third note: at 2 beats in two takes, 40 early in one, 150 late in one.
    expect(made[2]![0]).toBe(2 * TPQ);
    await f.run({ type: "medianTake", take: after.takeId, numbers: [3] });
    expect(f.clip().takes).toBe(5);
  });
});

describe("the wording", () => {
  it("is in both languages, the card's words as they are", () => {
    const keys = [
      "takes.takeThese",
      "takes.median",
      "takes.compare",
      "takes.differ",
      "takes.differTip",
      "takes.compareWith",
      "takes.takeTheseTip",
      "takes.medianHeading",
      "takes.medianMake",
    ] as const;
    for (const k of keys) {
      expect(texts[k].text.length, k).toBeGreaterThan(0);
      expect(enTexts[k], k).toBeTruthy();
    }
    expect(keys.slice(0, 4).map((k) => [texts[k].text, texts[k].source])).toEqual([
      ["こちらをもらう", "user"],
      ["真ん中をとる…", "user"],
      ["テイク {take} とくらべる", "user"],
      ["違う音 {count} 個", "user"],
    ]);
    expect(stepNames.takeFromTake.text).toBe("ほかのテイクからもらう");
    expect(stepNames.medianTake.text).toBe("テイクの真ん中をとる");
    expect(enStepNames.takeFromTake).toBe("Take from another take");
    expect(stepNameText("medianTake")).toBe("テイクの真ん中をとる");
  });
});
