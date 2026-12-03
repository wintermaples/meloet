// The ruler over the lanes (the arrange's and the piano roll's): a press sets the play position, a drag sets the loop
// range in bars. Pure functions that do not know the DOM. x is as in lanes.ts.

import type { Command } from "../bridge";
import { lineTick, nearestBarLine, type BarGrid, type BarRange, type LoopRange } from "../time/bars";
import { TempoMap } from "../time/tempoMap";
import { tickToX, xToTick, type View } from "./lanes";

/** The nearest bar line number (from 1). */
const lineNear = (g: BarGrid, tick: number) => (g instanceof TempoMap ? nearestBarLine(g, tick) : Math.max(1, Math.round(tick / g) + 1));

/** Bar line numbers (from 1). The 5 and 9 of 「5–9」. */
export function barLineAt(v: View, x: number, perBar: BarGrid): number {
  return lineNear(perBar, xToTick(v, x));
}

/** A ruler drag. range: a new range from the pressed line. edge: move one end of an existing range (fixed is the end that stays). */
export type RulerDrag = { kind: "range"; anchor: number } | { kind: "edge"; fixed: number };

/**
 * If the press is within `grab` px of a range end (at its ticks when known), grab that end.
 * The end that stays is sent as its bar line number (`SetLoop` takes bar lines): the outward one of `loopBars`.
 */
export function startRulerDrag(v: View, x: number, perBar: BarGrid, loop: (BarRange & Partial<LoopRange>) | null, grab: number): RulerDrag {
  if (loop) {
    const lineX = (bar: number, tick: number | undefined) => tickToX(v, tick ?? lineTick(perBar, bar));
    const dFrom = Math.abs(x - lineX(loop.from, loop.start));
    const dTo = Math.abs(x - lineX(loop.to, loop.end));
    if (Math.min(dFrom, dTo) <= grab) return { kind: "edge", fixed: dFrom <= dTo ? loop.to : loop.from };
  }
  return { kind: "range", anchor: barLineAt(v, x, perBar) };
}

/** The range while dragging. At least 1 bar. */
export function dragRange(drag: RulerDrag, v: View, x: number, perBar: BarGrid): BarRange {
  const fixed = drag.kind === "range" ? drag.anchor : drag.fixed;
  const at = barLineAt(v, x, perBar);
  if (at === fixed)
    return at > 1 && x < tickToX(v, lineTick(perBar, fixed))
      ? { from: at - 1, to: fixed }
      : { from: fixed, to: fixed + 1 };
  return { from: Math.min(at, fixed), to: Math.max(at, fixed) };
}

/**
 * The step of lines that a ruler press snaps to. When zoomed out and numbers are thinned,
 * every numbered bar; usually 1 bar. When zoomed in so that a beat is minGap px or more (the same as the gap between numbers), beats.
 */
export function rulerStep(barPx: number, perBar: number, perBeat: number, labelEvery: number, minGap: number): number {
  return beatsShown(barPx, perBar, perBeat, minGap) ? perBeat : labelEvery * perBar;
}

/** Whether it is zoomed in enough for the ruler to snap to beats. Only then are beat lines drawn in the clip area too. */
export function beatsShown(barPx: number, perBar: number, perBeat: number, minGap: number): boolean {
  return (barPx * perBeat) / perBar >= minGap;
}

/**
 * The command on ruler release. If not moved, go to the pressed place (snap to the near line in steps of step; if step is a function, snap with it.
 * With Shift, step is null and there is no snap).
 */
export function rulerCommand(
  drag: RulerDrag,
  v: View,
  downX: number,
  upX: number,
  perBar: BarGrid,
  still: number,
  step: number | ((tick: number) => number) | null,
): Command {
  if (Math.abs(upX - downX) < still) {
    const at = xToTick(v, downX);
    const snapped = typeof step === "function" ? step(at) : step ? Math.round(at / step) * step : Math.round(at);
    return { type: "locate", tick: Math.max(0, snapped) };
  }
  const r = dragRange(drag, v, upX, perBar);
  return { type: "setLoop", fromBar: r.from, toBar: r.to };
}
