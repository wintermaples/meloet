// For the fake: macros as Rust's `play/macros.rs` keeps them, for as long as the page lives (the fake keeps only their
// names, how many steps and what they need). Keeping and deleting are no steps. Running one changes nothing in the fake's song: the
// status line says it ran.

import type { FakeState } from "./fake";
import { MACRO_NAME_MAX, MACRO_STEPS_MAX } from "../src/bridge/types";
import type { Change, Command, MacroOn, MacrosView, StatusMessage } from "../src/bridge/types";

/** As Rust's `macros::name_of`. */
function textOf(text: string): string | null {
  const name = [...text.trim()].slice(0, MACRO_NAME_MAX).join("").trimEnd();
  return name === "" ? null : name;
}

/** For scenes: a macro kept on this PC. */
export function fakeMacro(state: FakeState, name: string, steps: number, needs: MacroOn[]): void {
  state.library.macros = { list: [...state.library.macros.list.filter((m) => m.name !== name), { name, steps, needs }] };
}

/** The intents of macros. null: not one of them. */
export function reduceMacros(state: FakeState, command: Command): Change[] | null {
  let view: MacrosView = state.library.macros;
  let notice: StatusMessage | null = null;
  switch (command.type) {
    case "keepMacro": {
      const name = textOf(command.name);
      if (name === null) return [];
      const steps = new Set(command.steps).size;
      if (view.list.some((m) => m.name === name)) notice = { id: "macroNameTaken", name };
      else if (steps === 0 || steps > MACRO_STEPS_MAX) notice = { id: "macroNotKept", reason: null };
      else {
        view = { list: [...view.list, { name, steps, needs: [] }] };
        notice = { id: "macroKept", name, steps };
      }
      break;
    }
    case "deleteMacro":
      view = { list: view.list.filter((m) => m.name !== command.name) };
      break;
    case "runMacro": {
      const kept = view.list.find((m) => m.name === command.name);
      if (!kept) return [];
      notice = { id: "macroRan", name: kept.name, steps: kept.steps, done: kept.steps };
      break;
    }
    default:
      return null;
  }
  const changes: Change[] = [];
  if (JSON.stringify(view) !== JSON.stringify(state.library.macros)) changes.push({ section: "library", value: { ...state.library, macros: view } });
  if (notice) changes.push({ section: "status", value: { message: notice } });
  return changes;
}
