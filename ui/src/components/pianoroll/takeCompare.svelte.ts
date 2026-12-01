// What the screen keeps for 「テイク N とくらべる」 (round 14 R8): the notes of the other take picked for 「こちらをもらう」.
// Rust holds which take is compared (`pianoRoll.compare`) and the selection of the shown take; the picked notes of the other take
// are the screen's, and count only for the pair of takes they were picked in.

import type { PianoRollView } from "../../bridge";

let picked = $state.raw<readonly number[]>([]);
let shownTake = 0;
let otherTake = 0;

const sameTakes = (pr: Pick<PianoRollView, "take" | "compare">) => pr.compare !== null && pr.take === shownTake && pr.compare.other === otherTake;

/** The picked notes of the other take (indexes in it, in order); none once either take is another. */
export function pickedComing(pr: Pick<PianoRollView, "take" | "compare">): readonly number[] {
  const now = picked;
  return sameTakes(pr) ? now : NONE;
}
const NONE: readonly number[] = [];

export function setPickedComing(pr: Pick<PianoRollView, "take" | "compare">, ids: readonly number[]): void {
  if (!pr.compare || pr.take === null) return;
  if (ids.length === 0 && pickedComing(pr).length === 0) return;
  shownTake = pr.take;
  otherTake = pr.compare.other;
  picked = [...new Set(ids)].sort((a, b) => a - b);
}
