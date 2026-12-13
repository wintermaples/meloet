// The 「コード」 lane — chord names and typed names, the cells of the lane, the rows the piano roll lights, the lane in the
// arrange (its boxes, the chord box with its sound while pressed, the scale list of a key change, the menus), 「並べる」 into the lane,
// the track's 「コードについて行く」, the history texts, and the fake's side.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ChordName, ChordQuality, Command, KeyChangeView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { stepWhatText } from "../../../src/features/history/stepText";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { chordRowRects, CHORD_ROW } from "../../../src/features/pianoroll/paint";
import { progressionChords } from "../../../src/features/pianoroll/chords";
import { progressionLane } from "../../../src/features/pianoroll/progression";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import {
  beatHead,
  CHORD_QUALITIES,
  chordKeys,
  chordRows,
  chordText,
  keyAt,
  keyChordNames,
  laneCells,
  parseChord,
  pitchClasses,
  QUALITY_STEPS,
} from "../../../src/features/timeline/chordLane";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import { mapOf } from "../../../src/time/bars";
import { TempoMap } from "../../../src/time/tempoMap";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const scene = (): AppState => fakeScene("r14E7")!.state;
const name = (root: number, quality: ChordQuality): ChordName => ({ root, quality });

describe("chord names (spec 7 A-33, E7)", () => {
  it("names each kind as the piano roll does, the lane's own kinds after the root", () => {
    expect(CHORD_QUALITIES.map((q) => chordText(name(9, q)))).toEqual([
      "A",
      "Am",
      "A7",
      "AM7",
      "Am7",
      "Asus4",
      "Asus2",
      "Adim",
      "Aaug",
      "Am7(♭5)",
      "Adim7",
      "Aadd9",
    ]);
    expect(chordText(name(1, "minor"))).toBe("C#m");
  });

  it("reads typed names: sharps, flats, full-width, other spellings; null for what is no chord", () => {
    expect(parseChord("Am7")).toEqual(name(9, "minorSeventh"));
    expect(parseChord(" F#m ")).toEqual(name(6, "minor"));
    expect(parseChord("B♭")).toEqual(name(10, "major"));
    expect(parseChord("Bb7")).toEqual(name(10, "seventh"));
    expect(parseChord("Ｃｍａｊ７")).toEqual(name(0, "majorSeventh"));
    expect(parseChord("CM7")).toEqual(name(0, "majorSeventh"));
    expect(parseChord("Cm7(b5)")).toEqual(name(0, "halfDim"));
    expect(parseChord("Bø")).toEqual(name(11, "halfDim"));
    expect(parseChord("Cb")).toEqual(name(11, "major"));
    expect(parseChord("e")).toEqual(name(4, "major"));
    expect(parseChord("G°7")).toEqual(name(7, "dimSeventh"));
    expect(parseChord("Dsus")).toEqual(name(2, "sus4"));
    expect(parseChord("C+")).toEqual(name(0, "aug"));
    expect(parseChord("")).toBeNull();
    expect(parseChord("H7")).toBeNull();
    expect(parseChord("C13")).toBeNull();
    expect(parseChord("あ")).toBeNull();
    // Every name the lane shows reads back as itself.
    for (let root = 0; root < 12; root++) for (const q of CHORD_QUALITIES) expect(parseChord(chordText(name(root, q)))).toEqual(name(root, q));
  });

  it("the tones: what pressing sounds (root in C4–B4) and the pitch classes", () => {
    expect(chordKeys(name(9, "minor"))).toEqual([69, 72, 76]);
    expect(chordKeys(name(0, "add9"))).toEqual([60, 64, 67, 74]);
    expect(pitchClasses(name(7, "seventh"))).toEqual([7, 11, 2, 5]);
    expect(Object.keys(QUALITY_STEPS).sort()).toEqual([...CHORD_QUALITIES].sort());
  });
});

describe("the key and the chords a place offers", () => {
  const keys: KeyChangeView[] = [
    { id: 1, tick: 0, key: { root: 0, mode: "major" } },
    { id: 2, tick: 4 * BAR, key: { root: 2, mode: "major" } },
  ];
  const scale = { root: 9, mode: "minor" as const, lock: true };

  it("is the last key change at or before the place, else the locked scale, else none", () => {
    expect(keyAt(keys, 4 * BAR - 1, scale)).toEqual({ root: 0, mode: "major" });
    expect(keyAt(keys, 4 * BAR, scale)).toEqual({ root: 2, mode: "major" });
    expect(keyAt([], 0, scale)).toEqual({ root: 9, mode: "minor" });
    expect(keyAt([], 0, { ...scale, lock: false })).toBeNull();
  });

  it("offers the chords of the key, from its tonic", () => {
    expect(keyChordNames({ root: 0, mode: "major" }).map(chordText)).toEqual(["C", "Dm", "Em", "F", "G", "Am", "Bdim"]);
    expect(keyChordNames({ root: 2, mode: "major" }).map(chordText)).toEqual(["D", "Em", "F#m", "G", "A", "Bm", "C#dim"]);
    expect(keyChordNames(null)).toEqual([]);
  });

  it("a chord written goes to the head of its beat", () => {
    const map = new TempoMap({ tempoBpm: 120, meterNum: 6, meterDen: 8, headRamp: false, tempoPoints: [], meterChanges: [] });
    expect(beatHead(map, 0)).toBe(0);
    expect(beatHead(map, TPQ / 2 + 10)).toBe(TPQ / 2);
    expect(beatHead(map, -5)).toBe(0);
  });
});

describe("the cells of the lane and the rows the piano roll lights", () => {
  const chords = [
    { id: 1, tick: 0, end: BAR, chord: name(0, "major") },
    { id: 2, tick: BAR, end: 3 * BAR, chord: name(9, "minor") },
  ];
  const keys: KeyChangeView[] = [
    { id: 5, tick: 0, key: { root: 0, mode: "major" } },
    { id: 6, tick: 2 * BAR, key: { root: 7, mode: "major" } },
  ];

  it("a key change and a chord at one tick share a cell; each reaches to the next place or the chord's end", () => {
    expect(laneCells(chords, keys).map((c) => [c.tick, c.next, c.chord?.id ?? null, c.key?.id ?? null])).toEqual([
      [0, BAR, 1, 5],
      [BAR, 2 * BAR, 2, null],
      [2 * BAR, Infinity, null, 6],
    ]);
    expect(laneCells(chords, []).at(-1)!.next).toBe(3 * BAR);
  });

  it("lights the rows of each chord's notes over its span, not the highlighted row nor rows outside the locked scale", () => {
    const rows = chordRows(chords, -Infinity, Infinity);
    expect(rows).toEqual([
      { from: 0, to: BAR, pcs: [0, 4, 7] },
      { from: BAR, to: 3 * BAR, pcs: [9, 0, 4] },
    ]);
    // 12 rows from C5 (72) down to C#4 (61); the view is bars 0–2.
    const g = { scrollTick: 0, width: 2 * BAR, ppt: 1, topKey: 72 };
    const scale = { root: 0, mode: "major" as const, lock: false, highlight: true };
    const lit = chordRowRects(g, 12, rows, scale, 64);
    expect(lit).toEqual([
      { from: 0, to: BAR, key: 72 },
      { from: 0, to: BAR, key: 67 },
      { from: BAR, to: 2 * BAR, key: 72 },
      { from: BAR, to: 2 * BAR, key: 69 },
    ]);
    // A chord with a note outside the locked scale: that row is not lit.
    const e7 = chordRows([{ id: 3, tick: 0, end: BAR, chord: name(4, "seventh") }], 0, BAR);
    const locked = chordRowRects(g, 12, e7, { ...scale, lock: true }, null).map((r) => r.key);
    expect(locked).toEqual([71, 64, 62]);
    expect(CHORD_ROW).toBe("color.row.chord");
  });
});

describe("「並べる」 puts the progression's chords into the lane", () => {
  it("one at the head of each bar from the first", () => {
    const s = scene();
    const map = mapOf(s.timeline);
    const lane = progressionLane(progressionChords("royal", { root: 0, mode: "major" }), 1, map);
    expect(lane).toEqual([
      { tick: BAR, chord: name(5, "major") },
      { tick: 2 * BAR, chord: name(7, "major") },
      { tick: 3 * BAR, chord: name(4, "minor") },
      { tick: 4 * BAR, chord: name(9, "minor") },
    ]);
  });
});

describe("the history texts", () => {
  const ctx = () => ({ song: scene().song, library: scene().library });
  it("say the chord, the change, the key and how many", () => {
    expect(stepWhatText({ kind: "writeChord" }, { kind: "chord", chord: name(9, "minorSeventh") }, ctx())).toBe("Am7");
    expect(stepWhatText({ kind: "changeChord" }, { kind: "chordChange", from: name(0, "major"), to: name(9, "minor") }, ctx())).toBe("C → Am");
    expect(stepWhatText({ kind: "writeKeyChange" }, { kind: "key", key: { root: 7, mode: "major" } }, ctx())).toBe("G メジャー");
    expect(
      stepWhatText({ kind: "changeKeyChange" }, { kind: "keyChange", from: { root: 7, mode: "major" }, to: { root: 9, mode: "minor" } }, ctx()),
    ).toBe("G メジャー → A マイナー");
    expect(stepWhatText({ kind: "placeProgression" }, { kind: "chords", count: 4 }, ctx())).toBe("4 コード");
  });
});

describe("「コードについて行く」 of a track's menu", () => {
  it("is a check row of a keys track that is not drums, and sends the switch", () => {
    const s = scene();
    const sent: Command[] = [];
    const rows = trackContextMenu(s, s.song.tracks[0]!, true, (c) => sent.push(c), (l) => l).filter((e): e is MenuRow => e.kind === "row");
    const row = rows.find((r) => r.label === "menu.followChords")!;
    expect(row.checked).toBe(true);
    row.run();
    expect(sent).toEqual([{ type: "setFollowChords", track: 1, on: false }]);
  });
});

// ---- the lane in the arrange ----

const WIDTH = 1000;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => WIDTH }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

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
  contextMenu.open = null;
  dragReading.text = null;
});

function show(state: AppState): void {
  app.setState(state);
  mounted = mount(Arrange, { target });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
function pointer(el: HTMLElement, type: string, clientX: number, clientY = 10): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0 }));
  flushSync();
}
const laneCommands = () =>
  app.sent.filter((c) => ["addChord", "setChord", "moveChord", "addKeyChange", "setKeyChange", "moveKeyChange", "readChords"].includes(c.type));
const menuRows = () => contextMenu.open!.entries.filter((e): e is MenuRow => e.kind === "row");

describe("the 「コード」 lane (spec 3 E7)", () => {
  it("is under the ruler with its head: the key changes and the chords at their ticks, the chosen one marked", () => {
    show(scene());
    expect(text(q('[data-test="chords-head"]'))).toBe("コード");
    expect(qa('[data-test="lane-chord"]').map(text)).toEqual(["C", "Am", "F", "G7", "D"]);
    expect(qa('[data-test="key-change"]').map(text)).toEqual(["調 C メジャー", "調 D メジャー"]);
    expect(qa(".item.selected").map(text)).toEqual(["Am"]);
    const row = q('[data-test="chords-row"]')!;
    expect(row.previousElementSibling!.classList.contains("ruler")).toBe(true);
    expect(row.nextElementSibling!.getAttribute("data-test")).toBe("marker-row");
    // A key change and a chord at one tick are one cell.
    const cells = [...row.querySelectorAll<HTMLElement>(".cell")];
    expect(cells.map((c) => c.style.left)).toEqual(["0px", "64px", "128px", "192px", "256px"]);
  });

  it("is right under the ruler, the 「歌詞」 lane under it, heads in the same order (user)", () => {
    show(fakeScene("r14E7Lyrics")!.state);
    const row = q('[data-test="chords-row"]')!;
    expect(row.previousElementSibling!.classList.contains("ruler")).toBe(true);
    expect(row.nextElementSibling!.getAttribute("data-test")).toBe("lyrics-row");
    expect(q('[data-test="chords-head"]')!.nextElementSibling!.getAttribute("data-test")).toBe("lyrics-head");
  });

  it("is not there with no chords, no key changes and the setting off", () => {
    const s = fakeScene("r14E7")!;
    s.state.timeline.chords = { chords: [], keys: [], followers: [] };
    s.state.workspace.layout = s.bands.layout({ lyricsLane: false, lyricsStrip: false, chordsLane: false });
    show(s.state);
    expect(q('[data-test="chords-row"]')).toBeNull();
    expect(q('[data-test="chords-head"]')).toBeNull();
  });

  it("pressing a chord chooses it; moving it goes to the grid, one intent on release; Esc puts it back", () => {
    show(scene());
    const row = q('[data-test="chords-row"]')!;
    pointer(qa('[data-test="lane-chord"]')[2]!, "pointerdown", 128);
    expect(app.sent.at(-1)).toEqual({ type: "selectTimeline", target: { kind: "chord", id: 953 } });
    pointer(row, "pointermove", 128 + 66);
    expect(dragReading.text).toBe("4. 1. 0000");
    pointer(row, "pointerup", 128 + 66);
    expect(laneCommands()).toEqual([{ type: "moveChord", id: 953, tick: 3 * BAR }]);
    pointer(qa('[data-test="key-change"]')[1]!, "pointerdown", 256);
    pointer(row, "pointermove", 256 + 130);
    expect(cancelDrag()).toBe(true);
    flushSync();
    pointer(row, "pointerup", 256 + 130);
    expect(laneCommands()).toHaveLength(1);
    pointer(qa('[data-test="key-change"]')[1]!, "pointerdown", 256);
    pointer(row, "pointermove", 256 + 130);
    pointer(row, "pointerup", 256 + 130);
    expect(laneCommands().at(-1)).toEqual({ type: "moveKeyChange", id: 962, tick: 6 * BAR });
  });

  it("the chord box stops at 16 characters, also for characters of two UTF-16 units", () => {
    show(scene());
    pointer(q('[data-test="chords-row"]')!, "dblclick", 5 * 64 + 40);
    const field = q('[data-test="chord-field"]') as HTMLInputElement;
    expect(field.hasAttribute("maxlength")).toBe(false);
    field.value = "𠮷".repeat(20);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(field.value).toBe("𠮷".repeat(16));
  });

  it("after release a moved chord keeps its look until the state of the answer's rev; a move core did not take goes back then", async () => {
    show(scene());
    const row = q('[data-test="chords-row"]')!;
    const settle = async () => {
      for (let i = 0; i < 3; i++) await Promise.resolve();
      flushSync();
    };
    // The answer comes before its state.
    app.replyWith(2);
    pointer(qa('[data-test="lane-chord"]')[2]!, "pointerdown", 128);
    pointer(row, "pointermove", 128 + 66);
    pointer(row, "pointerup", 128 + 66);
    await settle();
    expect(row.querySelector(".from")).not.toBeNull();
    app.setRev(1);
    flushSync();
    expect(row.querySelector(".from")).not.toBeNull();
    // The state of that rev did not move the chord (recording began during the drag).
    app.setRev(2);
    flushSync();
    expect(row.querySelector(".from")).toBeNull();

    // An answer that changed nothing (the rev the screen has): back at once.
    pointer(qa('[data-test="lane-chord"]')[2]!, "pointerdown", 128);
    pointer(row, "pointermove", 128 + 66);
    pointer(row, "pointerup", 128 + 66);
    expect(row.querySelector(".from")).not.toBeNull();
    await settle();
    expect(row.querySelector(".from")).toBeNull();
  });

  it("the chord box: a typed name, a press sounds the chord while held (no step), letting go writes it", () => {
    show(scene());
    const row = q('[data-test="chords-row"]')!;
    // An empty place in bar 6, beat 3: a new chord at the head of that beat.
    pointer(row, "dblclick", 5 * 64 + 40);
    const field = q('[data-test="chord-field"]') as HTMLInputElement;
    expect(field.value).toBe("");
    // The key there is D major (the key change at bar 5).
    expect(qa('[data-test="chord-picker"] [data-test="chord-pick"]').slice(0, 7).map(text)).toEqual(["D", "Em", "F#m", "G", "A", "Bm", "C#dim"]);
    field.value = "H9";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(q('[data-test="chord-unread"]')).not.toBeNull();
    field.value = "Bm7";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(laneCommands()).toEqual([{ type: "addChord", tick: 5 * BAR + 2 * TPQ, chord: name(11, "minorSeventh") }]);
    expect(q('[data-test="chord-picker"]')).toBeNull();

    // A chord: its box, pressing 「F」 sounds it, letting go sets it.
    qa('[data-test="lane-chord"]')[1]!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    expect((q('[data-test="chord-field"]') as HTMLInputElement).value).toBe("Am");
    const f = qa('[data-test="chord-picker"] [data-test="chord-pick"]').find((b) => text(b) === "F")!;
    f.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [65, 69, 72], velocity: 100 });
    f.dispatchEvent(new PointerEvent("pointerleave", { bubbles: true }));
    expect(app.sent.at(-1)).toEqual({ type: "audition", keys: [], velocity: 0 });
    expect(laneCommands()).toHaveLength(1);
    f.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    f.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    f.click();
    flushSync();
    expect(laneCommands().at(-1)).toEqual({ type: "setChord", id: 952, chord: name(5, "major") });
    expect(q('[data-test="chord-picker"]')).toBeNull();
  });

  it("a key change opens the scale list; a pick changes it", () => {
    show(scene());
    qa('[data-test="key-change"]')[1]!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    const list = q('[data-test="key-change-list"]')!;
    expect(list).not.toBeNull();
    [...list.querySelectorAll<HTMLButtonElement>("button")].find((b) => text(b) === "マイナー")!.click();
    flushSync();
    expect(laneCommands()).toEqual([{ type: "setKeyChange", id: 962, key: { root: 2, mode: "minor" } }]);
    expect(q('[data-test="key-change-list"]')).toBeNull();
  });

  it("right click: write, put a key change and read from the notes of a keys track; on a chord also change and delete", () => {
    show(scene());
    const row = q('[data-test="chords-row"]')!;
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 8 * 64 + 10 }));
    flushSync();
    expect(menuRows().map((r) => r.label)).toEqual(["menu.writeChord", "menu.addKeyChange", "menu.readChords"]);
    const read = menuRows()[2]!.sub!.filter((e): e is MenuRow => e.kind === "row");
    expect(read.map((r) => r.text)).toEqual(["1 ピアノ"]);
    read[0]!.run();
    expect(laneCommands().at(-1)).toEqual({ type: "readChords", track: 1 });
    menuRows()[1]!.run();
    flushSync();
    const list = q('[data-test="key-change-list"]')!;
    [...list.querySelectorAll<HTMLButtonElement>("button")].find((b) => text(b) === "A")!.click();
    flushSync();
    expect(laneCommands().at(-1)).toEqual({ type: "addKeyChange", tick: 8 * BAR, key: { root: 9, mode: "major" } });

    qa('[data-test="lane-chord"]')[3]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 200 }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "selectTimeline", target: { kind: "chord", id: 954 } });
    expect(menuRows().map((r) => [r.label, r.key ?? null])).toEqual([
      ["menu.changeChord", null],
      ["menu.delete", "Delete"],
      ["menu.writeChord", null],
      ["menu.addKeyChange", null],
      ["menu.readChords", null],
    ]);
    menuRows()[1]!.run();
    expect(app.sent.at(-1)).toEqual({ type: "deleteTimeline", target: { kind: "chord", id: 954 } });
  });

  it("nothing opens or moves while recording", () => {
    const s = scene();
    s.transport.state = "recording";
    show(s);
    const row = q('[data-test="chords-row"]')!;
    pointer(row, "dblclick", 5 * 64 + 40);
    expect(q('[data-test="chord-picker"]')).toBeNull();
    pointer(qa('[data-test="lane-chord"]')[1]!, "pointerdown", 64);
    pointer(row, "pointermove", 64 + 66);
    pointer(row, "pointerup", 64 + 66);
    expect(laneCommands()).toEqual([]);
  });
});

describe("the fake", () => {
  it("writes, changes, moves and deletes chords and key changes as steps; the lane follows", async () => {
    const s = fakeScene("r14E7")!.state;
    s.timeline.chords = { chords: [], keys: [], followers: [] };
    const transport = createFakeTransport(s);
    let state = (await transport.snapshot()).state;
    const undo = state.song.undoCount;
    await transport.send({ type: "addChord", tick: BAR + 100, chord: name(9, "minor") });
    state = (await transport.snapshot()).state;
    expect(state.timeline.chords.chords.map((c) => [c.tick, c.end])).toEqual([[BAR, 4 * BAR]]);
    expect(state.workspace.layout.chordsLane).toBe(true);
    const id = state.timeline.chords.chords[0]!.id;
    expect(state.timeline.selected).toEqual({ kind: "chord", id });
    await transport.send({ type: "setChord", id, chord: name(2, "minor") });
    await transport.send({ type: "moveChord", id, tick: 2 * BAR });
    await transport.send({ type: "addKeyChange", tick: BAR + 5, key: { root: 7, mode: "major" } });
    await transport.send({ type: "setFollowChords", track: 1, on: false });
    state = (await transport.snapshot()).state;
    expect(state.timeline.chords.chords.map((c) => [c.tick, c.chord])).toEqual([[2 * BAR, name(2, "minor")]]);
    expect(state.timeline.chords.keys.map((k) => k.tick)).toEqual([BAR]);
    expect(state.timeline.chords.followers).toEqual([]);
    expect(state.song.undoCount).toBe(undo + 4);
    await transport.send({ type: "deleteTimeline", target: { kind: "chord", id } });
    await transport.send({ type: "deleteTimeline", target: { kind: "keyChange", id: state.timeline.chords.keys[0]!.id } });
    state = (await transport.snapshot()).state;
    expect(state.timeline.chords.chords).toEqual([]);
    expect(state.workspace.layout.chordsLane).toBe(false);
    await transport.send({ type: "setChordsLane", on: true });
    state = (await transport.snapshot()).state;
    expect(state.workspace.chordsLane).toBe(true);
    expect(state.workspace.layout.chordsLane).toBe(true);
  });
});
