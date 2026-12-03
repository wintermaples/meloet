// 「弾き直し」 (docs/architecture.md 27-30): the notes that go and come as Rust says them (noteDiff.ts), the last word on the
// notes a recording replaces (replayGoing.ts), the row and the transport button, the menu, the fake's step, and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, ReplayView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeReplay, n2Take, N2_CLIP, N2_START } from "../../../scenes/fakeN2";
import { ReplayGoingBook } from "../../../src/bridge/replayGoing";
import { decodeTake } from "../../../src/bridge/take";
import * as G from "../../../src/model/notes";
import { COME_NEW, comingAt, diffOfGoing, diffOfReplay, goingColor } from "../../../src/features/pianoroll/noteDiff";
import { paintRoll, type RollPicture } from "../../../src/features/pianoroll/paint";
import ReplayRow from "../../../src/features/pianoroll/ReplayRow.svelte";
import Transport from "../../../src/features/transport/Transport.svelte";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import { stepNameText } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import { GEOM, take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BOX = { x0: 0, y0: 0, x1: 696, y1: 492 };
const SIZES = { noteH: 11, edge: 2, velBar: 3, velCap: 7, velFull: 64, velMid: 36, endMark: 16, drumGap: 8 };
const CLIP = { start: 0, end: 16 * TPQ };
const colorOf = (r: number[]) => [r[4], r[5], r[6]].join(",");
const WHITE = Array.from(Float32Array.from(rgb("color.gray.10"))).join(",");

/** The shown take: G4 at beat 0, A4 at beat 1 (the wrong one), C5 at beat 2, and a long C3 under them. */
const MINE = take([
  [0, 4 * TPQ, 48, 100],
  [0, TPQ, 67, 100],
  [TPQ, TPQ, 69, 100],
  [2 * TPQ, TPQ, 72, 100],
]);
/** B4 was played at beat 1 in place of the A4. */
const REPLAY: ReplayView = { goes: [2], comes: [{ start: TPQ + 48, length: TPQ - 96, key: 71, velocity: 96 }] };

describe("the notes that go and come", () => {
  const shownTake = G.shownOf(MINE, 0, { from: CLIP.start, to: CLIP.end });

  it("the played notes come as new notes at their song positions, and the replaced ones go", () => {
    const d = diffOfReplay(REPLAY, 4);
    expect(Array.from(d.goes!)).toEqual([0, 0, 1, 0]);
    expect(Array.from(d.kinds)).toEqual([COME_NEW]);
    expect(Array.from(d.ids)).toEqual([0]);
    expect([G.noteStart(d.coming, 0), G.noteEnd(d.coming, 0), d.coming.take.keys[0]]).toEqual([TPQ + 48, 2 * TPQ - 48, 71]);
    // A note that comes outside the clip is still shown: the clip grows to it.
    const far = diffOfReplay({ goes: [], comes: [{ start: 40 * TPQ, length: TPQ, key: 60, velocity: 90 }] }, 4);
    expect(G.noteShown(far.coming, 0)).toBe(true);
    expect(far.goes).toBeNull();
  });

  it("an index past the end of the take is left out", () => {
    expect(diffOfReplay({ goes: [9], comes: [] }, 4).goes).toBeNull();
    expect(diffOfGoing([9], 4)).toBeNull();
  });

  it("while recording only the notes that go are marked; nothing comes from the diff", () => {
    const d = diffOfGoing([1, 3], 4)!;
    expect(Array.from(d.goes!)).toEqual([0, 1, 0, 1]);
    expect(d.coming.take.starts.length).toBe(0);
    expect(diffOfGoing([], 4)).toBeNull();
  });

  function draw(over: Partial<RollPicture>): number[][] {
    const p: RollPicture = {
      g: GEOM,
      sizes: SIZES,
      scale: { root: 0, mode: "major", lock: false, highlight: false },
      meter: { num: 4, den: 4 },
      step: TPQ / 4,
      shown: shownTake,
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
  const rowY = (key: number) => (72 - key) * 12;

  it("the roll draws the note that goes faint and the note that comes as a white frame", () => {
    const d = diffOfReplay(REPLAY, 4);
    const plain = draw({});
    const rects = draw({ diff: d });
    const face = (list: number[][], key: number) => list.find((r) => r[1] === rowY(key) && r[3] === rowY(key) + 11 && r[0] !== 0 && r[2]! - r[0]! > 20)!;
    const a4 = face(plain, 69);
    const faint = goingColor(a4.slice(4, 7) as [number, number, number]);
    face(rects, 69)
      .slice(4, 7)
      .forEach((v, i) => expect(v).toBeCloseTo(faint[i]!, 5));
    // The long C3 and the other notes stay as they were; the frame of the B4 is drawn after the notes.
    for (const key of [48, 67, 72]) expect(colorOf(face(rects, key))).toBe(colorOf(face(plain, key)));
    const added = rects.slice(plain.length);
    const b4 = added.filter((r) => colorOf(r) === WHITE && r[1]! >= rowY(71) && r[3]! <= rowY(71) + 11);
    expect(b4).toHaveLength(4);
    // 40 px a beat: the note that comes is found under the pointer by its number among the played notes.
    expect(comingAt(d, GEOM, 40 + 10, rowY(71) + 5)).toBe(0);
    expect(comingAt(d, GEOM, 40 + 10, rowY(69) + 5)).toBeNull();
  });
});

describe("the notes a recording replaces so far", () => {
  it("only the last message counts, and only for its recording and its take", () => {
    const book = new ReplayGoingBook();
    let calls = 0;
    const stop = book.listen(() => (calls += 1));
    expect(book.of(3, 41)).toBeNull();
    book.receive({ recording: 3, take: 41, notes: [4] });
    book.receive({ recording: 3, take: 41, notes: [4, 5] });
    expect(calls).toBe(2);
    expect(book.of(3, 41)).toEqual([4, 5]);
    expect(book.of(3, 42)).toBeNull();
    expect(book.of(4, 41)).toBeNull();
    // An empty set says nothing goes any more.
    book.receive({ recording: 3, take: 41, notes: [] });
    expect(book.of(3, 41)).toBeNull();
    stop();
    book.receive({ recording: 3, take: 41, notes: [1] });
    expect(calls).toBe(3);
  });
});

describe("the row and the button", () => {
  let host: HTMLElement;
  let made: Record<string, unknown> | null = null;
  beforeEach(() => {
    app.reset();
    host = document.createElement("div");
    document.body.append(host);
  });
  afterEach(() => {
    if (made) void unmount(made);
    made = null;
    host.remove();
  });
  const part = (name: string) => document.querySelector<HTMLElement>(`[data-test="${name}"]`);
  function open(component: typeof ReplayRow | typeof Transport, scene: string, edit: (s: AppState) => void = () => {}): AppState {
    const s = structuredClone(fakeScene(scene)!.state) as AppState;
    edit(s);
    app.setState(s);
    made = mount(component, { target: host });
    flushSync();
    return s;
  }

  it("the row is there only while something played would replace notes of the clip shown", () => {
    open(ReplayRow, "r14N2Off");
    expect(part("pr-replay-row")).toBeNull();
  });

  it("the row's button puts in what was played", () => {
    open(ReplayRow, "r14N2");
    expect(part("pr-replay-row")!.textContent).toContain("弾き直し");
    expect(part("pr-replay-put")!.textContent).toBe("さっきのを、弾き直しとして入れる");
    part("pr-replay-put")!.click();
    expect(app.sent).toEqual([{ type: "replayPlayed" }]);
  });

  it("the row goes while recording", () => {
    open(ReplayRow, "r14N2", (s) => {
      s.transport.state = "recording";
    });
    expect(part("pr-replay-row")).toBeNull();
  });

  it("「弾き直し」 sits after 「重ねる」 in the transport and turns the mode", () => {
    open(Transport, "r14N2");
    const replay = part("transport-replay")!;
    const overdub = part("transport-overdub")!;
    expect(overdub.compareDocumentPosition(replay) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(replay.getAttribute("aria-pressed")).toBe("true");
    expect(overdub.getAttribute("aria-pressed")).toBe("false");
    replay.click();
    expect(app.sent).toEqual([{ type: "setReplay", on: false }]);
  });
});

describe("the fake", () => {
  async function opened(scene: string) {
    const transport = createFakeTransport(fakeScene(scene)!.state);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    const clip = () => s.song.tracks[0]!.clips.find((c) => c.id === N2_CLIP)!;
    const keysAt = async (id: number, from: number) => {
      const t = decodeTake(await transport.takeNotes(id));
      return Array.from(t.starts, (start, i) => [start, t.keys[i]!] as const)
        .filter(([start, key]) => start >= from && key >= 60)
        .map(([, key]) => key);
    };
    return { run, state: () => s, clip, keysAt };
  }

  it("the scene: the right hand of the second bar goes, the left hand and the first bar stay", () => {
    const t = n2Take();
    const r = fakeReplay(t);
    expect(r.goes).toHaveLength(8);
    for (const i of r.goes) {
      expect(t.notes[i]!.key).toBeGreaterThanOrEqual(60);
      expect(t.notes[i]!.start).toBeGreaterThanOrEqual(4 * TPQ);
    }
    expect(r.comes).toHaveLength(8);
    expect(r.comes.every((n) => n.start >= N2_START + 4 * TPQ)).toBe(true);
  });

  it("the two modes are never on together", async () => {
    const f = await opened("r14N2Off");
    await f.run({ type: "setOverdub", on: true });
    await f.run({ type: "setReplay", on: true });
    expect([f.state().transport.overdub, f.state().transport.replay.on]).toEqual([false, true]);
    await f.run({ type: "setOverdub", on: true });
    expect([f.state().transport.overdub, f.state().transport.replay.on]).toEqual([true, false]);
  });

  it("putting in is one step: a new take in the same place, the count of takes as it was", async () => {
    const f = await opened("r14N2");
    const before = f.clip();
    const undo = f.state().song.undoCount;
    expect(await f.keysAt(before.takeId, 4 * TPQ)).toEqual([60, 64, 66, 67, 65, 63, 64, 60]);
    await f.run({ type: "replayPlayed" });
    const after = f.clip();
    expect(f.state().song.undoCount).toBe(undo + 1);
    expect([after.take, after.takes, after.noteCount]).toEqual([1, 1, before.noteCount]);
    expect(after.takeId).not.toBe(before.takeId);
    expect(await f.keysAt(after.takeId, 4 * TPQ)).toEqual([60, 64, 65, 67, 65, 64, 64, 60]);
    expect(f.state().pianoRoll.replay).toBeNull();
    expect(f.state().transport.replay.canPutPlayed).toBe(false);
    // Nothing waits any more: a second press does nothing.
    await f.run({ type: "replayPlayed" });
    expect(f.state().song.undoCount).toBe(undo + 1);
  });
});

describe("the wording", () => {
  it("is in both languages, the card's words as they are", () => {
    expect([texts["transport.replay"].text, texts["transport.replay"].source]).toEqual(["弾き直し", "user"]);
    expect([texts["replay.putPlayed"].text, texts["replay.putPlayed"].source]).toEqual(["さっきのを、弾き直しとして入れる", "user"]);
    expect(enTexts["transport.replay"]).toBeTruthy();
    expect(enTexts["replay.putPlayed"]).toBeTruthy();
    expect(stepNames.replay.text).toBe("弾き直し");
    expect(enStepNames.replay).toBeTruthy();
    expect(stepNameText("replay")).toBe("弾き直し");
  });
});
