// The ear-copy desk (docs/architecture.md 27-32): the notes found in the picture and under the pointer, the note a press
// writes, the line while the part is heard, the row and its intents, the fake, and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, EarCopyView, EarNoteView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import {
  EAR_FOCUSES,
  EAR_SPEEDS,
  earKey,
  earLineTick,
  earNoteAt,
  earSourceLabel,
  earStateText,
  earTop,
  earWriteCommand,
  sameSource,
} from "../../../src/features/pianoroll/ear";
import EarRow from "../../../src/features/pianoroll/EarRow.svelte";
import * as G from "../../../src/model/notes";
import { paintRoll, type RollPicture } from "../../../src/features/pianoroll/paint";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import { enTexts } from "../../../src/text/en";
import { texts } from "../../../src/text/ja";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import { mapOf } from "../../../src/time/bars";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";
import { GEOM, take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BOX = { x0: 0, y0: 0, x1: 696, y1: 492 };
const SIZES = { noteH: 11, edge: 2, velBar: 3, velCap: 7, velFull: 64, velMid: 36, endMark: 16, drumGap: 8 };
const is = (c: readonly number[]) => Array.from(Float32Array.from(c)).join(",");
const colorOf = (r: number[]) => [r[4], r[5], r[6]].join(",");

/** A4 a little sharp from beat 0, G4 from beat 1 (on its key), and B♭4 half a step between A4 and B4. */
const NOTES: EarNoteView[] = [
  { start: 0, end: TPQ, cents: 6912 },
  { start: TPQ, end: 2 * TPQ, cents: 6700 },
  { start: 2 * TPQ, end: 3 * TPQ, cents: 7050 },
];

function view(over: Partial<EarCopyView> = {}): EarCopyView {
  return {
    source: { kind: "reference" },
    sources: [
      { source: { kind: "reference" }, name: "好きな曲.flac" },
      { source: { kind: "track", id: 3 }, name: "歌" },
    ],
    speed: 50,
    focus: "low",
    state: "ready",
    from: 0,
    to: 8 * TPQ,
    playing: true,
    serial: 1,
    heardMs: 8000,
    notes: NOTES,
    ...over,
  };
}

describe("the notes found", () => {
  it("are pressed where they are drawn: a note's rectangle at their pitch", () => {
    // Top row C5 (72), 12 px a row: A4 (69) is the 4th row; 12 cents sharp is 1.44 px higher.
    expect(earTop(GEOM, 6912)).toBeCloseTo(3 * 12 - 1.44, 6);
    const y = earTop(GEOM, 6912) + 6;
    expect(earNoteAt(NOTES, GEOM, 20, y)).toBe(NOTES[0]);
    expect(earNoteAt(NOTES, GEOM, 20, y + 12)).toBeNull();
    expect(earNoteAt(NOTES, GEOM, 60, earTop(GEOM, 6700) + 1)).toBe(NOTES[1]);
    // Between two rows: B♭4 half a step up from A4 covers half of each row.
    expect(earNoteAt(NOTES, GEOM, 100, earTop(GEOM, 7050) + 11)).toBe(NOTES[2]);
    expect(earNoteAt(NOTES, GEOM, 100, earTop(GEOM, 7050) - 1)).toBeNull();
    // Past the last, and on drum rows: nothing.
    expect(earNoteAt(NOTES, GEOM, 150, y)).toBeNull();
    expect(earNoteAt(NOTES, { ...GEOM, drum: { keys: [36, 38], top: 0, hitW: 8 } }, 20, y)).toBeNull();
  });

  it("are written as the nearest key, as long as they were found, into the take shown or a new clip", () => {
    expect(earKey(6912)).toBe(69);
    expect(earKey(7050)).toBe(71);
    expect(earKey(6949)).toBe(69);
    expect(earWriteCommand(NOTES[0]!, 40, 100)).toEqual({ type: "addNote", take: 40, start: 0, length: TPQ, key: 69, velocity: 100 });
    expect(earWriteCommand(NOTES[1]!, null, 90)).toEqual({ type: "addNote", take: null, start: TPQ, length: TPQ, key: 67, velocity: 90 });
    expect(earWriteCommand({ start: 0, end: 10, cents: 12_800 }, 40, 100)).toBeNull();
    expect(earWriteCommand({ start: 10, end: 10, cents: 6000 }, 40, 100)).toBeNull();
  });

  it("are drawn under the notes: gray.5 with a gray.8 frame, between two rows when not on a key", () => {
    const p: RollPicture = {
      g: GEOM,
      sizes: SIZES,
      scale: { root: 0, mode: "major", lock: false, highlight: false },
      meter: { num: 4, den: 4 },
      step: TPQ / 4,
      shown: G.shownOf(take([[0, TPQ, 69, 100]]), 0),
      origin: null,
      selected: null,
      live: null,
      drag: null,
      eraseHover: -1,
      ear: { notes: NOTES },
    };
    const out = new Batch();
    out.clip(BOX.x0, BOX.y0, BOX.x1, BOX.y1);
    paintRoll(out, BOX, p, null, 1);
    const rects = out.rects();
    const fills = rects.map((r, i) => [r, i] as const).filter(([r]) => colorOf(r) === is(rgb("color.gray.5")) && r[2]! - r[0]! > 20);
    // The three notes found (the highlighted row is none here).
    expect(fills.map(([r]) => [r[0], r[2]])).toEqual([
      [0, 40],
      [40, 80],
      [80, 120],
    ]);
    // B♭4 lies 6 px over A4's row middle and under B4's.
    const flat = fills[2]![0];
    const mid = (flat[1]! + flat[3]!) / 2;
    expect(Math.abs(mid - (earTop(GEOM, 7050) + 6))).toBeLessThanOrEqual(1);
    expect(rects.some((r) => colorOf(r) === is(rgb("color.gray.8")))).toBe(true);
    // The note of the take is drawn after them.
    const ear = [is(rgb("color.gray.5")), is(rgb("color.gray.8"))];
    let noteAt = -1;
    rects.forEach((r, i) => {
      if (r[2]! >= 36 && r[2]! <= 40 && r[1]! >= 36 && r[3]! <= 48 && !ear.includes(colorOf(r))) noteAt = i;
    });
    expect(noteAt).toBeGreaterThan(fills[0]![1]);
  });
});

describe("the line while the part is heard", () => {
  // 120 BPM: a beat is 0.5 s.
  const map = mapOf({ ...fakeScene("pianoRoll")!.state.timeline, tempoBpm: 120, tempoPoints: [], meterPoints: [] } as AppState["timeline"]);

  it("goes through the part at its speed and starts again at its head", () => {
    const v = view({ heardMs: 8000, speed: 50 });
    expect(earLineTick(v, map, 0)).toBeCloseTo(0, 3);
    // 1 s heard at 50 % is half a second of the song: one beat.
    expect(earLineTick(v, map, 1000)).toBeCloseTo(TPQ, 3);
    expect(earLineTick(v, map, 7999)).toBeLessThanOrEqual(8 * TPQ);
    expect(earLineTick(v, map, 9000)).toBeCloseTo(TPQ, 3);
    expect(earLineTick({ ...v, from: 4 * TPQ, to: 12 * TPQ }, map, 2000)).toBeCloseTo(6 * TPQ, 3);
  });

  it("is not there while nothing is heard", () => {
    expect(earLineTick(view({ playing: false }), map, 100)).toBeNull();
    expect(earLineTick(view({ heardMs: 0 }), map, 100)).toBeNull();
    expect(earLineTick(view({ from: null, to: null }), map, 100)).toBeNull();
  });
});

describe("what the row says", () => {
  it("names the source, and says what the desk lacks or found", () => {
    const v = view();
    expect(earSourceLabel(v, v.source)).toBe("参考曲 ・ 好きな曲.flac");
    expect(earSourceLabel(v, { kind: "track", id: 3 })).toBe("歌");
    expect(earSourceLabel(v, null)).toBe("なし");
    expect(sameSource({ kind: "track", id: 3 }, { kind: "track", id: 3 })).toBe(true);
    expect(sameSource({ kind: "track", id: 3 }, { kind: "reference" })).toBe(false);
    expect(earStateText(v)).toBe("音 3 個 ・ 押すとノートになります");
    expect(earStateText(view({ notes: [] }))).toBe("音の高さが見つかりませんでした");
    expect(earStateText(view({ state: "noRange" }))).toBe("ルーラーをドラッグして、聞く所をループの範囲にしてください");
    expect(earStateText(view({ state: "tooLong" }))).toBe("ループの範囲は 30 秒までにしてください");
    expect(earStateText(view({ state: "noSource" }))).toBe("参考曲か歌のトラックがあると聞けます");
    expect(earStateText(view({ state: "noOutput" }))).toBe("出力がないので聞けません");
    expect(earStateText(view({ state: "finding" }))).toBe("音の高さをさがしています…");
    expect(earStateText(view({ state: "unreadable" }))).toBe("音のファイルが読めません");
    expect(EAR_SPEEDS[0]).toBe(100);
    expect(EAR_SPEEDS.at(-1)).toBe(50);
  });

  it("has every text in English too, with the same holes", () => {
    const keys = Object.keys(texts).filter((k) => k.startsWith("ear."));
    expect(keys.length).toBeGreaterThan(15);
    for (const k of keys) {
      const ja = texts[k as keyof typeof texts].text;
      const en = enTexts[k as keyof typeof enTexts] as string;
      const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
      expect(holes(en), k).toEqual(holes(ja));
    }
    for (const f of EAR_FOCUSES) expect(texts[f.key]).toBeDefined();
  });
});

describe("the row", () => {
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
    row = mount(EarRow, { target: host });
    flushSync();
    return s;
  }
  const part = (name: string) => document.querySelector<HTMLElement>(`[data-test="${name}"]`);
  const press = (name: string) => {
    part(name)!.click();
    flushSync();
  };

  it("is there only while the desk is open", () => {
    open("pianoRoll");
    expect(part("pr-ear-row")).toBeNull();
  });

  it("plays, chooses the speed, the focus and the source, each with one intent", () => {
    open("r14E12");
    expect(part("pr-ear-source")!.textContent).toContain("参考曲 ・ 好きな曲.flac");
    expect(part("pr-ear-speed")!.textContent).toContain("75 %");
    expect(part("pr-ear-focus-low")!.getAttribute("aria-pressed")).toBe("true");
    expect(part("pr-ear-state")!.textContent).toBe("音 7 個 ・ 押すとノートになります");
    press("pr-ear-play");
    expect(app.sent).toEqual([{ type: "playEarCopy", on: true }]);
    press("pr-ear-focus-middle");
    expect(app.sent.at(-1)).toEqual({ type: "setEarFocus", focus: "middle" });
    // The focus that is on sends nothing.
    press("pr-ear-focus-low");
    expect(app.sent.length).toBe(2);
    press("pr-ear-speed");
    const rows = [...document.querySelectorAll<HTMLButtonElement>('[data-test="pr-ear-speed-list"] button')];
    expect(rows.map((b) => b.textContent!.trim())).toEqual(EAR_SPEEDS.map((p) => `${p} %`));
    rows.at(-1)!.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setEarSpeed", percent: 50 });
    expect(part("pr-ear-speed-list")).toBeNull();
    press("pr-ear-source");
    const sources = [...document.querySelectorAll<HTMLButtonElement>('[data-test="pr-ear-source-list"] button')];
    expect(sources.map((b) => b.textContent!.trim())).toEqual(["参考曲 ・ 好きな曲.flac"]);
    sources[0]!.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setEarSource", source: { kind: "reference" } });
  });

  it("■ while heard; ▶ is 「使えない」 without a part or while the song moves", () => {
    open("r14E12Playing");
    expect(part("pr-ear-play")!.textContent).toBe("■");
    press("pr-ear-play");
    expect(app.sent).toEqual([{ type: "playEarCopy", on: false }]);
    if (row) void unmount(row);
    open("r14E12NoRange");
    expect(part("pr-ear-play")!.getAttribute("aria-disabled")).toBe("true");
    expect(part("pr-ear-state")!.textContent).toBe("ルーラーをドラッグして、聞く所をループの範囲にしてください");
    press("pr-ear-play");
    expect(app.sent.length).toBe(1);
  });

  it("is not there on a vocal clip", () => {
    open("r14E12", (s) => {
      const clip = s.song.tracks[0]!.clips[0]!;
      clip.audio = { audio: 1 } as unknown as typeof clip.audio;
    });
    expect(part("pr-ear-row")).toBeNull();
  });
});

describe("the fake", () => {
  it("opens the desk, finds the bass with the low focus and plays only while the song stands still", async () => {
    const s = structuredClone(fakeScene("pianoRoll")!.state);
    s.song.loopRange = { start: 0, end: 8 * TPQ };
    const transport = createFakeTransport(s);
    await transport.send({ type: "setEarCopy", on: true });
    let ear = (await transport.snapshot()).state.pianoRoll.ear!;
    expect(ear.state).toBe("noSource");
    await transport.send({ type: "setEarCopy", on: false });
    expect((await transport.snapshot()).state.pianoRoll.ear).toBeNull();

    const r = structuredClone(fakeScene("r14E12")!.state);
    const t2 = createFakeTransport(r);
    ear = (await t2.snapshot()).state.pianoRoll.ear!;
    expect(ear.notes.map((n) => earKey(n.cents))).toEqual([40, 40, 43, 45, 38, 40, 43]);
    await t2.send({ type: "setEarFocus", focus: "middle" });
    ear = (await t2.snapshot()).state.pianoRoll.ear!;
    expect(earKey(ear.notes[0]!.cents)).toBe(76);
    await t2.send({ type: "setEarSpeed", percent: 30 });
    await t2.send({ type: "playEarCopy", on: true });
    ear = (await t2.snapshot()).state.pianoRoll.ear!;
    expect(ear.speed).toBe(50);
    expect(ear.playing).toBe(true);
    expect(ear.heardMs).toBeGreaterThan(0);
    // Not a step.
    expect((await t2.snapshot()).state.song.undoCount).toBe(r.song.undoCount);
  });
});
