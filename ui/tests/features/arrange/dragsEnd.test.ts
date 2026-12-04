// The arrange's own drags (the clip drag, the box select, the ruler's loop, the overview's frame) end once: a release the
// part does not hear (its capture lost) still ends the drag with at most one intent, the part taken away during the drag
// ends it with none, and Esc still cancels.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command } from "../../../src/bridge";
import { arrangeOf } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { cancelDrag, dragReading, pointerHeld } from "../../../src/state/drag.svelte";
import { arrangeView, DEFAULT_ARRANGE_BAR, prView } from "../../../src/state/view.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  dragReading.text = null;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  dragReading.text = null;
  arrangeView.barPx = DEFAULT_ARRANGE_BAR;
  Object.assign(prView, { scrollTick: 0, areaWidth: 0, follow: true, focus: "arrange" });
});

const clip = (id: number, fromBar: number, toBar: number): ClipView => ({
  id,
  name: `c${id}`,
  start: (fromBar - 1) * BAR,
  end: (toBar - 1) * BAR,
  take: 1,
  takes: 1,
  takeId: 100 + id,
  takeOffset: 0,
  noteCount: 0,
  audio: null,
  comp: [],
});

/** Track 1: clips on bars 1–5 and 5–9; track 2: bars 3–5. 1 bar is 64 px, rows are 64 high. `overview`: the arrange as the overview over an open piano roll. */
const song = (overview = false): AppState =>
  app.stateWith((s) => {
    s.song.tracks = [
      { ...s.song.tracks[0]!, id: 1, number: 1, clips: [clip(1, 1, 5), clip(3, 5, 9)] },
      { ...s.song.tracks[0]!, id: 2, number: 2, clips: [clip(5, 3, 5)] },
    ];
    s.arrange = arrangeOf(3);
    if (overview) s.workspace.layout = { ...s.workspace.layout, arrangeOverview: true, arrangeHeight: 40, lower: [{ band: "pianoRoll", height: 600 }] };
  });

function show(state: AppState): void {
  app.setState(state);
  mounted = mount(Arrange, { target });
  flushSync();
}
/** The arrange's part goes away while the button is held: the layout turns the arrange into the overview, or back. */
function turn(overview: boolean): void {
  app.setState(song(overview));
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
function pointer(el: EventTarget, type: string, x: number, y = 10, buttons = type === "pointerup" ? 0 : 1): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, buttons }));
  flushSync();
}
const intents = () => app.sent.filter((c: Command) => c.type !== "selectClip");

describe("the clip drag", () => {
  it("a release the clip area does not hear ends the drag with one MoveClips", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 300, 30);
    pointer(q(".lanes")!, "pointermove", 366, 30);
    pointer(document.body, "pointerup", 366, 30);
    expect(intents()).toEqual([{ type: "moveClips", clips: [3], ticks: BAR, tracks: 0, copy: false }]);
    expect(dragReading.text).toBeNull();
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
    // A later move with no button held drags nothing.
    pointer(q(".lanes")!, "pointermove", 430, 30, 0);
    expect(dragReading.text).toBeNull();
  });

  it("the clip area taken away during the drag ends it, and nothing is sent", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 300, 30);
    pointer(q(".lanes")!, "pointermove", 366, 30);
    turn(true);
    pointer(document.body, "pointermove", 430, 30);
    pointer(document.body, "pointerup", 430, 30);
    expect(intents()).toEqual([]);
    expect(dragReading.text).toBeNull();
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("a dragged clip whose track goes away ends the drag as Esc does: the button is not held any more", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 150, 94);
    pointer(q(".lanes")!, "pointermove", 214, 94);
    app.setState(app.stateWith((s) => (s.song.tracks = song().song.tracks.slice(0, 1))));
    flushSync();
    expect(pointerHeld()).toBe(false);
    pointer(document.body, "pointerup", 214, 94);
    expect(intents()).toEqual([]);
  });

  it("Esc cancels, and the release after it sends nothing", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 300, 30);
    pointer(q(".lanes")!, "pointermove", 366, 30);
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(q(".drag-clip")).toBeNull();
    expect(pointerHeld()).toBe(false);
    pointer(document.body, "pointerup", 366, 30);
    expect(intents()).toEqual([]);
  });
});

describe("the box select", () => {
  it("a release the clip area does not hear ends it with one SelectClips", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 700, 30);
    pointer(q(".lanes")!, "pointermove", 100, 100);
    expect(q('[data-test="arrange-box"]')).not.toBeNull();
    pointer(document.body, "pointerup", 100, 100);
    expect(intents()).toEqual([{ type: "selectClips", clips: [1, 3, 5], mode: "replace" }]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("the clip area taken away during it ends it, and nothing is sent", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 700, 30);
    pointer(q(".lanes")!, "pointermove", 100, 100);
    turn(true);
    pointer(document.body, "pointerup", 100, 100);
    expect(intents()).toEqual([]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("Esc cancels, and the release after it sends nothing", () => {
    show(song());
    pointer(q(".lanes")!, "pointerdown", 700, 30);
    pointer(q(".lanes")!, "pointermove", 100, 100);
    expect(cancelDrag()).toBe(true);
    pointer(document.body, "pointerup", 100, 100);
    expect(intents()).toEqual([]);
    expect(pointerHeld()).toBe(false);
  });
});

describe("the ruler's loop drag", () => {
  it("a release the ruler does not hear ends it with one SetLoop", () => {
    show(song());
    pointer(q(".ruler.bars")!, "pointerdown", 256);
    pointer(q(".ruler.bars")!, "pointermove", 512);
    pointer(document.body, "pointerup", 512);
    expect(intents()).toEqual([{ type: "setLoop", fromBar: 5, toBar: 9 }]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("the ruler taken away during the drag ends it, and nothing is sent", () => {
    show(song());
    pointer(q(".ruler.bars")!, "pointerdown", 256);
    pointer(q(".ruler.bars")!, "pointermove", 512);
    turn(true);
    pointer(document.body, "pointerup", 512);
    expect(intents()).toEqual([]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("Esc cancels, and the release after it sends nothing", () => {
    show(song());
    pointer(q(".ruler.bars")!, "pointerdown", 256);
    pointer(q(".ruler.bars")!, "pointermove", 512);
    expect(cancelDrag()).toBe(true);
    pointer(document.body, "pointerup", 512);
    expect(intents()).toEqual([]);
    expect(pointerHeld()).toBe(false);
  });
});

describe("the overview's frame drag", () => {
  const hadH = Object.getOwnPropertyDescriptor(proto, "clientHeight");
  beforeAll(() => Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => 39 }));
  afterAll(() => hadH && Object.defineProperty(proto, "clientHeight", hadH));
  beforeEach(() => Object.assign(prView, { scrollTick: 0, areaWidth: 1280, quarterPx: 80 }));

  it("a release the overview does not hear ends it: a later move with no button scrolls nothing", () => {
    show(song(true));
    pointer(q(".overview-slot")!, "pointerdown", 100);
    pointer(q(".overview-slot")!, "pointermove", 164);
    expect(prView.scrollTick).toBeCloseTo(BAR, 5);
    pointer(document.body, "pointerup", 164);
    pointer(q(".overview-slot")!, "pointermove", 228, 10, 0);
    expect(prView.scrollTick).toBeCloseTo(BAR, 5);
    expect(app.sent).toEqual([]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("the overview taken away during the drag ends it as Esc does", () => {
    show(song(true));
    pointer(q(".overview-slot")!, "pointerdown", 100);
    pointer(q(".overview-slot")!, "pointermove", 164);
    turn(false);
    pointer(document.body, "pointermove", 228);
    pointer(document.body, "pointerup", 228);
    expect(prView.scrollTick).toBe(0);
    expect(app.sent).toEqual([]);
    expect(cancelDrag()).toBe(false);
    expect(pointerHeld()).toBe(false);
  });

  it("Esc cancels: the piano roll goes back, and the release after it moves nothing", () => {
    show(song(true));
    pointer(q(".overview-slot")!, "pointerdown", 100);
    pointer(q(".overview-slot")!, "pointermove", 164);
    expect(cancelDrag()).toBe(true);
    expect(prView.scrollTick).toBe(0);
    pointer(document.body, "pointermove", 228);
    pointer(document.body, "pointerup", 228);
    expect(prView.scrollTick).toBe(0);
    expect(pointerHeld()).toBe(false);
  });
});
