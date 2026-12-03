// 「パンチ」 and 「録音の範囲」 (spec 3): what a press on the ruler begins and the range a drag gives (punchGeom.ts),
// the bar on the ruler (PunchRange.svelte) and the switch in the transport.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeScene } from "../../../scenes";
import { cancelDrag } from "../../../src/state/drag.svelte";
import { punchDragRange, startPunchDrag } from "../../../src/features/timeline/punchGeom";
import PunchRange from "../../../src/features/timeline/PunchRange.svelte";
import Transport from "../../../src/features/transport/Transport.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 7680;
/** 100 px to a bar. */
const xOf = (tick: number) => (tick / BAR) * 100;
const range = { start: BAR, end: 3 * BAR };

describe("a press in the ruler's lower half", () => {
  it("with Alt draws a new range from there", () => {
    expect(startPunchDrag(null, 150, BAR, true, xOf, 6)).toEqual({ kind: "draw", anchor: BAR });
    expect(startPunchDrag(range, 200, 2 * BAR, true, xOf, 6)).toEqual({ kind: "draw", anchor: 2 * BAR });
  });
  it("without Alt is not ours unless it is on an edge", () => {
    expect(startPunchDrag(null, 150, BAR, false, xOf, 6)).toBeNull();
    expect(startPunchDrag(range, 200, 2 * BAR, false, xOf, 6)).toBeNull();
    expect(startPunchDrag(range, 107, BAR, false, xOf, 6)).toBeNull();
  });
  it("on an edge moves that edge, with Alt or without", () => {
    expect(startPunchDrag(range, 106, BAR, false, xOf, 6)).toEqual({ kind: "edge", other: 3 * BAR });
    expect(startPunchDrag(range, 94, BAR, true, xOf, 6)).toEqual({ kind: "edge", other: 3 * BAR });
    expect(startPunchDrag(range, 300, 3 * BAR, false, xOf, 6)).toEqual({ kind: "edge", other: BAR });
  });
  it("where both edges are as near, takes the end", () => {
    const narrow = { start: BAR, end: BAR + 480 };
    const mid = (xOf(narrow.start) + xOf(narrow.end)) / 2;
    expect(startPunchDrag(narrow, mid, BAR, false, xOf, 6)).toEqual({ kind: "edge", other: BAR });
  });
});

describe("the range a drag gives", () => {
  it("is from the press to the pointer, either way", () => {
    const d = { kind: "draw", anchor: 2 * BAR } as const;
    expect(punchDragRange(d, 4 * BAR)).toEqual({ start: 2 * BAR, end: 4 * BAR });
    expect(punchDragRange(d, BAR)).toEqual({ start: BAR, end: 2 * BAR });
    expect(punchDragRange(d, 2 * BAR)).toBeNull();
  });
  it("keeps the other edge, and an edge pulled past it swaps with it", () => {
    const start = { kind: "edge", other: 3 * BAR } as const;
    expect(punchDragRange(start, 2 * BAR)).toEqual({ start: 2 * BAR, end: 3 * BAR });
    expect(punchDragRange(start, 5 * BAR)).toEqual({ start: 3 * BAR, end: 5 * BAR });
    expect(punchDragRange(start, 3 * BAR)).toBeNull();
    expect(punchDragRange(start, -200)).toEqual({ start: 0, end: 3 * BAR });
  });
});

describe("「パンチ」 and the range on the screen", () => {
  let mounted: Record<string, unknown> | null = null;
  let ruler: HTMLElement;
  beforeEach(() => {
    app.reset();
    ruler = document.createElement("div");
    // A ruler 20 px high at the page's top left.
    ruler.getBoundingClientRect = () => ({ left: 0, top: 0, right: 1000, bottom: 20, width: 1000, height: 20, x: 0, y: 0, toJSON: () => ({}) });
    document.body.append(ruler);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    ruler.remove();
  });

  /** 100 px to a bar, snapping to bars. */
  const view = { pxPerTick: 100 / BAR, scrollX: 0, width: 1000 };
  const snap = (tick: number) => Math.round(tick / BAR) * BAR;
  function show(props: { range: { start: number; end: number } | null; on: boolean; busy?: boolean }): void {
    if (mounted) unmount(mounted);
    app.setState(fakeScene("r13V4")!.state);
    mounted = mount(PunchRange, { target: ruler, props: { view, snap, busy: false, ...props } });
    flushSync();
  }
  const mark = () => ruler.querySelector<HTMLElement>('[data-test="punch-range"]');
  const place = (el: HTMLElement | null) => (el ? [parseFloat(el.style.left), parseFloat(el.style.width)] : null);
  function pointer(type: string, x: number, y: number, keys: { altKey?: boolean; shiftKey?: boolean } = {}): MouseEvent {
    const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, ...keys });
    ruler.dispatchEvent(e);
    flushSync();
    return e;
  }

  it("the transport has the switch right of the loop's, accent while on, and pressing sends togglePunch", () => {
    app.setState(fakeScene("r13V4")!.state);
    const target = document.createElement("div");
    document.body.append(target);
    const shown = mount(Transport, { target });
    flushSync();
    const button = target.querySelector<HTMLElement>('[data-test="transport-punch"]')!;
    expect([button.textContent?.trim(), button.classList.contains("on"), button.getAttribute("aria-pressed")]).toEqual(["パンチ", true, "true"]);
    const loop = target.querySelector('[data-test="transport-loop"]')!;
    expect(loop.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    button.click();
    expect(app.sent).toEqual([{ type: "togglePunch" }]);
    unmount(shown);
    target.remove();
  });

  it("the bar is shown only while the switch is on", () => {
    show({ range, on: true });
    expect(place(mark())).toEqual([100, 200]);
    show({ range, on: false });
    expect(mark()).toBeNull();
  });

  it("Alt + drag in the lower half draws a range to the grid, as one intent on release", () => {
    show({ range: null, on: false });
    // The upper half and a drag without Alt are the ruler's own.
    expect(pointer("pointerdown", 210, 5, { altKey: true }).defaultPrevented).toBe(false);
    expect(pointer("pointerdown", 210, 15).defaultPrevented).toBe(false);
    pointer("pointerup", 210, 15);
    expect(pointer("pointerdown", 210, 15, { altKey: true }).defaultPrevented).toBe(true);
    pointer("pointermove", 380, 15, { altKey: true });
    expect(place(mark())).toEqual([200, 200]);
    expect(app.sent).toEqual([]);
    pointer("pointerup", 380, 15);
    expect(app.sent).toEqual([{ type: "setPunchRange", start: 2 * BAR, end: 4 * BAR }]);
  });

  it("an edge moves without Alt; Shift does not snap; the old place keeps a border while dragging", () => {
    show({ range, on: true });
    pointer("pointerdown", 303, 15);
    pointer("pointermove", 425, 15, { shiftKey: true });
    expect(place(mark())).toEqual([100, 325]);
    expect(place(ruler.querySelector<HTMLElement>(".origin"))).toEqual([100, 200]);
    pointer("pointerup", 425, 15, { shiftKey: true });
    expect(app.sent).toEqual([{ type: "setPunchRange", start: BAR, end: Math.round(4.25 * BAR) }]);
  });

  it("Esc puts the range back and sends nothing; so does a press that does not move", () => {
    show({ range, on: true });
    pointer("pointerdown", 100, 15);
    pointer("pointermove", 210, 15);
    expect(place(mark())).toEqual([200, 100]);
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(place(mark())).toEqual([100, 200]);
    pointer("pointerup", 210, 15);
    pointer("pointerdown", 100, 15);
    pointer("pointerup", 100, 15);
    expect(app.sent).toEqual([]);
  });

  it("after release the bar keeps the new range until the state of the answer's rev; a range core kept goes back then", async () => {
    show({ range, on: true });
    app.setRev(3);
    // Other states come between the release and the state of the answer (R was pressed during the drag).
    app.replyWith(5);
    pointer("pointerdown", 303, 15);
    pointer("pointermove", 500, 15);
    pointer("pointerup", 500, 15);
    expect(app.sent).toEqual([{ type: "setPunchRange", start: BAR, end: 5 * BAR }]);
    for (let i = 0; i < 3; i++) await Promise.resolve();
    flushSync();
    expect(place(mark())).toEqual([100, 400]);
    app.setRev(4);
    flushSync();
    expect(place(mark())).toEqual([100, 400]);
    // The state of the answer's rev still has the old range: core refused it (busy).
    app.setRev(5);
    flushSync();
    expect(place(mark())).toEqual([100, 200]);
  });

  it("while recording nothing can be dragged", () => {
    show({ range, on: true, busy: true });
    expect(pointer("pointerdown", 100, 15).defaultPrevented).toBe(false);
    expect(ruler.querySelector('[data-test="punch-edge-start"]')).toBeNull();
    expect(place(mark())).toEqual([100, 200]);
  });
});
