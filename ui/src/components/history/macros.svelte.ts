// Round 14 F5 on the screen: macros made from the history (spec 3, "Rules added in round 14"). Core keeps them (`LibraryView.macros`)
// next to the settings and knows which steps can be part of one (`HistoryRow.noMacro`); the screen keeps only which rows are picked
// while 「型にする」 is on, and the name being typed. Keeping and deleting are no steps; running one is one.

import { MACRO_NAME_MAX, MACRO_STEPS_MAX, type AppState, type Command, type HistoryRow, type MacroView } from "../../bridge";
import { t, type TextKey } from "../../text";
import type { ListEntry } from "../menu/menus";
import type { Operation } from "../palette/operations";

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

/** As Rust's `macros::name_of`: the spaces at the ends taken off, at most MACRO_NAME_MAX characters; null when nothing is left. */
export function macroName(draft: string): string | null {
  const name = [...draft.trim()].slice(0, MACRO_NAME_MAX).join("").trimEnd();
  return name === "" ? null : name;
}

/** The intent of 「残す」; null while no row is picked or the name is no name. */
export function keepMacroCommand(picked: readonly Picked[], draft: string): Command | null {
  const name = macroName(draft);
  if (name === null || picked.length === 0) return null;
  return { type: "keepMacro", steps: picked.map((p) => p.step), name };
}

/** Why a row cannot be picked, as its right end says. */
export function noMacroText(row: HistoryRow): string | null {
  if (!row.noMacro) return null;
  return t(row.noMacro === "noRecord" ? "history.noMacroNoRecord" : "history.noMacroOnlyHere");
}

const none = (): ListEntry => ({ kind: "row", label: t("menu.noTemplates"), usable: false });

/** 「型を行う ▸」: the macros, or a disabled 「まだありません」. Not while counting in or recording; core says what has to be selected. */
export function macroRunRows(state: AppState, busy: boolean, send: (c: Command) => void): ListEntry[] {
  const list = state.library.macros.list;
  if (list.length === 0) return [none()];
  return list.map((m) => ({ kind: "row", label: m.name, usable: !busy, run: () => send({ type: "runMacro", name: m.name }) }));
}

/** 「型を消す ▸」. */
export function macroDeleteRows(state: AppState, send: (c: Command) => void): ListEntry[] {
  const list = state.library.macros.list;
  if (list.length === 0) return [none()];
  return list.map((m) => ({ kind: "row", label: m.name, usable: true, run: () => send({ type: "deleteMacro", name: m.name }) }));
}

/** The id of a macro in the command palette and in 「キーの一覧」: its name, which core keeps one of. */
export const macroId = (m: MacroView): string => `macro:${m.name}`;

/** The macros as operations of the command palette (so each can take a key in 「キーの一覧」). `fold`: the palette's. */
export function macroOperations(state: AppState, busy: boolean, send: (c: Command) => void, fold: (text: string) => string): Operation[] {
  const where = t("palette.whereMacro");
  const key: TextKey = "palette.macro";
  return state.library.macros.list.map((m) => ({
    id: macroId(m),
    label: t(key, { name: m.name }),
    names: [fold(m.name), fold(t(key, { name: m.name }))],
    where,
    usable: !busy,
    run: () => send({ type: "runMacro", name: m.name }),
  }));
}
