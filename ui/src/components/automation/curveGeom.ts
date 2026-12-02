// Bending a line of an automation lane, and the stretch a shape goes into (round 14 E2; docs/architecture.md 27-4). Does not know the DOM.
// While dragging, only the screen moves first, and one intent is sent on release (as the points in autoGeom.ts).

import type { AutoShape } from "../../bridge";
import type { TempoMap } from "../../time/tempoMap";
import { TICKS_PER_QUARTER } from "../../time/ticks";
import { tickToX, type View } from "../arrangeGeom";
import { addTick, dyToValue, valueToY, yToValue, type LaneDims, type Pt } from "./autoGeom";
import { amountThrough, curveShape, handleShare, stepsOf } from "./curve";

// ---- Bending ----

export interface CurveDrag {
  /** The index of the line's first point. */
  line: number;
  /** The kind the line keeps: 0 a bend, 1 an S. */
  kind: number;
  downY: number;
  /** The value of the line where it is held, at the press. */
  held: number;
  moved: boolean;
  /** The amount now, in steps. */
  steps: number;
}

export function startCurveDrag(pts: readonly Pt[], line: number, y: number): CurveDrag | null {
  const a = pts[line];
  const b = pts[line + 1];
  if (!a || !b || a.value === b.value) return null;
  const kind = a.kind ?? 0;
  const steps = a.steps ?? 0;
  return { line, kind, downY: y, held: a.value + (b.value - a.value) * curveShape(kind, steps, handleShare(kind)), moved: false, steps };
}

/** The place held follows the pointer up and down, as far as the amount goes. */
export function dragCurve(drag: CurveDrag, pts: readonly Pt[], d: LaneDims, y: number, still: number): CurveDrag {
  const moved = drag.moved || Math.abs(y - drag.downY) >= still;
  const a = pts[drag.line];
  const b = pts[drag.line + 1];
  if (!moved || !a || !b || a.value === b.value) return drag;
  const to = drag.held + dyToValue(d, y - drag.downY);
  const steps = stepsOf(amountThrough(drag.kind, (to - a.value) / (b.value - a.value)));
  return drag.moved && steps === drag.steps ? drag : { ...drag, moved, steps };
}

/** The points while a line is bent. */
export function bentPoints(pts: readonly Pt[], drag: CurveDrag | null): Pt[] {
  if (!drag?.moved || !pts[drag.line]) return [...pts];
  return pts.map((p, i) => (i === drag.line ? { ...p, kind: drag.kind, steps: drag.steps } : p));
}

/** Where the line was held at the press (for the gray.7 border while it is dragged). */
export function heldPlace(v: View, pts: readonly Pt[], d: LaneDims, drag: CurveDrag): { x: number; y: number } | null {
  const a = pts[drag.line];
  const b = pts[drag.line + 1];
  if (!a || !b) return null;
  const xa = tickToX(v, a.tick);
  const x = Math.round((xa + (tickToX(v, b.tick) - xa) * handleShare(drag.kind)) / d.hair) * d.hair;
  return { x, y: valueToY(d, drag.held) };
}

// ---- The stretch a shape goes into ----

/** The stretch chosen by a box in the lane: the shape goes from `from` at the left edge to `to` (0 to 1), the values of the box's corners. */
export interface ShapeRange {
  start: number;
  end: number;
  from: number;
  to: number;
}

/**
 * The stretch of a box dragged from (x0, y0) to (x, y): its ticks snap to the start of beats (ticks with Shift), and the shape starts at the
 * height of its left corner and goes to the height of its right corner (a box dragged down to the right gives a falling line).
 * Null for a box that covers no time.
 */
export function boxRange(v: View, map: TempoMap, d: LaneDims, x0: number, y0: number, x: number, y: number, shift: boolean): ShapeRange | null {
  const left = x0 <= x ? { x: x0, y: y0 } : { x, y };
  const right = x0 <= x ? { x, y } : { x: x0, y: y0 };
  const start = addTick(v, map, left.x, shift);
  const end = addTick(v, map, right.x, shift);
  if (end <= start) return null;
  return { start, end, from: yToValue(d, left.y), to: yToValue(d, right.y) };
}

/** The box of the stretch on the screen. */
export function rangeBox(v: View, d: LaneDims, r: ShapeRange): { x: number; y: number; w: number; h: number } {
  const x = tickToX(v, r.start);
  const ya = valueToY(d, r.from);
  const yb = valueToY(d, r.to);
  return { x, y: Math.min(ya, yb), w: tickToX(v, r.end) - x, h: Math.abs(yb - ya) + d.hair };
}

export const SHAPES: readonly AutoShape[] = ["wave", "saw", "stairs", "ramp"];
/** 「形の速さ」: one turn is a whole note divided by this (1/1 to 1/16). */
export const SHAPE_RATES: readonly number[] = [1, 2, 4, 8, 16];
export const rateTicks = (division: number) => (4 * TICKS_PER_QUARTER) / division;
