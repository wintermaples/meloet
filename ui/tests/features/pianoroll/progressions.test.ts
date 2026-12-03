// 「進行から並べる ▾」 of the chord row. The chord names of each progression, the headings, 「並べ方」 (the
// voicings of 「コモン・トーン」), the bar heads (also over a meter change), the notes sent, ▶, and the fake's clip growing.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command, ScaleMode, TrackView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { decodeTake } from "../../../src/bridge/take";
import ChordRow from "../../../src/features/pianoroll/ChordRow.svelte";
import {
  commonToneKeys,
  listenKeys,
  parentScale,
  placedKeys,
  PROGRESSIONS,
  progressionChords,
  progressionKeys,
  progressionModel,
  progressionText,
  SHAPE_STEPS,
  stepRow,
  upperVoicings,
  voiceMove,
  type Chord,
  type Progression,
} from "../../../src/features/pianoroll/chords";
import { ChordSequence, chordMs, firstBar, progressionNotes, progressionUi } from "../../../src/features/pianoroll/progression";
import { closeMenu } from "../../../src/parts/menu/openMenu";
import { TempoMap } from "../../../src/time/tempoMap";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BAR = 4 * TPQ;
const C_MAJOR = { root: 0, mode: "major" as ScaleMode };
const A_MINOR = { root: 9, mode: "minor" as ScaleMode };

const names = (scale: { root: number; mode: ScaleMode }) => Object.fromEntries(PROGRESSIONS.map((p) => [p.id, progressionText(p.id, scale)]));

describe("the chords of each progression", () => {
  const C = {
    royal: "F – G – Em – Am",
    canon: "C – G – Am – Em – F – C – F – G",
    komuro: "Am – F – G – C",
    circle: "C – Am – Dm – G",
    pop: "C – G – Am – F",
    sad: "Am – G – F – G",
    fifties: "C – Am – F – G",
    minorStart: "Am – F – C – G",
    climb: "F – G – Am – C",
    reverseCircle: "Dm – G – C – Am",
    threeChord: "C – F – G – F",
    fifths: "C – F – Bdim – Em – Am – Dm – G – C",
    royalSeventh: "FM7 – G7 – Em7 – Am7",
    marusa: "FM7 – E7 – Am7 – C7",
    twoFiveOne: "Dm7 – G7 – CM7 – CM7",
    circleSeventh: "CM7 – Am7 – Dm7 – G7",
    blues: "C7 – C7 – C7 – C7 – F7 – F7 – C7 – C7 – G7 – F7 – C7 – C7",
    rockFlatSeven: "C – A# – F – C",
    flatSixFlatSeven: "C – G# – A# – C",
    andalusian: "Am – G – F – E",
    minorFifths: "Am – Dm – G – C",
  };

  it("in C major and in A minor (read from its relative major) the same names", () => {
    expect(names(C_MAJOR)).toEqual(C);
    expect(names(A_MINOR)).toEqual(C);
  });

  it("other keys and scales", () => {
    expect(progressionText("royal", { root: 7, mode: "major" })).toBe("C – D – Bm – Em");
    expect(progressionText("komuro", { root: 4, mode: "minor" })).toBe("Em – C – D – G");
    // 5- and 6-note scales read as their parent scale.
    expect(names({ root: 0, mode: "majorPentatonic" })).toEqual(C);
    expect(names({ root: 9, mode: "minorPentatonic" })).toEqual(C);
    expect(names({ root: 9, mode: "blues" })).toEqual(C);
    expect(names({ root: 9, mode: "harmonicMinor" })).toEqual(C);
    // Dorian and Mixolydian read as the major scale with the same notes.
    expect(names({ root: 7, mode: "mixolydian" })).toEqual(C);
    expect(names({ root: 2, mode: "dorian" })).toEqual(C);
  });

  it("the parent scale", () => {
    expect(parentScale("majorPentatonic")).toBe("major");
    expect(parentScale("minorPentatonic")).toBe("minor");
    expect(parentScale("blues")).toBe("minor");
    for (const m of ["major", "minor", "harmonicMinor", "melodicMinor", "dorian", "mixolydian"] as const) expect(parentScale(m)).toBe(m);
  });

  it("the keys placed: root position, the root from C3 to B3", () => {
    expect(placedKeys(0, "major")).toEqual([48, 52, 55]);
    expect(placedKeys(11, "dim")).toEqual([59, 62, 65]);
    expect(placedKeys(9, "minor")).toEqual([57, 60, 64]);
    expect(placedKeys(5, "majorSeventh")).toEqual([53, 57, 60, 64]);
    expect(placedKeys(4, "seventh")).toEqual([52, 56, 59, 62]);
  });

  it("the headings fold; ↑ ↓ pass over a folded one", () => {
    const all = progressionModel(new Set());
    expect(all.entries.filter((e) => e.kind === "heading").map((e) => e.label)).toEqual(["定番", "ほかにも", "セブンス", "ロック ・ マイナー"]);
    expect(all.rows).toEqual(PROGRESSIONS.map((p) => p.id));
    expect(all.rows.length).toBe(21);
    const some = progressionModel(new Set(["more", "seventh"] as const));
    expect(some.entries.length).toBe(4 + 6 + 4);
    expect(stepRow(some.rows, "sad", 1)).toBe("rockFlatSeven");
    expect(stepRow(some.rows, "rockFlatSeven", -1)).toBe("sad");
    expect(stepRow(some.rows, "royal", -1)).toBe("royal");
    expect(stepRow(some.rows, "minorFifths", 1)).toBe("minorFifths");
    // The chosen row is in a folded heading: the first row in view.
    expect(stepRow(some.rows, "blues", 1)).toBe("royal");
    expect(stepRow([], "royal", 1)).toBeNull();
  });
});

describe("「並べ方」", () => {
  const chordsOf = (id: Progression, root = 0) => progressionChords(id, { root, mode: "major" });
  const pcs = (keys: readonly number[]) => [...new Set(keys.map((k) => k % 12))].sort((a, b) => a - b);

  it("「基本形」 places root position and plays it an octave higher", () => {
    const chords = chordsOf("royalSeventh");
    expect(progressionKeys(chords, "root")[0]).toEqual([53, 57, 60, 64]);
    expect(listenKeys(chords, "root")[0]).toEqual([65, 69, 72, 76]);
    expect(listenKeys(chords, "common")).toEqual(progressionKeys(chords, "common"));
  });

  it("the ways to put a chord above its root", () => {
    // C: the lowest of G3, C4, E4, G4.
    expect(upperVoicings({ root: 0, quality: "major" })).toEqual([
      [55, 60, 64],
      [60, 64, 67],
      [64, 67, 72],
      [67, 72, 76],
    ]);
    // The lowest is above the root note: A3 itself is not used for Am, nor anything up to B3 for B.
    expect(upperVoicings({ root: 9, quality: "minor" }).map((v) => v[0])).toEqual([60, 64]);
    expect(upperVoicings({ root: 11, quality: "dim" }).map((v) => v[0])).toEqual([62, 65]);
    expect(upperVoicings({ root: 7, quality: "seventh" })).toEqual([
      [59, 62, 65, 67],
      [62, 65, 67, 71],
      [65, 67, 71, 74],
      [67, 71, 74, 77],
    ]);
  });

  it("how far the voices move", () => {
    expect(voiceMove([60, 64, 67], [60, 64, 69])).toBe(2);
    // The same number of notes: in order from the bottom, not the cheapest crossing.
    expect(voiceMove([60, 64, 67], [64, 67, 72])).toBe(12);
    // 3 ↔ 4 notes: one voice takes two.
    expect(voiceMove([60, 64, 67], [58, 60, 64, 67])).toBe(2);
    expect(voiceMove([60, 64, 67], [60, 64, 67, 70])).toBe(3);
    expect(voiceMove([59, 62, 65, 67], [60, 64, 67])).toBe(4);
    for (const [a, b] of [
      [[60, 64, 67], [59, 62, 65, 67]],
      [[55, 60, 64], [62, 65, 67, 71]],
    ] as const) {
      expect(voiceMove(a, b)).toBe(voiceMove(b, a));
    }
    // Every voice of both is used, also when two low voices meet one and one high voice takes three.
    expect(voiceMove([0, 1, 20], [0, 18, 19, 20])).toBe(4);
  });

  it("the first chord sits nearest to C4, a tie goes to the lower", () => {
    expect(commonToneKeys([{ root: 0, quality: "major" }])).toEqual([[48, 60, 64, 67]]);
    // F#: A#3 is 2 below C4, C#4 is 1 above.
    expect(commonToneKeys([{ root: 6, quality: "major" }])).toEqual([[54, 61, 66, 70]]);
    // A#: the root note is A#3, so the lowest is D4 or F4.
    expect(commonToneKeys([{ root: 10, quality: "major" }])).toEqual([[58, 62, 65, 70]]);
    // Gm: A#3 and D4 are both 2 away.
    expect(commonToneKeys([{ root: 7, quality: "minor" }])).toEqual([[55, 58, 62, 67]]);
  });

  it("C – Am – F – G and C – G – Am – F keep the notes they share", () => {
    expect(commonToneKeys(chordsOf("fifties"))).toEqual([
      [48, 60, 64, 67],
      [57, 60, 64, 69],
      [53, 60, 65, 69],
      [55, 59, 62, 67],
    ]);
    expect(commonToneKeys(chordsOf("pop"))).toEqual([
      [48, 60, 64, 67],
      [55, 59, 62, 67],
      [57, 60, 64, 69],
      [53, 60, 65, 69],
    ]);
  });

  it("a triad and a seventh: the shared notes stay", () => {
    expect(
      commonToneKeys([
        { root: 0, quality: "major" },
        { root: 0, quality: "seventh" },
        { root: 5, quality: "major" },
      ]),
    ).toEqual([
      [48, 60, 64, 67],
      [48, 58, 60, 64, 67],
      [53, 57, 60, 65],
    ]);
  });

  it("every chord of every progression, in every key, keeps the rules", () => {
    for (const p of PROGRESSIONS) {
      for (let tonic = 0; tonic < 12; tonic++) {
        const chords = chordsOf(p.id, tonic);
        const voiced = commonToneKeys(chords);
        expect(voiced.length).toBe(chords.length);
        voiced.forEach((keys, i) => {
          const c = chords[i]!;
          const [root, ...upper] = keys as [number, ...number[]];
          expect(root).toBe(48 + c.root);
          expect(upper.length).toBe(SHAPE_STEPS[c.quality].length);
          expect([...upper].sort((a, b) => a - b)).toEqual(upper);
          expect(upper[0]!).toBeGreaterThan(root);
          expect(upper[0]!).toBeGreaterThanOrEqual(55);
          expect(upper[0]!).toBeLessThanOrEqual(67);
          expect(upper.at(-1)! - upper[0]!).toBeLessThan(12);
          expect(pcs(upper)).toEqual(pcs(SHAPE_STEPS[c.quality].map((s) => c.root + s)));
        });
      }
    }
  });

  it("no drift: the canon and the 12-bar blues played many times over stay where they were", () => {
    for (const id of ["canon", "blues"] as const) {
      for (let tonic = 0; tonic < 12; tonic++) {
        const once = chordsOf(id, tonic);
        const many: Chord[] = Array.from({ length: 16 }, () => once).flat();
        const voiced = commonToneKeys(many);
        const n = once.length;
        for (const keys of voiced) {
          expect(keys[1]!).toBeGreaterThanOrEqual(55);
          expect(keys[1]!).toBeLessThanOrEqual(67);
        }
        // From the second time on, each time is voiced as the one before it.
        expect(voiced.slice(15 * n)).toEqual(voiced.slice(14 * n, 15 * n));
      }
    }
  });

  it("each next chord moves least; a tie goes nearer to C4", () => {
    for (const p of PROGRESSIONS) {
      const chords = chordsOf(p.id, 7);
      const voiced = commonToneKeys(chords).map((k) => k.slice(1));
      for (let i = 1; i < chords.length; i++) {
        const cost = voiceMove(voiced[i - 1]!, voiced[i]!);
        for (const other of upperVoicings(chords[i]!)) {
          const c = voiceMove(voiced[i - 1]!, other);
          expect(c).toBeGreaterThanOrEqual(cost);
          if (c === cost) expect(Math.abs(other[0]! - 60)).toBeGreaterThanOrEqual(Math.abs(voiced[i]![0]! - 60));
        }
      }
    }
    // F → G in C: B3 D4 G4 and D4 G4 B4 both move 6; B3 is nearer to C4.
    expect(voiceMove([60, 65, 69], [59, 62, 67])).toBe(voiceMove([60, 65, 69], [62, 67, 71]));
  });
});

describe("where the chords go", () => {
  const flat = new TempoMap({ tempoBpm: 120, meterNum: 4, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
  // 4/4, then 3/4 from bar 3 (index 2), then 6/8 from bar 5 (index 4).
  const changing = new TempoMap({
    tempoBpm: 120,
    meterNum: 4,
    meterDen: 4,
    headRamp: false,
    tempoPoints: [],
    meterChanges: [
      { bar: 2, meterNum: 3, meterDen: 4 },
      { bar: 4, meterNum: 6, meterDen: 8 },
    ],
  });

  it("the bar of the play line inside the clip, else the clip's first bar", () => {
    const clip = { start: BAR, end: 5 * BAR };
    expect(firstBar(flat, 2 * BAR + 5, clip)).toBe(2);
    expect(firstBar(flat, 0, clip)).toBe(1);
    expect(firstBar(flat, 9 * BAR, clip)).toBe(1);
    // A clip not on a bar line: its first whole bar.
    expect(firstBar(flat, 0, { start: BAR + TPQ, end: 5 * BAR })).toBe(2);
    expect(firstBar(flat, BAR + 2 * TPQ, { start: BAR + TPQ, end: 5 * BAR })).toBe(2);
    // No clip: the bar of the play line.
    expect(firstBar(flat, 3 * BAR + 7, null)).toBe(3);
  });

  it("one chord a bar, a bar long, over a meter change", () => {
    const chords = [
      { root: 0, quality: "major" as const },
      { root: 9, quality: "minor" as const },
      { root: 5, quality: "major" as const },
      { root: 7, quality: "major" as const },
    ];
    const notes = progressionNotes(chords, 1, changing, 90, "root");
    const three = 3 * TPQ;
    const starts = [BAR, 2 * BAR, 2 * BAR + three, 2 * BAR + 2 * three];
    const lengths = [BAR, three, three, 3 * TPQ];
    expect(notes.length).toBe(12);
    for (let i = 0; i < 4; i++) {
      for (const n of notes.slice(3 * i, 3 * i + 3)) {
        expect([n.start, n.length, n.velocity]).toEqual([starts[i], lengths[i], 90]);
      }
    }
    expect(notes.slice(3, 6).map((n) => n.key)).toEqual([57, 60, 64]);
    // 「コモン・トーン」: the root and the notes above it, in the same bars.
    const common = progressionNotes(chords, 1, changing, 90, "common");
    expect(common.length).toBe(16);
    expect(common.slice(4, 8).map((n) => [n.start, n.length, n.key])).toEqual([57, 60, 64, 69].map((k) => [2 * BAR, three, k]));
  });
});

describe("▶", () => {
  it("plays the chords two quarter notes each, then stops; stop stops at once", () => {
    const sent: Command[] = [];
    const runs: Array<() => void> = [];
    const clock = { set: (run: () => void) => runs.push(run), clear: () => {} };
    const changes: Array<string | null> = [];
    const seq = new ChordSequence((c) => sent.push(c), (p) => changes.push(p), clock);
    seq.play("royal", [[65, 69, 72], [67, 71, 74]], 100, chordMs(120));
    expect(chordMs(120)).toBe(1000);
    expect(sent).toEqual([{ type: "audition", keys: [65, 69, 72], velocity: 100 }]);
    runs.shift()!();
    expect(sent.at(-1)).toEqual({ type: "audition", keys: [67, 71, 74], velocity: 100 });
    runs.shift()!();
    expect(sent.at(-1)).toEqual({ type: "audition", keys: [], velocity: 0 });
    expect(changes).toEqual(["royal", null]);
    seq.play("pop", [[60, 64, 67]], 100, 1000);
    seq.stop();
    expect(sent.at(-1)).toEqual({ type: "audition", keys: [], velocity: 0 });
    expect(seq.playing).toBeNull();
  });
});

describe("the button and the list", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    progressionUi.voicing = "root";
    progressionUi.folded = new Set();
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });
  const q = (sel: string) => document.querySelector<HTMLElement>(sel);
  const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
  const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

  async function show(lock: boolean, edit?: (s: AppState) => void): Promise<{ s: AppState; clip: ClipView }> {
    const s = fakeScene("pianoRoll")!.state;
    s.pianoRoll.scale = { root: 9, mode: "minor", lock, highlight: true };
    edit?.(s);
    const track = s.song.tracks[0]! as TrackView;
    const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
    const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
    app.setState(s);
    shown.setShown({ clip, track, take });
    mounted = mount(ChordRow as Component, { target });
    flushSync();
    return { s, clip };
  }
  const key = (el: Element, k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

  it("only with the scale fixed", async () => {
    await show(false);
    expect(q("[data-test=pr-progression-open]")).toBeNull();
    unmount(mounted!);
    mounted = null;
    await show(true);
    expect(text(q("[data-test=pr-progression-open]"))).toBe("進行から並べる ▾");
  });

  it("the list: names and chords in the scale; ↓ and Enter put the chosen one from the clip's first bar", async () => {
    const { clip } = await show(true, (s) => (s.transport.position = 0));
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    const rows = qa("[data-test=pr-progressions] [data-row]");
    expect(rows.map(text)).toEqual([
      "王道 F – G – Em – Am",
      "カノン C – G – Am – Em – F – C – F – G",
      "小室 Am – F – G – C",
      "循環 C – Am – Dm – G",
      "ポップ C – G – Am – F",
      "切ない Am – G – F – G",
      "50 年代 C – Am – F – G",
      "マイナーから Am – F – C – G",
      "のぼって着地 F – G – Am – C",
      "逆循環 Dm – G – C – Am",
      "スリーコード C – F – G – F",
      "5 度めぐり C – F – Bdim – Em – Am – Dm – G – C",
      "王道（セブンス） FM7 – G7 – Em7 – Am7",
      "丸サ FM7 – E7 – Am7 – C7",
      "ツー ・ ファイブ ・ ワン Dm7 – G7 – CM7 – CM7",
      "循環（セブンス） CM7 – Am7 – Dm7 – G7",
      "12 小節ブルース C7 – C7 – C7 – C7 – F7 – F7 – C7 – C7 – G7 – F7 – C7 – C7",
      "ロックの ♭VII C – A# – F – C",
      "♭VI ・ ♭VII ・ I C – G# – A# – C",
      "アンダルシア Am – G – F – E",
      "マイナーの 5 度 Am – Dm – G – C",
    ]);
    expect(qa("[data-test=pr-progression-heading]").map(text)).toEqual(["▾ 定番", "▾ ほかにも", "▾ セブンス", "▾ ロック ・ マイナー"]);
    expect(text(q("[data-test=pr-progressions] .foot"))).toBe("▶ で聞く ・ Enter で 1 小節に 1 つずつ並べる 並べ方 基本形 コモン・トーン 並べる");
    expect(q("[data-test=pr-voicing-root]")!.classList.contains("on")).toBe(true);
    expect(q("[data-test=pr-voicing-common]")!.classList.contains("on")).toBe(false);
    const list = q("[data-test=pr-progressions]")!;
    key(list, "ArrowDown");
    key(list, "ArrowDown");
    flushSync();
    expect(rows[2]!.getAttribute("aria-selected")).toBe("true");
    key(list, "Enter");
    flushSync();
    const sent = app.sent.at(-1) as Extract<Command, { type: "placeProgression" }>;
    expect(sent.type).toBe("placeProgression");
    expect(sent.take).toBe(clip.takeId);
    expect(sent.notes.length).toBe(12);
    const head = Math.ceil(clip.start / BAR) * BAR;
    expect(sent.notes.slice(0, 3)).toEqual([57, 60, 64].map((k) => ({ start: head, length: BAR, key: k, velocity: 100 })));
    expect(sent.notes[11]!.start).toBe(head + 3 * BAR);
    expect(q("[data-test=pr-progressions]")).toBeNull();
  });

  it("▶ plays and closing the list stops it; the fixed velocity is used", async () => {
    await show(true, (s) => (s.keyboards.velocityFixed = { on: true, value: 70 }));
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    qa("[data-test=pr-progression-listen]")[0]!.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [65, 69, 72], velocity: 70 });
    expect(qa("[data-test=pr-progression-listen]")[0]!.classList.contains("playing")).toBe(true);
    closeMenu();
    flushSync();
    expect(q("[data-test=pr-progressions]")).toBeNull();
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [], velocity: 0 });
  });

  it("「並べる」 from the bar of the play line", async () => {
    const { clip } = await show(true, (s) => (s.transport.position = 3 * BAR + 100));
    expect(clip.start <= 3 * BAR && 3 * BAR < clip.end).toBe(true);
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    q("[data-test=pr-progression-place]")!.click();
    const sent = app.sent.at(-1) as Extract<Command, { type: "placeProgression" }>;
    expect(sent.notes[0]!.start).toBe(3 * BAR);
    expect(sent.notes.map((n) => n.key).slice(0, 3)).toEqual(placedKeys(5, "major"));
  });

  it("「コモン・トーン」: ▶ and 「並べる」 use the voiced notes; the choice stays until the app closes", async () => {
    await show(true, (s) => (s.transport.position = 0));
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    q("[data-test=pr-voicing-common]")!.click();
    flushSync();
    expect(q("[data-test=pr-voicing-common]")!.classList.contains("on")).toBe(true);
    expect(q("[data-test=pr-voicing-root]")!.classList.contains("on")).toBe(false);
    qa("[data-test=pr-progression-listen]")[0]!.click();
    flushSync();
    // 「王道」 in C: F with its root at F3 and C4 F4 A4 above.
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [53, 60, 65, 69], velocity: 100 });
    q("[data-test=pr-progression-place]")!.click();
    flushSync();
    // Closing the list stops ▶ after the notes are sent.
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [], velocity: 0 });
    const sent = app.sent.at(-2) as Extract<Command, { type: "placeProgression" }>;
    expect(sent.type).toBe("placeProgression");
    expect(sent.notes.map((n) => n.key)).toEqual(commonToneKeys(progressionChords("royal", A_MINOR)).flat());
    expect(sent.notes.length).toBe(16);
    expect(q("[data-test=pr-progressions]")).toBeNull();
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    expect(q("[data-test=pr-voicing-common]")!.classList.contains("on")).toBe(true);
    q("[data-test=pr-voicing-root]")!.click();
    flushSync();
    qa("[data-test=pr-progression-listen]")[0]!.click();
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [65, 69, 72], velocity: 100 });
  });

  it("the headings fold: ↑ ↓ pass over the folded rows, and the chosen row is one in view", async () => {
    await show(true);
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    const list = q("[data-test=pr-progressions]")!;
    const chosen = () => q("[data-test=pr-progressions] [aria-selected=true]")?.dataset.row ?? null;
    for (let i = 0; i < 6; i++) key(list, "ArrowDown");
    flushSync();
    expect(chosen()).toBe("fifties");
    q("[data-group=more]")!.click();
    flushSync();
    expect(text(q("[data-group=more]"))).toBe("▸ ほかにも");
    expect(qa("[data-test=pr-progressions] [data-row]").length).toBe(15);
    // The chosen row was folded away: the first row is chosen.
    expect(chosen()).toBe("royal");
    for (let i = 0; i < 6; i++) key(list, "ArrowDown");
    flushSync();
    expect(chosen()).toBe("royalSeventh");
    key(list, "ArrowUp");
    flushSync();
    expect(chosen()).toBe("sad");
    for (const g of ["basic", "seventh", "rock"]) q(`[data-group=${g}]`)!.click();
    flushSync();
    expect(chosen()).toBeNull();
    const before = app.sent.length;
    key(list, "Enter");
    q("[data-test=pr-progression-place]")!.click();
    expect(app.sent.length).toBe(before);
    expect(q("[data-test=pr-progressions]")).not.toBeNull();
    // Folded headings stay folded when the list opens again.
    closeMenu();
    flushSync();
    q("[data-test=pr-progression-open]")!.click();
    flushSync();
    expect(qa("[data-test=pr-progressions] [data-row]").length).toBe(0);
    q("[data-group=rock]")!.click();
    flushSync();
    expect(chosen()).toBe("rockFlatSeven");
  });
});

describe("the fake", () => {
  it("puts the notes as one step, grows the clip and selects them", async () => {
    const s = fakeScene("pianoRoll")!.state;
    const transport = createFakeTransport(s);
    let state = (await transport.snapshot()).state;
    const clip = state.song.tracks[0]!.clips.find((c) => c.id === state.arrange.pianoRollClip)!;
    const undo = state.song.undoCount;
    const notes = PROGRESSIONS.find((p) => p.id === ("canon" as Progression))!.degrees.flatMap((_, i) =>
      [48, 52, 55].map((key) => ({ start: clip.end - BAR + i * BAR, length: BAR, key, velocity: 100 })),
    );
    await transport.send({ type: "addNotesAt", take: clip.takeId, notes });
    state = (await transport.snapshot()).state;
    const now = state.song.tracks[0]!.clips.find((c) => c.id === clip.id)!;
    expect(state.song.undoCount).toBe(undo + 1);
    expect(now.end).toBeGreaterThan(clip.end);
    expect(state.pianoRoll.selectedNotes.reduce((n, r) => n + r.end - r.start, 0)).toBeGreaterThan(0);
  });
});
