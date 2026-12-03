// The rows of the history picked while 「型にする」 is on, and the name being typed (spec 3). Only the screen keeps them; the history band,
// the menu bar and the keys read and change them. The macros themselves are core's (history/macros.svelte.ts).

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

/** Picks the row, or lets it go. A row that cannot be part of a macro is not picked, nor one more than a macro holds. */
export function pickedWith(picked: readonly Picked[], row: HistoryRow): Picked[] {
  if (picked.some((p) => p.index === row.index)) return picked.filter((p) => p.index !== row.index);
  if (row.noMacro || picked.length >= MACRO_STEPS_MAX) return [...picked];
  return [...picked, { index: row.index, step: row.step }].sort((a, b) => a.index - b.index);
}

export function toggleMacroRow(row: HistoryRow | null | undefined): void {
  if (row) macroPick.picked = pickedWith(macroPick.picked, row);
}
