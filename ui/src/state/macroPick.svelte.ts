// The rows of the history picked while 「型にする」 is on, and the name being typed (spec 3). Only the screen keeps them; the history band,
// the menu bar and the keys read and change them. The macros themselves are core's (history/macros.ts).

import { MACRO_STEPS_MAX, type HistoryRow } from "../bridge";

export interface Picked {
  /** The row number (from 1). */
  index: number;
  step: HistoryRow["step"];
}

export const macroPick = $state({
  /** 「型にする」 is on: pressing a row of the history band picks it. */
  on: false,
  picked: [] as Picked[],
  name: "",
});

export function startMacroPick(): void {
  macroPick.on = true;
  macroPick.picked = [];
  macroPick.name = "";
}

/** true if it was on. */
export function endMacroPick(): boolean {
  if (!macroPick.on) return false;
  macroPick.on = false;
  macroPick.picked = [];
  macroPick.name = "";
  return true;
}

/** The row's step is picked (a pick names its step: after undo and a new step, the same row number is another step). */
export const isPicked = (picked: readonly Picked[], row: Pick<HistoryRow, "step">): boolean => picked.some((p) => p.step === row.step);

/**
 * The picks whose step the history still holds: a row past the end, or a row fetched again with another step, drops its pick.
 * Rows not fetched (`rowAt` gives nothing) keep theirs. The same array when nothing is dropped.
 */
export function stillPicked(picked: Picked[], total: number, rowAt: (index: number) => HistoryRow | undefined): Picked[] {
  const kept = picked.filter((p) => {
    if (p.index > total) return false;
    const row = rowAt(p.index);
    return !row || row.step === p.step;
  });
  return kept.length === picked.length ? picked : kept;
}

/** Picks the row, or lets it go. A row that cannot be part of a macro is not picked, nor one more than a macro holds. */
export function pickedWith(picked: readonly Picked[], row: HistoryRow): Picked[] {
  if (isPicked(picked, row)) return picked.filter((p) => p.step !== row.step);
  if (row.noMacro || picked.length >= MACRO_STEPS_MAX) return [...picked];
  return [...picked, { index: row.index, step: row.step }].sort((a, b) => a.index - b.index);
}

export function toggleMacroRow(row: HistoryRow | null | undefined): void {
  if (row) macroPick.picked = pickedWith(macroPick.picked, row);
}
