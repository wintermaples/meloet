// What the piano roll's tool row and CC tab row show when the width is not enough (spec 3 "Fitting in the smallest window",
// Piano roll tool row and CC tab row). The orders are data; parts/fit.ts fold() does the folding. Pure, no DOM: Toolbar.svelte
// and PianoRoll.svelte measure.

import type { FoldStep } from "../../parts/fit";

/**
 * The parts of the tool row that can leave it. pattern is the label of 「パターン ▾」 (its ▾ stays), ghost the label of
 * 「ほかのトラックも見る」 (its ▾ stays), keys the tool keys, info the track name; the rest go into the overflow part.
 * zoom is − and ＋ together, scale is 「スケール固定」 with its ▾.
 */
export type ToolbarPart = "pattern" | "ghost" | "keys" | "info" | "scale" | "ear" | "triplet" | "grid" | "zoom" | "step";

/**
 * The order of hiding: the row's own hiding first (the pattern label, the ghost label, the tool keys, the track name), then
 * parts leave from the right end into the overflow part, one at a time (spec 7 A-34). 「▾ ピアノロール」, the take switch, the ▾
 * of 「ほかのトラックも見る」 and the three tools never leave.
 */
export const TOOLBAR_ORDER: readonly FoldStep<ToolbarPart>[] = [
  { part: "pattern", leaves: "stub" },
  { part: "ghost", leaves: "hide" },
  { part: "keys", leaves: "hide" },
  { part: "info", leaves: "hide" },
  { part: "scale", leaves: "overflow" },
  { part: "ear", leaves: "overflow" },
  { part: "triplet", leaves: "overflow" },
  { part: "grid", leaves: "overflow" },
  { part: "zoom", leaves: "overflow" },
  { part: "step", leaves: "overflow" },
];

/** The parts of the CC tab row that can leave it. counts is the counts and current values of all tabs together. */
export type CcRowPart = "counts" | "other" | "modulation" | "pitchBend" | "pedal" | "sustain";

/**
 * The counts and current values hide first, all together; then the tabs leave from the right into the overflow part
 * (「にごり n」 sits between sustain and pitch bend, so it leaves between them). 「▸ ベロシティ」 never leaves.
 */
export const CC_ORDER: readonly FoldStep<CcRowPart>[] = [
  { part: "counts", leaves: "hide" },
  { part: "other", leaves: "overflow" },
  { part: "modulation", leaves: "overflow" },
  { part: "pitchBend", leaves: "overflow" },
  { part: "pedal", leaves: "overflow" },
  { part: "sustain", leaves: "overflow" },
];

/** What fold() decided for a row: the parts shown, and the parts in the overflow part. */
export interface RowFit<K extends string> {
  shown: Record<K, boolean>;
  inOverflow: ReadonlySet<K>;
}

/** Everything in the row (before the first measure). */
export function allShown<K extends string>(order: readonly FoldStep<K>[]): RowFit<K> {
  return { shown: Object.fromEntries(order.map((s) => [s.part, true])) as Record<K, boolean>, inOverflow: new Set() };
}

export function sameFit<K extends string>(order: readonly FoldStep<K>[], a: RowFit<K>, b: RowFit<K>): boolean {
  if (a.inOverflow.size !== b.inOverflow.size) return false;
  return order.every(({ part }) => a.shown[part] === b.shown[part] && a.inOverflow.has(part) === b.inOverflow.has(part));
}
