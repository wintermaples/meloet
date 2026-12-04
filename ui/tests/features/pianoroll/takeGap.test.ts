// The whole piano roll band between the state that names a new take (an edit of notes) and that take's notes
// (docs/architecture.md 16, "Drawing holds, sending does not"): every part draws exactly what it drew before, then all
// of them change in one frame; an intent carries the ids and indexes of one take, or is not sent.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, TakeNotes } from "../../../src/bridge";
import { createFakeTransport, encodeTake, fakeScene, keyCounts } from "../../../scenes";
import { decodeTake, NO_FROM } from "../../../src/bridge/take";
import { attachKeys } from "../../../src/commands/keydown";
import { ccLanes, ccList, prPanels } from "../../../src/features/pianoroll/band.svelte";
import { pedalFix } from "../../../src/features/pianoroll/pedalFix.svelte";
import { pickedComing } from "../../../src/features/pianoroll/takeCompare.svelte";
import * as G from "../../../src/features/pianoroll/geom";
import PianoRoll from "../../../src/features/pianoroll/PianoRoll.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { Batch } from "../../../src/gl/batch";
import { closeContextMenu, contextMenu } from "../../../src/parts/menu/contextMenuState.svelte";
import { runFrameCallbacks, watchSlots, type GlSlot } from "../../../src/gl/slot";
import { DEFAULT_ROW_PX, prView, pxPerTick, rowHeight } from "../../../src/state/view.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import { settle, SlowTakes } from "../../support/slow-takes";

const book = vi.hoisted(() => ({ takes: null as unknown as import("../../support/slow-takes").SlowTakes }));

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  takeNotes: (id: number) => book.takes.get(id),
  peekTakeNotes: (id: number) => book.takes.peek(id),
}));

// jsdom does not measure sizes: the note area is 696 × 492.
const W = 696;
const H = 492;
const proto = HTMLElement.prototype;
const hadW = Object.getOwnPropertyDescriptor(proto, "clientWidth");
const hadH = Object.getOwnPropertyDescriptor(proto, "clientHeight");
beforeAll(() => {
  Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => W });
  Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => H });
});
afterAll(() => {
  if (hadW) Object.defineProperty(proto, "clientWidth", hadW);
  if (hadH) Object.defineProperty(proto, "clientHeight", hadH);
});

/** The id of the take the edit makes. */
const NEW = 900;
let serial = 100;

let mounted: Record<string, unknown> | null = null;
let statusLine: Record<string, unknown> | null = null;
let target: HTMLElement;
let detachKeys: () => void = () => {};
const slots = new Map<HTMLElement, GlSlot>();
let stopWatch: () => void = () => {};

beforeEach(() => {
  app.reset();
  book.takes = new SlowTakes();
  prPanels.list = true;
  prPanels.inspector = true;
  ccLanes.open = [];
  ccList.open = false;
  pedalFix.open = false;
  prView.tool = "select";
  prView.rowPx = DEFAULT_ROW_PX;
  prView.quarterPx = 80;
  prView.topKey = 72;
  prView.scrollTick = 0;
  prView.follow = false;
  prView.shownClip = null;
  prView.focus = "pianoRoll";
  slots.clear();
  stopWatch = watchSlots({
    attach: (node, slot) => slots.set(node, slot),
    update: (node, slot) => slots.set(node, slot),
    detach: (node) => slots.delete(node),
  });
  target = document.createElement("div");
  document.body.append(target);
  detachKeys = attachKeys({ state: () => app.current.state, send: (c) => void app.send(c), nav: { platform: "Linux x86_64" } });
});
afterEach(() => {
  detachKeys();
  if (mounted) unmount(mounted);
  mounted = null;
  if (statusLine) unmount(statusLine);
  statusLine = null;
  target.remove();
  stopWatch();
  prView.focus = "arrange";
});

const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const pointer = (el: Element, type: string, init: PointerEventInit) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, ...init }));
const key = (k: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

/** One frame: the state arrives (after the bridge let go of the takes it no longer names) and the screen draws. */
function patch(s: AppState): AppState {
  book.takes.follow(s);
  app.setState(s);
  flushSync();
  return s;
}

/** Everything the band draws: its HTML, and what each of its WebGL slots paints. */
function drawn(): { html: string; pictures: string } {
  const pictures: string[] = [];
  for (const [node, slot] of slots) {
    if (!target.contains(node)) continue;
    if (slot.kind !== "paint") {
      pictures.push(JSON.stringify(slot));
      continue;
    }
    const out = new Batch();
    out.clip(0, 0, W, H);
    slot.paint(out, { x0: 0, y0: 0, x1: W, y1: H }, { dpr: 1, scale: 100, isDown: () => false });
    pictures.push(JSON.stringify(out.rects().map((r) => Array.from(r))));
  }
  return { html: target.innerHTML, pictures: pictures.join("\n") };
}

/** What the inspector says of the selected notes, and whether its two quantize buttons look usable. */
const inspector = () => ({
  position: text(q('[data-test="inspector-position"]')),
  keys: text(q('[data-test="inspector-keys"]')),
  quantize: q('[data-test="quantize-apply"]')?.getAttribute("aria-disabled"),
  restore: q('[data-test="quantize-restore"]')?.getAttribute("aria-disabled"),
});

interface Opened {
  /** The state before the edit, and the take it shows (three notes selected: D4 E4 F4). */
  a: AppState;
  before: TakeNotes;
  /** The state after the edit: take NEW in the same clip, with its first two notes selected. */
  b: AppState;
}

/**
 * The scene pianoRoll, shown; and the answer to an edit that moved the selected notes two keys up.
 * `change` changes the state before the edit; with `status` the status line is drawn under the band.
 */
async function opened(change?: (a: AppState, before: TakeNotes) => void, status = false, scene = "pianoRoll"): Promise<Opened> {
  const a = fakeScene(scene)!.state;
  // The shown take outlives the band (state/shown.svelte.ts): another song each time, so none is taken over from the test before.
  a.song.serial = ++serial;
  const clip = a.song.tracks[0]!.clips.find((c) => c.id === a.arrange.pianoRollClip)!;
  const fake = createFakeTransport(a);
  const bytes = await fake.takeNotes(clip.takeId);
  const before = decodeTake(bytes);
  book.takes.putBytes(before.id, bytes);
  if (before.origin !== 0) book.takes.putBytes(before.origin, await fake.takeNotes(before.origin));
  change?.(a, before);
  const moved = new Set(a.pianoRoll.selectedNotes.flatMap((r) => Array.from({ length: r.end - r.start }, (_, i) => r.start + i)));
  // With no note selected the edit is one that leaves every note and control point as it was.
  const same = bytes.slice(0);
  new DataView(same).setUint32(4, NEW, true);
  book.takes.putBytes(
    NEW,
    moved.size === 0 ? same : encodeTake({
      id: NEW,
      length: before.length,
      origin: before.origin === 0 ? undefined : before.origin,
      notes: Array.from(before.starts, (start, i) => ({
        start,
        length: before.lengths[i]!,
        key: before.keys[i]! + (moved.has(i) ? 2 : 0),
        velocity: before.velocities[i]!,
        from: before.froms[i] === NO_FROM ? undefined : before.froms[i],
      })),
    }),
  );
  const b = structuredClone(a);
  b.song.tracks[0]!.clips.find((c) => c.id === clip.id)!.takeId = NEW;
  b.song.undoCount += 1;
  b.pianoRoll.take = NEW;
  b.pianoRoll.selectedNotes = [{ start: 0, end: 2 }];

  patch(a);
  mounted = mount(PianoRoll, { target, props: { height: 400 } });
  if (status) statusLine = mount(StatusLine, { target: target.appendChild(document.createElement("div")) });
  flushSync();
  await book.takes.arriveAll();
  flushSync();
  if (!change && scene === "pianoRoll") expect(inspector().keys).toBe("D4 E4 F4");
  app.sent.length = 0;
  return { a, before, b };
}

/** Where note `i` of the shown take lies in the note area (client px; jsdom's boxes are all at 0, 0). */
function noteAt(take: TakeNotes, clipStart: number, i: number): { clientX: number; clientY: number } {
  const g: G.RollGeom = { scrollTick: prView.scrollTick, ppt: pxPerTick(100), topKey: prView.topKey, rowH: rowHeight(100), width: W, height: H };
  const at = { clientX: G.tickToX(g, clipStart + take.starts[i]!) + 3, clientY: G.keyToY(g, take.keys[i]!) + 3 };
  expect(at.clientX).toBeGreaterThan(0);
  expect(at.clientX).toBeLessThan(W);
  expect(at.clientY).toBeGreaterThan(0);
  expect(at.clientY).toBeLessThan(H);
  return at;
}

describe("what the band draws through the gap", () => {
  it("every part draws exactly what it drew before the answer, for every frame until the notes arrive", async () => {
    const { b } = await opened();
    const before = drawn();
    patch(b);
    expect(drawn()).toEqual(before);
    // More frames pass: other states arrive, promises and timers of the page run.
    for (let frame = 0; frame < 3; frame++) {
      patch({ ...b, transport: { ...b.transport } });
      await settle();
      flushSync();
      expect(drawn()).toEqual(before);
    }
    expect(book.takes.waits(NEW)).toBe(true);
  });

  it("the notes arrive: every part changes in that one frame, and nothing changes after it", async () => {
    const { b } = await opened();
    const before = drawn();
    const said = inspector();
    patch(b);
    book.takes.answer(NEW);
    // Only promise chains run here (no timer, no frame): what follows is the frame the notes arrive in.
    for (let turn = 0; turn < 50; turn++) await Promise.resolve();
    flushSync();
    const arrived = drawn();
    expect(arrived.html).not.toBe(before.html);
    expect(arrived.pictures).not.toBe(before.pictures);
    // The first two notes of the new take are selected (C3 G3 in the scene): the fields say them.
    expect(inspector().keys).toBe("C3 G3");
    expect(inspector().position).not.toBe(said.position);
    await settle();
    flushSync();
    expect(drawn()).toEqual(arrived);
  });

  it("the band looks the same as one opened on the answer with its notes already here", async () => {
    const { b } = await opened();
    patch(b);
    await book.takes.arriveAll();
    flushSync();
    const held = drawn();
    unmount(mounted!);
    slots.clear();
    mounted = mount(PianoRoll, { target, props: { height: 400 } });
    flushSync();
    await settle();
    flushSync();
    expect(drawn().pictures).toBe(held.pictures);
    expect(inspector()).toEqual({ position: expect.any(String), keys: "C3 G3", quantize: "false", restore: "false" });
  });
});

describe("what the gap must not change early", () => {
  it("the count of notes in the note list's heading stays until the notes arrive (the edit removed three notes)", async () => {
    const { a, b } = await opened();
    const before = drawn();
    const id = a.arrange.pianoRollClip;
    const fewer = structuredClone(b);
    fewer.song.tracks[0]!.clips.find((c) => c.id === id)!.noteCount -= 3;
    patch(fewer);
    expect(drawn().html).toBe(before.html);
  });

  it("while the song plays, the keys and notes that sound stay lit (the band and the status line)", async () => {
    // The play position is inside the first selected note.
    const { b } = await opened((a, before) => {
      const clip = a.song.tracks[0]!.clips.find((c) => c.id === a.arrange.pianoRollClip)!;
      const note = a.pianoRoll.selectedNotes[0]!.start;
      a.transport = { ...a.transport, state: "playing", position: clip.start + clip.takeOffset + before.starts[note]! + 10 };
      a.status.message = null;
    }, true);
    const frame = () => {
      runFrameCallbacks();
      flushSync();
    };
    frame();
    frame();
    const before = drawn();
    patch(b);
    frame();
    frame();
    expect(drawn()).toEqual(before);
  });

  it("a recording ended in the shown clip: the take before is drawn without what was selected in it, as before this rule", async () => {
    const { a, b } = await opened();
    const id = a.arrange.pianoRollClip!;
    const recording = { id: 1, track: a.song.tracks[0]!.id, from: 0, clip: id, lap: 0, take: 2, overdub: true };
    patch({ ...a, transport: { ...a.transport, state: "recording", recording } });
    // "Stopped" still names the take before; the recorded take comes with the next state.
    patch(a);
    expect(inspector().keys).toBe("D4 E4 F4");
    patch(b);
    expect(inspector().keys).not.toBe("D4 E4 F4");
  });

  it("「ペダルのにごり取り」: the box says what was found in the take that is drawn, and 「直す」 looks unusable and sends nothing", async () => {
    pedalFix.open = true;
    const { b } = await opened(undefined, false, "r14O2");
    const found = () => [text(q('[data-test="pedal-found"]')), [...target.querySelectorAll('[data-test="pedal-row"]')].map((r) => r.innerHTML)];
    const fix = () => q('[data-test="pedal-fix"]')!;
    const before = found();
    expect(before[0]).toMatch(/\d/);
    expect(fix().getAttribute("aria-disabled")).toBe("false");
    // Rust has not looked for spots in the new take yet.
    patch({ ...b, pianoRoll: { ...b.pianoRoll, pedal: { ...b.pianoRoll.pedal!, spots: [] } } });
    expect(found()).toEqual(before);
    expect(fix().getAttribute("aria-disabled")).toBe("true");
    fix().click();
    expect(app.sent.filter((c) => c.type === "fixPedal")).toEqual([]);
  });

  it("「ペダルのにごり取り」: once the new take's notes are drawn, 「直す」 is usable again and names that take", async () => {
    pedalFix.open = true;
    const { b } = await opened(undefined, false, "r14O2");
    const fix = () => q('[data-test="pedal-fix"]')!;
    patch(b);
    expect(fix().getAttribute("aria-disabled")).toBe("true");
    await book.takes.arriveAll();
    flushSync();
    expect(fix().getAttribute("aria-disabled")).toBe("false");
    fix().click();
    expect(app.sent.filter((c) => c.type === "fixPedal")).toEqual([expect.objectContaining({ type: "fixPedal", take: NEW })]);
  });

  it("「テイク N とくらべる」: the row of the takes says how many notes differ in the take that is drawn, and 「こちらをもらう」 looks unusable and sends nothing", async () => {
    const OTHER = 950;
    const { b } = await opened((s, take) => {
      const clip = s.song.tracks[0]!.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
      clip.takes = 2;
      const notes = Array.from(take.starts, (start, i) => ({ start, length: take.lengths[i]!, key: take.keys[i]!, velocity: take.velocities[i]! }));
      book.takes.putBytes(OTHER, encodeTake({ id: OTHER, length: take.length, notes }));
      s.pianoRoll.compare = { other: OTHER, number: 2, offset: 0, onlyMine: [0, 1], onlyTheirs: [2], changed: [] };
    });
    const row = () => ({ differ: text(q('[data-test="pr-take-differ"]')), from: q('[data-test="pr-take-from"]')!.getAttribute("aria-disabled") });
    const before = row();
    expect(before.differ).toMatch(/3/);
    expect(before.from).toBeNull();
    // After the edit the takes differ in other notes, and nothing of the new take is selected.
    const c = structuredClone(b);
    c.pianoRoll.compare = { ...c.pianoRoll.compare!, onlyMine: [], onlyTheirs: [] };
    c.pianoRoll.selectedNotes = [];
    patch(c);
    expect(row()).toEqual({ ...before, from: "true" });
    q('[data-test="pr-take-from"]')!.click();
    expect(app.sent).toEqual([]);
    await book.takes.arriveAll();
    flushSync();
    expect(row()).not.toEqual(before);
  });
});

describe("the status line through the gap", () => {
  it("the sentence with every name of the selected notes is made from the take that is drawn and what was selected in it", async () => {
    // Seven notes are selected, of more than four names: the message is cut with 「…」 and holds the whole sentence.
    const { b } = await opened((a, before) => {
      const keys = Array.from(before.keys.slice(4, 11));
      a.pianoRoll.selectedNotes = [{ start: 4, end: 11 }];
      a.status.message = { id: "summary", loopBars: null, nothingSelected: false, notes: { count: 7, keys: keys.slice(0, 4), quantized: false, names: keyCounts(keys) } };
    }, true);
    const whole = () => target.querySelector("footer.status .message")!.getAttribute("data-cut-whole");
    const before = whole();
    expect(before).toContain("選択 7 ノート");
    // The answer's selection (the first two notes) is of the new take; its message is not what is looked at here.
    patch(b);
    expect(whole()).toBe(before);
  });
});

describe("intents in the gap carry one take's id and indexes, or are not sent", () => {
  const edits = (sent: readonly Command[]) => sent.filter((c) => "take" in c);

  it("keys that act on Rust's selection (Delete, Q, Mod+D, ↑) send nothing; after the notes arrive they name the new take and its selection", async () => {
    const { b } = await opened();
    patch(b);
    for (const k of ["Delete", "q", "ArrowUp"]) key(k);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "d", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(edits(app.sent)).toEqual([]);
    await book.takes.arriveAll();
    flushSync();
    key("Delete");
    expect(edits(app.sent)).toEqual([{ type: "deleteNotes", take: NEW, notes: [0, 1] }]);
  });

  it("the inspector's buttons look as they did and send nothing; after the notes arrive they name the new take and its selection", async () => {
    const { b } = await opened();
    const looked = inspector();
    expect(looked.quantize).toBe("false");
    patch(b);
    expect(inspector()).toEqual(looked);
    q('[data-test="quantize-apply"]')!.click();
    q('[data-test="quantize-restore"]')!.click();
    const fields = target.querySelectorAll("input").length;
    q('[data-test="inspector-position"]')!.click();
    flushSync();
    expect(app.sent).toEqual([]);
    // The field of 「位置」 does not open to be typed in.
    expect(target.querySelectorAll("input").length).toBe(fields);
    await book.takes.arriveAll();
    flushSync();
    q('[data-test="quantize-apply"]')!.click();
    expect(app.sent).toEqual([{ type: "quantize", take: NEW, notes: [0, 1] }]);
    q('[data-test="inspector-position"]')!.click();
    flushSync();
    expect(target.querySelectorAll("input").length).toBe(fields + 1);
  });

  it("a press on a note in the note area names the shown take and that note in it (Rust drops it: the id is old); the drag it starts ends when the notes arrive", async () => {
    const { a, before, b } = await opened();
    const clip = a.song.tracks[0]!.clips.find((c) => c.id === a.arrange.pianoRollClip)!;
    const note = a.pianoRoll.selectedNotes[0]!.start;
    const at = noteAt(before, clip.start + clip.takeOffset, note);
    patch(b);
    const area = q(".notes .area")!;
    pointer(area, "pointerdown", at);
    pointer(area, "pointermove", { clientX: at.clientX + 40, clientY: at.clientY });
    flushSync();
    // Rust's selection is of the new take, so the note counts as not selected: the press selects it, in the take that is shown.
    expect(app.sent).toEqual([{ type: "selectNotes", take: before.id, notes: [note], mode: "replace" }]);
    await book.takes.arriveAll();
    flushSync();
    pointer(area, "pointerup", { clientX: at.clientX + 40, clientY: at.clientY });
    flushSync();
    expect(app.sent).toEqual([{ type: "selectNotes", take: before.id, notes: [note], mode: "replace" }]);
  });

  it("a right press on a note opens no menu and selects nothing (the menu's rows would act on the new take's selection); after the notes arrive it does both", async () => {
    const { a, before, b } = await opened();
    const clip = a.song.tracks[0]!.clips.find((c) => c.id === a.arrange.pianoRollClip)!;
    const at = noteAt(before, clip.start + clip.takeOffset, 3);
    patch(b);
    const area = q(".notes .area")!;
    closeContextMenu();
    const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, ...at });
    area.dispatchEvent(e);
    flushSync();
    expect(e.defaultPrevented).toBe(true);
    expect(contextMenu.open).toBeNull();
    expect(app.sent).toEqual([]);
    await book.takes.arriveAll();
    flushSync();
    const g: G.RollGeom = { scrollTick: prView.scrollTick, ppt: pxPerTick(100), topKey: prView.topKey, rowH: rowHeight(100), width: W, height: H };
    const now = book.takes.peek(NEW)!;
    const atNew = { clientX: G.tickToX(g, clip.start + clip.takeOffset + now.starts[3]!) + 3, clientY: G.keyToY(g, now.keys[3]!) + 3 };
    area.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, ...atNew }));
    flushSync();
    expect(contextMenu.open).not.toBeNull();
    expect(app.sent).toEqual([{ type: "selectNotes", take: NEW, notes: [3], mode: "replace" }]);
    closeContextMenu();
  });

  it("「テイク N とくらべる」: a press on a note that comes picks it only while the take drawn is Rust's", async () => {
    // The other take has every note of the shown one and one more, at a place where the shown take has none.
    const OTHER = 950;
    const extra = { start: 1920, length: 960, key: 75, velocity: 80 };
    let at = -1;
    const { a, before, b } = await opened((s, take) => {
      const notes = Array.from(take.starts, (start, i) => ({ start, length: take.lengths[i]!, key: take.keys[i]!, velocity: take.velocities[i]! }));
      expect(notes.some((n) => n.key === extra.key)).toBe(false);
      at = notes.findIndex((n) => n.start > extra.start || (n.start === extra.start && n.key > extra.key));
      if (at < 0) at = notes.length;
      notes.splice(at, 0, extra);
      book.takes.putBytes(OTHER, encodeTake({ id: OTHER, length: take.length, notes }));
      s.pianoRoll.compare = { other: OTHER, number: 2, offset: 0, onlyMine: [], onlyTheirs: [at], changed: [] };
    });
    const clip = a.song.tracks[0]!.clips.find((c) => c.id === a.arrange.pianoRollClip)!;
    const g: G.RollGeom = { scrollTick: prView.scrollTick, ppt: pxPerTick(100), topKey: prView.topKey, rowH: rowHeight(100), width: W, height: H };
    const where = { clientX: G.tickToX(g, clip.start + clip.takeOffset + extra.start) + 3, clientY: G.keyToY(g, extra.key) + 3 };
    const area = q(".notes .area")!;
    const press = () => {
      pointer(area, "pointerdown", where);
      pointer(area, "pointerup", where);
      flushSync();
    };
    void before;
    patch(b);
    press();
    // Nothing is picked for the new take from the picture of the take before.
    expect(pickedComing(b.pianoRoll)).toEqual([]);
    expect(pickedComing(a.pianoRoll)).toEqual([]);
    await book.takes.arriveAll();
    flushSync();
    press();
    expect(pickedComing(b.pianoRoll)).toEqual([at]);
  });

  it("control points: a press in a CC lane and on a row of the CC list name the shown take", async () => {
    ccLanes.open = ["pitchBend"];
    ccList.open = true;
    const { a, before, b } = await opened(undefined, false, "pianoRollCc");
    const point = a.pianoRoll.selectedControls[0]!.start;
    patch(b);
    const body = q('[data-test="pr-lane-pitchBend"] .body')!;
    pointer(body, "pointerdown", { clientX: 2, clientY: 2 });
    pointer(body, "pointerup", { clientX: 2, clientY: 2 });
    flushSync();
    q<HTMLElement>(`[data-test="cc-list-rows"] [data-at="${point}"]`)!.click();
    expect(app.sent.length).toBeGreaterThan(0);
    expect(app.sent.at(-1)).toEqual({ type: "selectControls", take: before.id, points: [point], mode: "replace" });
    // Not one intent names the new take: its indexes are not on the screen yet.
    expect(app.sent.filter((c) => "take" in c && c.take !== before.id)).toEqual([]);
  });

  it("a press on a row of the note list names the shown take and that row's note", async () => {
    const { before, b } = await opened();
    patch(b);
    const row = q<HTMLElement>('[data-test="note-list-rows"] [data-at="1"]')!;
    row.click();
    expect(app.sent).toEqual([{ type: "selectNotes", take: before.id, notes: [1], mode: "replace" }]);
  });
});

describe("presses in the gap that need no index carry the take the state names", () => {
  it("a note the ear-copy desk found is written into the new take", async () => {
    // One note found on a row in view, where the shown take has no note.
    const found = { start: 3 * TPQ, end: 4 * TPQ, cents: 7000 };
    const { a, b } = await opened((s, take) => {
      const clip = s.song.tracks[0]!.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
      const head = clip.start + clip.takeOffset;
      const under = Array.from(take.keys).some((k, i) => k === 70 && head + take.starts[i]! < found.end && head + take.starts[i]! + take.lengths[i]! > found.start);
      expect(under).toBe(false);
      s.pianoRoll.ear = { ...fakeScene("r14E12")!.state.pianoRoll.ear!, notes: [found] };
    });
    b.pianoRoll.ear = a.pianoRoll.ear;
    const g: G.RollGeom = { scrollTick: prView.scrollTick, ppt: pxPerTick(100), topKey: prView.topKey, rowH: rowHeight(100), width: W, height: H };
    const where = { clientX: G.tickToX(g, found.start) + 3, clientY: G.keyToY(g, 70) + 3 };
    const area = q(".notes .area")!;
    patch(b);
    pointer(area, "pointerdown", where);
    pointer(area, "pointerup", where);
    flushSync();
    expect(app.sent.filter((c) => c.type === "addNote")).toEqual([{ type: "addNote", take: NEW, start: found.start, length: TPQ, key: 70, velocity: expect.any(Number) }]);
  });

  it("「真ん中をとる」 makes the middle take in place of the new take", async () => {
    const three = (s: AppState) => (s.song.tracks[0]!.clips.find((c) => c.id === s.arrange.pianoRollClip)!.takes = 3);
    const { b } = await opened(three);
    three(b);
    patch(b);
    q('[data-test="pr-take-median"]')!.click();
    flushSync();
    [...document.querySelectorAll<HTMLButtonElement>('[data-test="pr-take-median-list"] button')].at(-1)!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "medianTake", take: NEW, numbers: [1, 2, 3] }]);
  });
});

describe("the look of a note drag after release", () => {
  /** Drags the first selected note two rows up and lets go; the answer names rev 1. */
  async function moved(): Promise<Opened> {
    const o = await opened();
    const clip = o.a.song.tracks[0]!.clips.find((c) => c.id === o.a.arrange.pianoRollClip)!;
    const note = o.a.pianoRoll.selectedNotes[0]!.start;
    // The middle of the note, away from its edges (a press there would change its length).
    const at = { ...noteAt(o.before, clip.start + clip.takeOffset, note), clientX: noteAt(o.before, clip.start + clip.takeOffset + o.before.lengths[note]! / 2, note).clientX };
    const to = { clientX: at.clientX, clientY: at.clientY - 2 * rowHeight(100) };
    const area = q(".notes .area")!;
    app.replyWith(1);
    pointer(area, "pointerdown", at);
    pointer(area, "pointermove", to);
    pointer(area, "pointerup", to);
    flushSync();
    expect(app.sent.filter((c) => c.type !== "audition")).toEqual([expect.objectContaining({ type: "moveNotes", take: o.before.id, keys: 2 })]);
    return o;
  }

  it("the moved notes stay where they were let go until the new take's notes are drawn, also when the answer comes before its state", async () => {
    const { b } = await moved();
    const released = drawn();
    // The answer comes first: its state (a patch of 8 KiB or more goes by a fetch of its own) is not here yet.
    await settle();
    flushSync();
    expect(drawn()).toEqual(released);
    // The state of that rev names the new take, whose notes are not here yet.
    app.setRev(1);
    patch(b);
    expect(drawn()).toEqual(released);
    await book.takes.arriveAll();
    flushSync();
    expect(drawn()).not.toEqual(released);
  });

  it("the state of the answer left the take as it was (core did nothing): the notes go back then", async () => {
    const { a } = await moved();
    const released = drawn();
    await settle();
    flushSync();
    expect(drawn()).toEqual(released);
    app.setRev(1);
    patch(structuredClone(a));
    expect(drawn()).not.toEqual(released);
  });
});
