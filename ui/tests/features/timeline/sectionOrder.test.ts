// The section lane — where a dragged box may go and the intent of a drag, the row of 「並べかえの試し聞き」, where the
// play line is while another order is heard, the lane in the arrange (boxes, drag, Alt, a press, the menu), the box of the row, the
// texts, and the fake's side.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { SECTION_ORDER_MAX, type AppState, type Command, type HeardPieceView, type SectionBoxView, type Telemetry } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { fakeHeardPieces } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import { asSong, heardEntry, songTick } from "../../../src/time/heard";
import { boxColor, dropAt, dropPlaces, entriesOf, entryOfFlat, flatOrder, flatStart, moveCommand, movedEntry, orderOf, orderUsable, pruned, retimed, sameOrder, TIMES_MAX } from "../../../src/features/timeline/sectionLane";
import { closeSectionOrder, sectionOrder, sectionOrderBack } from "../../../src/features/timeline/sectionOrder.svelte";
import { stepNameText, t } from "../../../src/text";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const box = (marker: number, from: number, to: number, bars: number | null = (to - from) / BAR, color: number | null = null): SectionBoxView => ({
  marker,
  name: `S${marker}`,
  color,
  from,
  to,
  bars,
});
// Three sections: bars 1–2, 3–6, 7–8.
const BOXES = [box(1, 0, 2 * BAR), box(2, 2 * BAR, 6 * BAR), box(3, 6 * BAR, 8 * BAR)];

describe("where a box may go and what a drag sends", () => {
  it("the places are the heads of the boxes and the end of the last", () => {
    expect(dropPlaces(BOXES)).toEqual([
      { before: 1, tick: 0 },
      { before: 2, tick: 2 * BAR },
      { before: 3, tick: 6 * BAR },
      { before: null, tick: 8 * BAR },
    ]);
    expect(dropPlaces([])).toEqual([]);
  });

  it("a place that is not the head of a bar is left out: only next to a box that can move", () => {
    // A marker inside bar 2: the boxes on both sides of it do not move.
    const off = [box(1, 0, BAR + TPQ, null), box(4, BAR + TPQ, 2 * BAR, null), box(2, 2 * BAR, 6 * BAR)];
    expect(dropPlaces(off)).toEqual([
      { before: 2, tick: 2 * BAR },
      { before: null, tick: 6 * BAR },
    ]);
    expect(dropPlaces([box(1, 0, BAR + 10, null)])).toEqual([]);
  });

  it("the nearest place takes the drop", () => {
    const places = dropPlaces(BOXES);
    expect(dropAt(places, BAR - 1)).toEqual({ before: 1, tick: 0 });
    expect(dropAt(places, BAR + 1)).toEqual({ before: 2, tick: 2 * BAR });
    expect(dropAt(places, 100 * BAR)).toEqual({ before: null, tick: 8 * BAR });
    expect(dropAt([], 0)).toBeNull();
  });

  it("a move to its own ends does nothing; a copy goes anywhere; a box off the bars never moves", () => {
    const [a, b] = BOXES;
    const places = dropPlaces(BOXES);
    expect(moveCommand(b!, places[0]!, false)).toEqual({ type: "moveSection", marker: 2, before: 1, copy: false });
    expect(moveCommand(b!, places[3]!, false)).toEqual({ type: "moveSection", marker: 2, before: null, copy: false });
    expect(moveCommand(b!, places[1]!, false)).toBeNull();
    expect(moveCommand(b!, places[2]!, false)).toBeNull();
    expect(moveCommand(b!, places[2]!, true)).toEqual({ type: "moveSection", marker: 2, before: 3, copy: true });
    expect(moveCommand(a!, null, false)).toBeNull();
    expect(moveCommand(box(9, 0, BAR + 1, null), places[3]!, true)).toBeNull();
  });

  it("a box has its track color, or gray.7", () => {
    expect(boxColor(null)).toBe("var(--color-gray-7)");
    expect(boxColor(3)).toBe("var(--color-track-3)");
  });
});

describe("the row of 「並べかえの試し聞き」", () => {
  it("starts as the song is, and that is no change", () => {
    const row = orderOf(BOXES);
    expect(row).toEqual([
      { marker: 1, times: 1 },
      { marker: 2, times: 1 },
      { marker: 3, times: 1 },
    ]);
    expect(sameOrder(BOXES, row)).toBe(true);
    expect(sameOrder(BOXES, movedEntry(row, 2, -1))).toBe(false);
    expect(sameOrder(BOXES, retimed(row, 0, 1))).toBe(false);
    expect(sameOrder(BOXES, row.slice(0, 2))).toBe(false);
  });

  it("an entry is its section so many times; the intents get them one by one", () => {
    const row = retimed(retimed(orderOf(BOXES), 2, 1), 2, 1);
    expect(flatOrder(row)).toEqual([1, 2, 3, 3, 3]);
    expect([0, 1, 2, 4, 5].map((i) => entryOfFlat(row, i))).toEqual([0, 1, 2, 2, -1]);
    expect([0, 1, 2].map((i) => flatStart(row, i))).toEqual([0, 1, 2]);
    expect(flatStart(retimed(row, 0, 3), 1)).toBe(4);
    expect(entriesOf([3, 3, 1, 3])).toEqual([
      { marker: 3, times: 2 },
      { marker: 1, times: 1 },
      { marker: 3, times: 1 },
    ]);
    expect(entriesOf([])).toEqual([]);
  });

  it("the buttons: earlier, later, more and fewer times, inside their ends", () => {
    const row = orderOf(BOXES);
    expect(movedEntry(row, 0, 1).map((e) => e.marker)).toEqual([2, 1, 3]);
    expect(movedEntry(row, 0, -1)).toEqual(row);
    expect(movedEntry(row, 2, 1)).toEqual(row);
    expect(retimed(row, 1, -1)[1]!.times).toBe(1);
    let many = row;
    for (let i = 0; i < 40; i++) many = retimed(many, 1, 1);
    expect(many[1]!.times).toBe(TIMES_MAX);
  });

  it("can be heard and used with an entry, not too many, and only when every box of the song can move", () => {
    const row = orderOf(BOXES);
    expect(orderUsable(BOXES, row, SECTION_ORDER_MAX)).toBe(true);
    expect(orderUsable(BOXES, [], SECTION_ORDER_MAX)).toBe(false);
    expect(orderUsable(BOXES, row, 2)).toBe(false);
    expect(orderUsable([box(1, 0, BAR + 1, null)], [{ marker: 1, times: 1 }], SECTION_ORDER_MAX)).toBe(false);
    expect(SECTION_ORDER_MAX).toBe(256);
  });

  it("drops the entries of a section that is gone", () => {
    const row = [...orderOf(BOXES), { marker: 2, times: 3 }];
    expect(pruned(row, [BOXES[0]!, BOXES[2]!]).map((e) => e.marker)).toEqual([1, 3]);
  });
});

describe("where the play line is while another order is heard", () => {
  // The song from bar 3 on: 「3 → 2 → 3」 then what is after the last box.
  const lead = [box(2, 2 * BAR, 6 * BAR), box(3, 6 * BAR, 8 * BAR)];
  const pieces = fakeHeardPieces(lead, [3, 2, 3])!;

  it("the pieces: what is before the first box, the boxes asked for, and the tail", () => {
    expect(pieces).toEqual<HeardPieceView[]>([
      { at: 0, from: 0, to: 2 * BAR, entry: null },
      { at: 2 * BAR, from: 6 * BAR, to: 8 * BAR, entry: 0 },
      { at: 4 * BAR, from: 2 * BAR, to: 6 * BAR, entry: 1 },
      { at: 8 * BAR, from: 6 * BAR, to: 8 * BAR, entry: 2 },
      { at: 10 * BAR, from: 8 * BAR, to: null, entry: null },
    ]);
  });

  it("a tick of what is heard is a tick of the song, and an entry of the order", () => {
    expect(songTick(pieces, BAR)).toBe(BAR);
    expect(songTick(pieces, 2 * BAR)).toBe(6 * BAR);
    expect(songTick(pieces, 4 * BAR - 1)).toBe(8 * BAR - 1);
    expect(songTick(pieces, 4 * BAR + TPQ)).toBe(2 * BAR + TPQ);
    expect(songTick(pieces, 9 * BAR)).toBe(7 * BAR);
    expect(songTick(pieces, 12 * BAR)).toBe(10 * BAR);
    expect(songTick([], 77)).toBe(77);
    expect([0, 2 * BAR, 5 * BAR, 9 * BAR, 11 * BAR].map((tick) => heardEntry(pieces, tick))).toEqual([null, 0, 1, 2, null]);
  });

  it("the telemetry's position becomes a place of the song, only while playing and only while one is heard", () => {
    const reading = (tick: number, state: "playing" | "stopped") =>
      ({ seq: 1, position: { tick, ticksPerUs: 0.003, state, countInBeatsLeft: 0, lap: 0 } }) as unknown as Telemetry;
    const mapped = asSong(reading(4 * BAR + 5, "playing"), pieces);
    expect(mapped.position).toEqual({ tick: 2 * BAR + 5, ticksPerUs: 0.003, state: "playing", countInBeatsLeft: 0, lap: 0 });
    const raw = reading(4 * BAR + 5, "playing");
    expect(asSong(raw, null)).toBe(raw);
    const stopped = reading(4 * BAR, "stopped");
    expect(asSong(stopped, pieces)).toBe(stopped);
    const none = { seq: 1, position: null } as unknown as Telemetry;
    expect(asSong(none, pieces)).toBe(none);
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
  closeSectionOrder();
  sectionOrder.shut = false;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  dragReading.text = null;
  closeSectionOrder();
});

const scene = (name = "r14K1"): AppState => fakeScene(name)!.state;
function show(state: AppState): void {
  app.setState(state);
  mounted = mount(Arrange, { target });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
function pointer(el: HTMLElement, type: string, clientX: number, more: MouseEventInit = {}): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY: 10, button: 0, ...more }));
  flushSync();
}
function press(el: HTMLElement | null): void {
  el!.click();
  flushSync();
}
const sectionCommands = () =>
  app.sent.filter((c) => ["moveSection", "reorderSections", "setSectionColor", "jumpToSection", "hearSections", "endHearSections"].includes(c.type));
const menuRows = () => contextMenu.open!.entries.filter((e): e is MenuRow => e.kind === "row");
// 64 px a bar: 「イントロ」 bars 1–4, 「Aメロ」 5–9, 「サビ」 from bar 10.
const X = { intro: 0, a: 256, chorus: 576 };

describe("the section lane (spec 3 K1)", () => {
  it("is under the ruler, above the marker row, with a box for each section: its name, its color, its place", () => {
    show(scene());
    expect(text(q('[data-test="sections-head"]'))).toBe("セクション 並べかえ");
    const boxes = qa('[data-test="section-box"]');
    expect(boxes.map(text)).toEqual(["イントロ", "Aメロ", "サビ"]);
    expect(boxes.map((b) => b.style.left)).toEqual(["0px", "256px", "576px"]);
    expect(boxes.map((b) => b.style.width).slice(0, 2)).toEqual(["256px", "320px"]);
    expect(boxes.map((b) => b.style.borderLeftColor)).toEqual(["var(--color-gray-7)", "var(--color-track-2)", "var(--color-track-4)"]);
    const row = q('[data-test="sections-row"]')!;
    expect(row.previousElementSibling!.classList.contains("ruler")).toBe(true);
    expect(row.nextElementSibling!.getAttribute("data-test")).toBe("marker-row");
    expect(q('[data-test="sections-head"]')!.previousElementSibling!.classList.contains("title-row")).toBe(true);
  });

  it("is above 「コード」 and 「歌詞」", () => {
    const s = fakeScene("r14E7Lyrics")!;
    s.state.timeline.markers = [{ id: 1, tick: 0, name: "A", section: "usable" }];
    s.state.timeline.sections = { boxes: [box(1, 0, 4 * BAR)], heard: null, jump: null };
    show(s.state);
    const row = q('[data-test="sections-row"]')!;
    expect(row.previousElementSibling!.classList.contains("ruler")).toBe(true);
    expect(row.nextElementSibling!.getAttribute("data-test")).toBe("chords-row");
    expect(q('[data-test="sections-head"]')!.nextElementSibling!.getAttribute("data-test")).toBe("chords-head");
  });

  it("is not there in a song with no section", () => {
    show(fakeScene("r14E7")!.state);
    expect(q('[data-test="sections-row"]')).toBeNull();
    expect(q('[data-test="sections-head"]')).toBeNull();
  });

  it("a box held and moved goes to the place the dotted line shows, as one intent on release; the original place keeps a border", () => {
    show(scene());
    const row = q('[data-test="sections-row"]')!;
    pointer(qa('[data-test="section-box"]')[2]!, "pointerdown", X.chorus + 20);
    expect(q('[data-test="section-drop"]')).toBeNull();
    // Near the head of 「Aメロ」.
    pointer(row, "pointermove", X.a + 30);
    expect(q('[data-test="section-drop"]')!.style.left).toBe("256px");
    expect(q(".from")!.style.left).toBe("576px");
    expect(dragReading.text).toBe("5. 1. 0000");
    expect(app.sent).toEqual([]);
    pointer(row, "pointermove", X.intro + 10);
    expect(q('[data-test="section-drop"]')!.style.left).toBe("0px");
    pointer(row, "pointerup", X.intro + 10);
    expect(sectionCommands()).toEqual([{ type: "moveSection", marker: 3, before: 1, copy: false }]);
    expect(q('[data-test="section-drop"]')).toBeNull();
    expect(dragReading.text).toBeNull();
  });

  it("with Alt it is a copy; dropped on its own ends nothing is sent; Esc puts it back", () => {
    show(scene());
    const row = q('[data-test="sections-row"]')!;
    const boxes = () => qa('[data-test="section-box"]');
    pointer(boxes()[1]!, "pointerdown", X.a + 20);
    pointer(row, "pointermove", X.chorus + 10, { altKey: true });
    expect(q('[data-test="section-drop"]')!.classList.contains("copy")).toBe(true);
    pointer(row, "pointerup", X.chorus + 10, { altKey: true });
    expect(sectionCommands()).toEqual([{ type: "moveSection", marker: 2, before: 3, copy: true }]);
    // Its own end, without Alt.
    pointer(boxes()[1]!, "pointerdown", X.a + 20);
    pointer(row, "pointermove", X.chorus + 10);
    pointer(row, "pointerup", X.chorus + 10);
    expect(sectionCommands()).toHaveLength(1);
    pointer(boxes()[1]!, "pointerdown", X.a + 20);
    pointer(row, "pointermove", X.intro + 10);
    expect(cancelDrag()).toBe(true);
    flushSync();
    pointer(row, "pointerup", X.intro + 10);
    expect(sectionCommands()).toHaveLength(1);
    expect(cancelDrag()).toBe(false);
  });

  it("a press without a move sends the song to the box; a box that waits has its mark", () => {
    show(scene());
    const row = q('[data-test="sections-row"]')!;
    pointer(qa('[data-test="section-box"]')[2]!, "pointerdown", X.chorus + 20);
    pointer(row, "pointerup", X.chorus + 20);
    expect(sectionCommands()).toEqual([{ type: "jumpToSection", marker: 3 }]);
    unmount(mounted!);
    show(scene("r14K1Jump"));
    expect(qa('[data-test="section-box"]').map((b) => b.classList.contains("waiting"))).toEqual([false, false, true]);
  });

  it("a box off the bars does not move, and nothing moves while recording or while another order is heard", () => {
    const s = scene();
    s.timeline.sections = { ...s.timeline.sections, boxes: s.timeline.sections.boxes.map((b, i) => (i === 1 ? { ...b, bars: null } : b)) };
    show(s);
    let row = q('[data-test="sections-row"]')!;
    expect(qa('[data-test="section-box"]').map((b) => b.classList.contains("still"))).toEqual([false, true, false]);
    pointer(qa('[data-test="section-box"]')[1]!, "pointerdown", X.a + 20);
    pointer(row, "pointermove", X.intro + 10);
    expect(q('[data-test="section-drop"]')).toBeNull();
    pointer(row, "pointerup", X.intro + 10);
    expect(sectionCommands()).toEqual([{ type: "jumpToSection", marker: 2 }]);
    unmount(mounted!);
    app.reset();
    show(scene("r14K1Heard"));
    row = q('[data-test="sections-row"]')!;
    pointer(qa('[data-test="section-box"]')[2]!, "pointerdown", X.chorus + 20);
    pointer(row, "pointermove", X.intro + 10);
    expect(q('[data-test="section-drop"]')).toBeNull();
    pointer(row, "pointerup", X.intro + 10);
    expect(sectionCommands().filter((c) => c.type === "moveSection")).toEqual([]);
  });

  it("the menu of a box names it, colors it and opens the row", () => {
    show(scene());
    qa('[data-test="section-box"]')[1]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: X.a + 20, clientY: 10 }));
    flushSync();
    const rows = menuRows();
    expect(rows.map((r) => r.label)).toEqual(["menu.renameMarker", "menu.trackColor", "menu.sectionOrder"]);
    rows[0]!.run();
    expect(app.sent.at(-1)).toEqual({ type: "openMarkerName", id: 2 });
    const colors = rows[1]!.sub!.filter((e): e is MenuRow => e.kind === "row");
    expect(colors.map((r) => r.text ?? t(r.label))).toEqual(["色 1", "色 2", "色 3", "色 4", "色 5", "色なし"]);
    expect(colors.map((r) => r.checked)).toEqual([false, true, false, false, false, false]);
    colors[4]!.run();
    colors[5]!.run();
    expect(sectionCommands()).toEqual([
      { type: "setSectionColor", marker: 2, color: 5 },
      { type: "setSectionColor", marker: 2, color: null },
    ]);
    rows[2]!.run();
    flushSync();
    expect(q('[data-test="section-order"]')).not.toBeNull();
  });
});

describe("the box of 「並べかえの試し聞き」", () => {
  const entries = () => qa('[data-test="section-order-entry"]').map(text);
  const button = (name: string) => q(`[data-test="section-order-${name}"]`) as HTMLButtonElement;

  it("opens from the lane's head with the song as it is: nothing to make yet", () => {
    show(scene());
    press(q('[data-test="sections-order"]'));
    expect(text(q('[data-test="section-order"] .m-name'))).toBe("並べかえの試し聞き");
    expect(entries()).toEqual(["イントロ", "Aメロ", "サビ"]);
    expect(button("apply").disabled).toBe(true);
    expect(text(button("apply"))).toBe("この順にする");
    expect(button("hear").disabled).toBe(false);
    expect(button("earlier").disabled).toBe(true);
    expect(button("fewer").disabled).toBe(true);
  });

  it("the row is put in order with its buttons, heard from the chosen box, and made the song as one intent", () => {
    show(scene());
    press(q('[data-test="sections-order"]'));
    // 「サビ」 first, twice; 「イントロ」 out; 「Aメロ」 once more at the end.
    press(qa('[data-test="section-order-entry"]')[2]!);
    press(button("earlier"));
    press(button("earlier"));
    press(button("more"));
    expect(entries()).toEqual(["サビ×2", "イントロ", "Aメロ"]);
    press(qa('[data-test="section-order-entry"]')[1]!);
    press(button("remove"));
    expect(entries()).toEqual(["サビ×2", "Aメロ"]);
    press(qa('[data-test="section-order-add"]')[1]!);
    expect(entries()).toEqual(["サビ×2", "Aメロ", "Aメロ"]);
    expect(app.sent).toEqual([]);
    // Heard from the chosen box: the third entry is the fourth of the order.
    press(button("hear"));
    expect(sectionCommands()).toEqual([{ type: "hearSections", order: [3, 3, 2, 2], from: 3 }]);
    press(button("apply"));
    expect(sectionCommands().at(-1)).toEqual({ type: "reorderSections", order: [3, 3, 2, 2] });
    expect(q('[data-test="section-order"]')).toBeNull();
  });

  it("while it is heard: 「止める」, the box that sounds is lit, and a change of the row ends it", () => {
    show(scene("r14K1Heard"));
    // The screen came to a song that is heard: the box of that order is there.
    expect(entries()).toEqual(["サビ", "Aメロ", "サビ"]);
    expect(text(button("hear"))).toBe("止める");
    app.setHeardEntry(1);
    flushSync();
    expect(qa('[data-test="section-order-entry"]').map((e) => e.classList.contains("sounding"))).toEqual([false, true, false]);
    press(button("more"));
    expect(sectionCommands()).toEqual([{ type: "endHearSections" }]);
    press(button("hear"));
    expect(sectionCommands()).toEqual([{ type: "endHearSections" }, { type: "endHearSections" }]);
  });

  it("while recording, 「順番」 shows the disabled look and a press opens nothing", () => {
    const s = structuredClone(scene());
    s.transport = { ...s.transport, state: "recording" };
    show(s);
    const order = q('[data-test="sections-order"]') as HTMLButtonElement;
    expect(order.disabled).toBe(false);
    expect(order.getAttribute("aria-disabled")).toBe("true");
    press(order);
    expect(q('[data-test="section-order"]')).toBeNull();
  });

  it("「順番」 pressed again while an order is heard keeps showing that order", () => {
    show(scene("r14K1Heard"));
    expect(entries()).toEqual(["サビ", "Aメロ", "サビ"]);
    app.setHeardEntry(2);
    flushSync();
    press(q('[data-test="sections-order"]'));
    expect(text(button("hear"))).toBe("止める");
    expect(entries()).toEqual(["サビ", "Aメロ", "サビ"]);
    expect(qa('[data-test="section-order-entry"]').map((e) => e.classList.contains("sounding"))).toEqual([false, false, true]);
  });

  it("「閉じる」 and Esc close it and end what is heard; a press outside does not", () => {
    show(scene("r14K1Heard"));
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    expect(q('[data-test="section-order"]')).not.toBeNull();
    press(button("close"));
    expect(sectionCommands()).toEqual([{ type: "endHearSections" }]);
    expect(sectionOrder.open).toBeNull();
    expect(sectionOrderBack()).toBe(false);
  });
});

describe("texts and the fake", () => {
  it("the steps have their names, with the section as 「（何を）」", () => {
    expect(stepNameText("moveSection")).toBe("セクションを動かす");
    expect(stepNameText("copySection")).toBe("セクションを複製");
    expect(stepNameText("reorderSections")).toBe("セクションを並べかえる");
    expect(stepNameText("setSectionColor")).toBe("セクションの色を変える");
    expect(t("sections.times", { count: 2 })).toBe("×2");
  });

  it("the fake: boxes follow the markers, a color is a step, a press waits while playing, an order is heard and ended", async () => {
    const s = fakeScene("r14K1")!;
    expect(s.state.timeline.sections.boxes.map((b) => [b.marker, b.name, b.color, b.from / BAR, b.bars])).toEqual([
      [1, "イントロ", null, 0, 4],
      [2, "Aメロ", 2, 4, 5],
      [3, "サビ", 4, 9, s.state.timeline.sections.boxes[2]!.bars],
    ]);
    const transport = createFakeTransport(s.state);
    let state: AppState = s.state;
    const send = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    await send({ type: "setSectionColor", marker: 1, color: 5 });
    expect(state.timeline.sections.boxes[0]!.color).toBe(5);
    await send({ type: "setSectionColor", marker: 1, color: 9 });
    expect(state.timeline.sections.boxes[0]!.color).toBe(5);
    // A marker added: one more box, the colors kept.
    await send({ type: "addMarker", name: "B", tick: 6 * BAR });
    expect(state.timeline.sections.boxes.map((b) => [b.name, b.color])).toEqual([
      ["イントロ", 5],
      ["Aメロ", 2],
      ["B", null],
      ["サビ", 4],
    ]);
    await send({ type: "jumpToSection", marker: 3 });
    expect(state.transport.position).toBe(9 * BAR);
    await send({ type: "hearSections", order: [3, 1], from: 0 });
    expect(state.timeline.sections.heard!.order).toEqual([3, 1]);
    expect(state.transport.state).toBe("playing");
    await send({ type: "jumpToSection", marker: 1 });
    expect(state.timeline.sections.jump).toBeNull();
    await send({ type: "endHearSections" });
    expect(state.timeline.sections.heard).toBeNull();
    expect(state.transport.state).toBe("stopped");
    await send({ type: "hearSections", order: [], from: 0 });
    expect(state.timeline.sections.heard).toBeNull();
  });
});
