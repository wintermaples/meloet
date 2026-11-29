// The curve of the line between two automation points (round 14 E2; docs/architecture.md 27-4). Does not know the DOM.
// The same arithmetic as crates/meloet-model/src/automation/curve.rs, in the same order, so that the screen draws the line
// the engine plays (ui/tests/fixtures/curve-table.json is written by Rust).
// A curve bends the share of the way done (0 to 1 over the ticks) into the share of the height done.

import type { CurveKind } from "../../bridge";

/** How far from the middle of the height the line's middle goes at the amount 1. */
export const CURVE_BEND_MOST = 0.45;
/** The steps of the amount 1 in the points binary. */
export const CURVE_AMOUNT_STEPS = 32767;
/** The kinds as the points binary has them. */
export const KIND_BEND = 0;
export const KIND_S = 1;
/** The amount a curve chosen from the list gets. */
export const CURVE_CHOSEN = 0.5;

export const kindName = (kind: number): CurveKind => (kind === KIND_S ? "s" : "bend");

const bias = (x: number, middle: number) => x / ((1 / middle - 2) * (1 - x) + 1);

/** The share of the height done at the share x of the way. steps: the amount in steps (0 is the straight line). */
export function curveShape(kind: number, steps: number, x: number): number {
  if (steps === 0) return x;
  const middle = 0.5 - CURVE_BEND_MOST * (steps / CURVE_AMOUNT_STEPS);
  if (kind !== KIND_S) return bias(x, middle);
  return x < 0.5 ? bias(2 * x, middle) / 2 : 1 - bias(2 - 2 * x, middle) / 2;
}

/** Where along the way the hand holds the curve: its middle, or for an S the middle of its first half. */
export const handleShare = (kind: number) => (kind === KIND_S ? 0.25 : 0.5);

/** The amount (−1 to 1) of the curve of that kind whose line is at the share `height` of the height where the hand holds it. */
export function amountThrough(kind: number, height: number): number {
  const middle = kind === KIND_S ? 2 * height : height;
  return Math.min(1, Math.max(-1, (0.5 - middle) / CURVE_BEND_MOST));
}

export const stepsOf = (amount: number) => Math.round(Math.min(1, Math.max(-1, amount)) * CURVE_AMOUNT_STEPS);
export const amountOf = (steps: number) => steps / CURVE_AMOUNT_STEPS;
