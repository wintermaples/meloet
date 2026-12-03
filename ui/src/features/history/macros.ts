// Macros made from the history (spec 3). Core keeps them (`LibraryView.macros`)
// next to the settings and knows which steps can be part of one (`HistoryRow.noMacro`); the screen keeps only which rows are picked
// while 「型にする」 is on, and the name being typed (state/macroPick.svelte.ts). Keeping and deleting are no steps; running one is one.

import { MACRO_NAME_MAX, type AppState, type Command, type HistoryRow, type MacroView } from "../../bridge";
import { t, type TextKey } from "../../text";
import type { ListEntry } from "../../shell/menu/menus";
import type { Operation } from "../../commands/palette";
import type { Picked } from "../../state/macroPick.svelte";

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
