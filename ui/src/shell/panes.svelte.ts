// Borders the person drags (spec 3, user): the one under the arrange, the one between two lower bands, and the left one of the right panel.
// While a border is held only the screen moves: the sizes here stand in for those of the layout, once a frame. On release one setBandSizes
// (a setting, not a step) carries the heights of every open lower band, or the panel's width, as shown; the look stays until its answer arrives.
// Esc puts the sizes back (cancelDrag, first in the Esc order). A double click sends the automatic size again. Sizes are px at 100 %.

import type { BandSize, LayoutView, LowerBandView } from "../bridge";
import { size } from "../design/tokens";
import { current, send } from "../state/app.svelte";
import { metrics } from "../state/metrics.svelte";
import { holdPointer, onDragCancel } from "../state/drag.svelte";

/** 0: under the arrange; 1: between the two lower bands; "right": the left border of the right panel. */
export type Border = 0 | 1 | "right";

export interface Rows {
  arrange: number;
  lower: LowerBandView[];
}

const OVERVIEW = size["size.overview"][0];
const SHELF = size["size.shelf"][0];

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** The heights after border 0 or 1 moved down by `by`: the arrange keeps size.overview, each band its smallest (or its height, when it is lower already). */
export function dragRows(layout: LayoutView, border: 0 | 1, by: number): Rows {
  const lower = layout.lower.map((l) => ({ ...l }));
  const floor = (i: number) => Math.min(layout.lowerSmallest[i] ?? 0, lower[i]!.height);
  let arrange = layout.arrangeHeight;
  if (border === 0 && lower.length > 0) {
    const d = clamp(by, OVERVIEW - arrange, lower[0]!.height - floor(0));
    arrange += d;
    lower[0]!.height -= d;
  } else if (border === 1 && lower.length > 1) {
    const d = clamp(by, floor(0) - lower[0]!.height, lower[1]!.height - floor(1));
    lower[0]!.height += d;
    lower[1]!.height -= d;
  }
  return { arrange, lower };
}

/** The right panel's width after its left border moved right by `by`: from size.shelf to what the window leaves it. */
export function dragWidth(layout: LayoutView, by: number): number {
  return clamp(layout.rightWidth - by, Math.min(SHELF, layout.rightWidth), layout.rightWidthMax);
}

/** What a release sends: the sizes as shown, or nothing when nothing moved. */
export function releaseSizes(layout: LayoutView, border: Border, shown: { rows?: Rows; width?: number }): BandSize[] {
  if (border === "right") {
    const front = layout.rightFront;
    return front && shown.width !== undefined && shown.width !== layout.rightWidth ? [{ band: front, size: shown.width }] : [];
  }
  const rows = shown.rows;
  if (!rows || rows.lower.every((l, i) => l.height === layout.lower[i]?.height)) return [];
  return rows.lower.map((l) => ({ band: l.band, size: l.height }));
}

/** What a double click sends: every open lower band (or the panel) to its automatic size. */
export function resetSizes(layout: LayoutView, border: Border): BandSize[] {
  if (border === "right") return layout.rightFront ? [{ band: layout.rightFront, size: null }] : [];
  return layout.lower.map((l) => ({ band: l.band, size: null }));
}

const sameBands = (a: LayoutView, b: LayoutView) =>
  a.rightFront === b.rightFront && a.lower.length === b.lower.length && a.lower.every((l, i) => l.band === b.lower[i]!.band);

/** Nothing moved under the drag (a band opened, the window changed): what it computes from still holds. */
const sameSizes = (a: LayoutView, b: LayoutView) =>
  sameBands(a, b) &&
  a.arrangeHeight === b.arrangeHeight &&
  a.rightWidth === b.rightWidth &&
  a.rightWidthMax === b.rightWidthMax &&
  a.lower.every((l, i) => l.height === b.lower[i]!.height);

interface Look {
  border: Border;
  /** The layout the drag started from. */
  start: LayoutView;
  rows?: Rows;
  width?: number;
  /** undefined while held; null once sent, until the reply; then the rev of the answer. */
  rev?: number | null;
}

let look = $state.raw<Look | null>(null);
let held: { border: Border; pointer: number; x: number; y: number; lastX: number; lastY: number; frame: number | null; letGo: () => void } | null = null;

function lookFor(layout: LayoutView): Look | null {
  const l = look;
  if (!l || !sameBands(l.start, layout)) return null;
  if (l.rev !== undefined && l.rev !== null && current.rev >= l.rev) return null;
  return l;
}

/** The arrange and lower band heights to draw (px at 100 %). */
export function shownRows(layout: LayoutView): Rows {
  return lookFor(layout)?.rows ?? { arrange: layout.arrangeHeight, lower: layout.lower };
}

/** The right panel's width to draw (px at 100 %). */
export function shownRightWidth(layout: LayoutView): number {
  return lookFor(layout)?.width ?? layout.rightWidth;
}

/** The border being held, for its look. */
export function heldBorder(): Border | null {
  return look && look.rev === undefined ? look.border : null;
}

function apply(): void {
  if (!held || !look) return;
  held.frame = null;
  const layout = current.state?.workspace.layout;
  if (!layout || !sameSizes(look.start, layout)) {
    cancel();
    return;
  }
  const by = (px: number) => Math.round((px * 100) / metrics.scale);
  look =
    held.border === "right"
      ? { ...look, width: dragWidth(look.start, by(held.lastX - held.x)) }
      : { ...look, rows: dragRows(look.start, held.border, by(held.lastY - held.y)) };
}

export function beginPaneDrag(border: Border, e: PointerEvent): void {
  const layout = current.state?.workspace.layout;
  if (e.button !== 0 || held || !layout) return;
  e.preventDefault();
  // A pointer taken away (pointercancel) or a border gone ends as Esc.
  const letGo = holdPointer(e.currentTarget as Element, e, { move: movePaneDrag, end: (how, ev) => (how === "up" && ev ? endPaneDrag(ev) : cancel()) });
  held = { border, pointer: e.pointerId, x: e.clientX, y: e.clientY, lastX: e.clientX, lastY: e.clientY, frame: null, letGo };
  look = { border, start: layout };
}

function movePaneDrag(e: PointerEvent): void {
  if (!held || e.pointerId !== held.pointer) return;
  held.lastX = e.clientX;
  held.lastY = e.clientY;
  held.frame ??= requestAnimationFrame(apply);
}

function endPaneDrag(e: PointerEvent): void {
  if (!held || e.pointerId !== held.pointer) return;
  held.lastX = e.clientX;
  held.lastY = e.clientY;
  held.letGo();
  if (held.frame !== null) cancelAnimationFrame(held.frame);
  apply();
  const l = look;
  held = null;
  if (!l) return;
  const sizes = releaseSizes(l.start, l.border, l);
  if (sizes.length === 0) {
    look = null;
    return;
  }
  const sent: Look = { ...l, rev: null };
  look = sent;
  void send({ type: "setBandSizes", sizes }).then((rev) => {
    if (look === sent) look = { ...sent, rev: rev ?? -Infinity };
  });
}

export function resetPaneSize(border: Border): void {
  const layout = current.state?.workspace.layout;
  const sizes = layout ? resetSizes(layout, border) : [];
  if (sizes.length > 0) void send({ type: "setBandSizes", sizes });
}

function cancel(): boolean {
  if (!held) return false;
  if (held.frame !== null) cancelAnimationFrame(held.frame);
  held.letGo();
  held = null;
  look = null;
  return true;
}

onDragCancel(cancel);
