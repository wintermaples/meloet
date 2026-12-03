// The registry of operations (types.ts): each operation once, by its id. The groups of the screen hand theirs in at module
// load; the menu bar, the command palette and the key list read them. Does not know the DOM. The Esc order is not here: it is
// one ordered list in keydown.ts.
//
// Operations come in sections. A section is handed in whole by one module, as a function that makes its list when the registry
// is first read (after every module is loaded, so no list reads a module that is still loading). allOps reads the sections in
// SECTIONS order, each in the order it was given: what a reader sees does not depend on which module was loaded first.

import type { AppState } from "../bridge";
import type { Platform } from "./chords";
import type { KeyDeps } from "./keydown";
import type { Operation } from "./palette";
import type { Ctx, Op, OpId } from "./types";

/**
 * The sections in the order the command palette lists them: the menus of the menu bar, the operations of the right-click
 * menus by feature (each acting on what is chosen in it), then the keys that are in no menu.
 */
export const SECTIONS = ["menu.file", "menu.edit", "menu.view", "menu.play", "menu.notes", "menu.track", "menu.help", "tracks", "arrange", "keys"] as const;
export type Section = (typeof SECTIONS)[number];

const makers = new Map<Section, () => readonly Op[]>();
let made: { all: readonly Op[]; bySection: Map<Section, readonly Op[]>; byId: Map<OpId, Op> } | null = null;
let handedIn = 0;

/** A mistake in how operations are handed in: stops development and tests; only logged in the app, where the first one stays. */
function fault(message: string): void {
  if (import.meta.env.DEV) throw new Error(message);
  console.error(message);
}

/** Hands in the operations of a section. Handing it in again replaces them (a module loaded again in development). */
export function defineOps(section: Section, make: () => readonly Op[]): void {
  makers.set(section, make);
  made = null;
  handedIn++;
}

/** Changes each time a section is handed in: what is made from the operations is made again when it changes. */
export function opsVersion(): number {
  return handedIn;
}

function read(): NonNullable<typeof made> {
  if (made) return made;
  const all: Op[] = [];
  const bySection = new Map<Section, readonly Op[]>();
  const byId = new Map<OpId, Op>();
  for (const section of SECTIONS) {
    const make = makers.get(section);
    if (!make) continue;
    const ops: Op[] = [];
    for (const o of make()) {
      if (byId.has(o.id)) {
        fault(`the operation ${o.id} is handed in twice`);
        continue;
      }
      byId.set(o.id, o);
      ops.push(o);
    }
    all.push(...ops);
    bySection.set(section, ops);
  }
  made = { all, bySection, byId };
  return made;
}

/**
 * Every operation, in SECTIONS order; with a section, only its own. A section no module has handed in is a mistake: the
 * module that hands it in is not loaded (the app loads them all through shell/ops.ts).
 */
export function allOps(section?: Section): readonly Op[] {
  const r = read();
  if (section === undefined) return r.all;
  const ops = r.bySection.get(section);
  if (!ops) fault(`the operations of ${section} are not handed in`);
  return ops ?? [];
}

/** Whether the command palette lists `o` as a row of its own, under its id (so a key can be set for it by that id). */
export function ownRow(o: Op): boolean {
  return o.palette !== false && !o.items && o.run !== undefined;
}

/** The operation with this id. Throws when there is none: ids are written in the code, so a missing one is a mistake. */
export function op(id: OpId): Op {
  const found = read().byId.get(id);
  if (!found) throw new Error(`no operation ${id}`);
  return found;
}

const providers = new Map<string, (c: Ctx) => readonly Operation[]>();

/**
 * Hands in rows of the command palette that are no operation: made from the song, each with an id of its own (the macros
 * by name). The palette lists them after the rows of the selected track and the chosen clip.
 */
export function provideRows(name: string, rows: (c: Ctx) => readonly Operation[]): void {
  providers.set(name, rows);
}

/** The rows handed in with provideRows, for one look. */
export function providedRows(c: Ctx): Operation[] {
  return [...providers.values()].flatMap((rows) => rows(c));
}

/** What operations read, for one look at the state. */
export function opCtx(state: AppState, deps: KeyDeps, platform: Platform): Ctx {
  return { state, deps, look: { ...deps, playTick: () => 0 }, platform };
}

const kept = new WeakMap<Ctx, Map<(c: Ctx) => unknown, unknown>>();

/** f(c), made once for one look: several operations read it, and a row runs with what its menu showed. */
export function once<T>(c: Ctx, f: (c: Ctx) => T): T {
  let all = kept.get(c);
  if (!all) kept.set(c, (all = new Map()));
  if (!all.has(f)) all.set(f, f(c));
  return all.get(f) as T;
}
