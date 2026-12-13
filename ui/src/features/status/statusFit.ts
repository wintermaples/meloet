// How the right side of the status line fits (spec 3 "When the width is not enough, the right side of the status line..."). Pure functions with no DOM.
// All widths are CSS px at the current scale.

import { fold, type FoldStep } from "../../parts/fit";

export const STATUS_RIGHT_ORDER = ["inputs", "output", "loading", "buffer"] as const;
export type StatusRightPart = (typeof STATUS_RIGHT_ORDER)[number];
export type StatusRightShown = Record<StatusRightPart, boolean>;

export interface StatusFitInput {
  /** The usable width in the row (without padding). */
  available: number;
  /** The gap between parts. */
  gap: number;
  /** Width of the left parts (「■ 停止中」, the text, buttons) side by side, not cut (with the gaps between). */
  left: number;
  /** Widths of the right-side parts. Parts not shown are left out. */
  right: Partial<Record<StatusRightPart, number>>;
  /** Width of the scale button. Always shown. */
  scale: number;
}

/**
 * Which right-side parts to show. Hides input → output → 「読みこみ中」 → buffer, in this order. The scale is never removed.
 * If it still does not fit, the screen cuts the end of the left text with 「…」.
 */
export function statusFit({ available, gap, left, right, scale }: StatusFitInput): StatusRightShown {
  // Left, gap, growing space, gap, each right part and gap ..., scale.
  const widths = { base: left + 2 * gap + scale, inputs: 0, output: 0, loading: 0, buffer: 0 };
  const order: FoldStep<StatusRightPart>[] = [];
  for (const part of STATUS_RIGHT_ORDER) {
    if (right[part] === undefined) continue;
    order.push({ part, leaves: "hide" });
    widths[part] = right[part] + gap;
  }
  const { shown } = fold(order, available, widths, {}, 0);
  // A part that is not in the row is not in the order, and never hidden.
  return { inputs: shown.inputs !== false, output: shown.output !== false, loading: shown.loading !== false, buffer: shown.buffer !== false };
}
