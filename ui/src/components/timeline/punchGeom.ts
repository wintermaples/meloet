// 「録音の範囲」 on the arrange ruler (spec 3, V4): what a press begins and the range a drag gives. Pure functions with no DOM.

/** `[start, end)` in ticks. */
export interface Span {
  start: number;
  end: number;
}

/** A new range from where the press was, or one edge of the range moved (the other stays). */
export type PunchDrag = { kind: "draw"; anchor: number } | { kind: "edge"; other: number };

/**
 * What a press at x in the ruler's lower half begins. An edge of the shown range within grab px wins (the nearer one;
 * the end when both are as near); else, with Alt, a new range from at (the tick under the press, snapped). null: not ours.
 */
export function startPunchDrag(
  range: Span | null,
  x: number,
  at: number,
  alt: boolean,
  xOf: (tick: number) => number,
  grab: number,
): PunchDrag | null {
  if (range) {
    const toStart = Math.abs(x - xOf(range.start));
    const toEnd = Math.abs(x - xOf(range.end));
    if (Math.min(toStart, toEnd) <= grab) {
      return { kind: "edge", other: toEnd <= toStart ? range.start : range.end };
    }
  }
  return alt ? { kind: "draw", anchor: at } : null;
}

/** The range the drag gives with the pointer at tick at (snapped). An edge pulled past the other one swaps with it. null: empty. */
export function punchDragRange(drag: PunchDrag, at: number): Span | null {
  const fixed = drag.kind === "draw" ? drag.anchor : drag.other;
  const [start, end] = [Math.max(0, Math.min(fixed, at)), Math.max(fixed, at)];
  return end > start ? { start, end } : null;
}
