// Keys the person sets for operations. spec 4 is the table of the default keys; a key set in 「キーの一覧」 takes the
// place of the operation's default key, which then does nothing. Rust keeps the keys (WorkspaceView.shortcuts, a meloet setting);
// which keys are free is decided here, since the default keys live in chords.ts. Does not know the DOM.
//
// A key is written "Mod+Alt+Shift+K": the modifiers in that order, then a letter, a digit, F1–F12 or one of NAMED_KEYS.
// Not allowed: Esc (always 「ひとつ戻る」 and the end of a drag), Enter, Space, Tab, Backspace and the arrows (they belong to
// the part with focus and to text), and keys that read differently by layout (marks).

import type { Shortcut } from "../bridge";
import type { Operation } from "./palette";
import { t } from "../text";
import { keyNames } from "../parts/menu/list";
import { ACTION_ROWS, labelOf } from "./keyList";
import { KEY_USE, keyAction, type KeyAction, type KeyInput, type Platform } from "./chords";
import { allOps, opsVersion, ownRow, SECTIONS } from "./registry";
import type { Ctx, Op, OpId } from "./types";

const NAMED_KEYS = ["Home", "End", "Insert", "Delete", "PageUp", "PageDown"] as const;
const F_KEYS = Array.from({ length: 12 }, (_, i) => `F${i + 1}`);
const LETTERS = Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i));
const DIGITS = Array.from({ length: 10 }, (_, i) => String(i));
const ALL_KEYS: readonly string[] = [...LETTERS, ...DIGITS, ...F_KEYS, ...NAMED_KEYS];

/** Keys taken outside chords.ts (spec 4): K adds a marker (the timeline), Mod F goes to the parameters' search box. */
const FIXED_ELSEWHERE: Readonly<Record<string, Parameters<typeof t>[0]>> = {
  K: "keyList.addMarker",
  "Mod+F": "keyList.paramFind",
};

interface Parts {
  mod: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

function keyName(k: KeyInput): string | null {
  const code = k.code ?? "";
  const letter = code.match(/^Key([A-Z])$/)?.[1] ?? (/^[a-z]$/i.test(k.key) ? k.key.toUpperCase() : null);
  if (letter) return letter;
  const digit = code.match(/^(?:Digit|Numpad)([0-9])$/)?.[1] ?? (/^[0-9]$/.test(k.key) ? k.key : null);
  if (digit) return digit;
  if (F_KEYS.includes(k.key)) return k.key;
  return (NAMED_KEYS as readonly string[]).includes(k.key) ? k.key : null;
}

/** The key as written, or null for a key that cannot be set (a modifier alone, Esc, Enter, an arrow, a mark …). */
export function chordOf(k: KeyInput, platform: Platform): string | null {
  if (k.composing) return null;
  const mod = platform === "mac" ? k.meta : k.ctrl;
  const otherMod = platform === "mac" ? k.ctrl : k.meta;
  if (otherMod) return null;
  const key = keyName(k);
  if (!key) return null;
  return [mod ? "Mod" : "", k.alt ? "Alt" : "", k.shift ? "Shift" : "", key].filter((p) => p !== "").join("+");
}

function partsOf(chord: string): Parts | null {
  const parts = chord.split("+");
  const key = parts.pop() ?? "";
  if (!ALL_KEYS.includes(key)) return null;
  const order = ["Mod", "Alt", "Shift"];
  let at = 0;
  for (const p of parts) {
    const i = order.indexOf(p, at);
    if (i < 0) return null;
    at = i + 1;
  }
  return { mod: parts.includes("Mod"), alt: parts.includes("Alt"), shift: parts.includes("Shift"), key };
}

/** The key event the written key is (for keyAction). null when it does not read (a newer meloet's key, for example). */
export function inputOf(chord: string, platform: Platform): KeyInput | null {
  const p = partsOf(chord);
  if (!p) return null;
  const code = /^[A-Z]$/.test(p.key) ? `Key${p.key}` : /^[0-9]$/.test(p.key) ? `Digit${p.key}` : p.key;
  const key = /^[A-Z]$/.test(p.key) ? (p.shift ? p.key : p.key.toLowerCase()) : p.key;
  return { key, code, ctrl: platform !== "mac" && p.mod, meta: platform === "mac" && p.mod, alt: p.alt, shift: p.shift };
}

/** As keys are written in the menus (「Ctrl Shift K」「Cmd Option 4」). Home and Delete use the words of spec 4. */
export function chordText(chord: string, platform: Platform): string {
  const p = partsOf(chord);
  if (!p) return chord;
  const words = [
    p.mod ? t(platform === "mac" ? "key.cmd" : "key.ctrl") : "",
    p.alt ? t(platform === "mac" ? "key.option" : "key.alt") : "",
    p.shift ? t("key.shift") : "",
    p.key === "Home" ? t("key.toStart") : p.key === "Delete" ? t("key.delete") : p.key,
  ];
  return words.filter((w) => w !== "").join(" ");
}

/** Whether the set key works while text is being typed: keys with Mod (not Mod A, X, C, V, which belong to the text) and F keys. */
export function worksWhileTyping(chord: string): boolean {
  const p = partsOf(chord);
  if (!p) return false;
  if (/^F[0-9]+$/.test(p.key)) return true;
  return p.mod && !(!p.alt && !p.shift && ["A", "X", "C", "V"].includes(p.key));
}

/** An operation the person can set a key for: a jump belongs to one song, and a row whose default key no intent names cannot give it up. */
export function settable(op: Operation): boolean {
  return !op.jump && (op.action !== undefined || !op.defaultKey);
}

const same = (a: KeyAction, b: KeyAction) => JSON.stringify(a) === JSON.stringify(b);

const defaultsCache = new Map<Platform, { chord: string; action: KeyAction }[]>();

/** Every key that can be set and has a default intent in the main part (spec 4), for one platform. */
function defaultChords(platform: Platform): { chord: string; action: KeyAction }[] {
  let found = defaultsCache.get(platform);
  if (found) return found;
  found = [];
  for (const key of ALL_KEYS)
    for (const mods of ["", "Shift+", "Alt+", "Alt+Shift+", "Mod+", "Mod+Shift+", "Mod+Alt+", "Mod+Alt+Shift+"]) {
      const chord = `${mods}${key}`;
      const input = inputOf(chord, platform);
      const action = input && keyAction(input, false, platform, "main");
      if (action) found.push({ chord, action });
    }
  defaultsCache.set(platform, found);
  return found;
}

/** The default keys of an operation (those that can be set), or none. */
export function defaultChordsOf(op: Operation, platform: Platform): string[] {
  return op.action ? defaultChords(platform).filter((d) => same(d.action, op.action!)).map((d) => d.chord) : [];
}

/** The key set for each id. */
export function shortcutMap(list: readonly Shortcut[]): Map<string, string> {
  return new Map(list.map((s) => [s.id, s.key]));
}

/** The operation a set key's default intent belongs to now, if that operation has not been given another key. */
function ownerOf(action: KeyAction, ops: readonly Operation[], set: Map<string, string>): Operation | "moved" | null {
  const owners = ops.filter((op) => op.action && same(op.action, action));
  if (owners.length === 0) return null;
  return owners.some((op) => set.has(op.id)) ? "moved" : owners[0]!;
}

/** The keys the person set, read for the key handler (keydown.ts). */
export interface KeyTable {
  /** How many keys are set. */
  readonly size: number;
  /** The id a set key runs: the first one set for it, as the list is read. */
  idOf(chord: string): OpId | undefined;
  /** The operation with this set id, when the palette lists it as a row of its own; else null (it is found in the palette's table). */
  opOf(id: OpId): Op | null;
  /** Whether the default intent of a key is given up: an operation with that intent has a key the person set. */
  movedAway(action: KeyAction): boolean;
}

const NO_KEYS: KeyTable = { size: 0, idOf: () => undefined, opOf: () => null, movedAway: () => false };

/** The last table made, with its list as ids and keys (a list that says the same reads the same table). */
let kept: { copy: readonly string[]; table: KeyTable } | null = null;

function sameList(copy: readonly string[], list: readonly Shortcut[]): boolean {
  if (copy.length !== list.length * 2) return false;
  for (let i = 0; i < list.length; i++) if (copy[i * 2] !== list[i]!.id || copy[i * 2 + 1] !== list[i]!.key) return false;
  return true;
}

/**
 * The table of the keys the person set. Made again when the list says something else; what it reads of the registry, when a
 * section is handed in again. The registry is first read when a key needs it, as the palette's table was.
 */
export function keyTable(list: readonly Shortcut[]): KeyTable {
  if (list.length === 0) return NO_KEYS;
  if (kept && sameList(kept.copy, list)) return kept.table;
  const set = new Map<string, OpId>();
  for (const s of list) if (!set.has(s.key)) set.set(s.key, s.id);
  const ids = new Set(list.map((s) => s.id));
  let read: { version: number; own: Map<OpId, Op>; moved: Set<string> } | null = null;
  const registry = () => {
    const version = opsVersion();
    if (read?.version === version) return read;
    const own = new Map<OpId, Op>();
    const moved = new Set<string>();
    for (const section of SECTIONS)
      for (const o of allOps(section)) {
        if (!ownRow(o) || !ids.has(o.id)) continue;
        own.set(o.id, o);
        if (o.action) moved.add(JSON.stringify(o.action));
      }
    return (read = { version, own, moved });
  };
  const table: KeyTable = {
    size: list.length,
    idOf: (chord) => set.get(chord),
    opOf: (id) => registry().own.get(id) ?? null,
    movedAway: (action) => registry().moved.has(JSON.stringify(action)),
  };
  kept = { copy: list.flatMap((s) => [s.id, s.key]), table };
  return table;
}

export type Check =
  /** key: what to send (null gives the operation back its default). */
  | { ok: true; key: string | null }
  | { ok: false; why: string };

/** Who else has `chord`, as the words to show; null when nobody. `id` is the operation being set. */
function takenBy(id: string, chord: string, ops: readonly Operation[], set: Map<string, string>, platform: Platform): string | null {
  for (const [other, key] of set) {
    if (other === id || key !== chord) continue;
    const op = ops.find((o) => o.id === other);
    return op ? t("keyList.taken", { name: op.label }) : t("keyList.takenOther");
  }
  const fixed = FIXED_ELSEWHERE[chord];
  if (fixed) return t("keyList.taken", { name: t(fixed) });
  const input = inputOf(chord, platform);
  const action = input && keyAction(input, false, platform, "main");
  if (!action) return null;
  const owner = ownerOf(action, ops, set);
  if (owner === "moved") return null;
  if (owner) return owner.id === id ? null : t("keyList.taken", { name: owner.label });
  const row = ACTION_ROWS[action.kind][0];
  return t("keyList.taken", { name: row ? labelOf(row) : chordText(chord, platform) });
}

/** Whether `op` can take `chord` (spec 3; a key another operation has is refused and the list says which). */
export function checkChord(op: Operation, chord: string | null, ops: readonly Operation[], list: readonly Shortcut[], platform: Platform): Check {
  if (chord === null || !partsOf(chord) || !settable(op)) return { ok: false, why: t("keyList.notAllowed") };
  const set = shortcutMap(list);
  const why = takenBy(op.id, chord, ops, set, platform);
  if (why) return { ok: false, why };
  return { ok: true, key: defaultChordsOf(op, platform).includes(chord) ? null : chord };
}

/** Whether `op` can go back to its default keys (none of them has been set for another operation). */
export function checkReset(op: Operation, ops: readonly Operation[], list: readonly Shortcut[], platform: Platform): Check {
  const set = shortcutMap(list);
  for (const chord of defaultChordsOf(op, platform)) {
    for (const [other, key] of set) {
      if (other === op.id || key !== chord) continue;
      const by = ops.find((o) => o.id === other);
      return { ok: false, why: by ? t("keyList.taken", { name: by.label }) : t("keyList.takenOther") };
    }
  }
  return { ok: true, key: null };
}

/** The key shown for an operation: the one set, else its default as written. */
export function shownKey(op: Operation, set: Map<string, string>, platform: Platform): string | undefined {
  const chord = set.get(op.id);
  return chord !== undefined && settable(op) ? chordText(chord, platform) : op.key;
}

const overDialogs = (action: KeyAction | undefined) => action !== undefined && KEY_USE[action.kind].overDialogs === true;
const repeats = (action: KeyAction | undefined) => action !== undefined && KEY_USE[action.kind].repeats === true;
const whileHeld = (action: KeyAction | undefined) => action !== undefined && KEY_USE[action.kind].whileHeld === true;

/**
 * What a pressed key the person set does. here: the intent keyAction read from the key. null: no key is set for it here (the
 * default keys go on). `{ run: null }`: the key is taken (the browser does not get it) but does nothing now (the operation
 * cannot be used, or a dialog is in front). `repeats`: a held key runs it again; `whileHeld`: it runs while a mouse button
 * is held (the flags of its intent; none without one).
 */
export function shortcutFor(
  k: KeyInput,
  here: KeyAction | null,
  c: { typing: boolean; platform: Platform; dialog: boolean },
  keys: KeyTable,
  look: { ctx: () => Ctx; ops: () => readonly Operation[] },
): { run: (() => void) | null; repeats: boolean; whileHeld: boolean } | null {
  if (keys.size === 0) return null;
  const chord = chordOf(k, c.platform);
  if (chord === null) return null;
  const id = keys.idOf(chord);
  if (id === undefined) return null;
  if (c.typing && !worksWhileTyping(chord)) return null;
  if (here && KEY_USE[here.kind].place) return null;
  const o = keys.opOf(id);
  if (o) {
    const ctx = look.ctx();
    // settable(), as the palette's row of this operation reads it; not here while the palette does not list it.
    if (o.action === undefined && o.key?.(keyNames(c.platform), ctx)) return null;
    if (o.listed && !o.listed(ctx)) return null;
    if (c.dialog && !overDialogs(o.action)) return { run: null, repeats: false, whileHeld: false };
    return { run: o.usable(ctx) ? () => o.run!(ctx) : null, repeats: repeats(o.action), whileHeld: whileHeld(o.action) };
  }
  const op = look.ops().find((x) => x.id === id && settable(x));
  if (!op) return null;
  if (c.dialog && !overDialogs(op.action)) return { run: null, repeats: false, whileHeld: false };
  return { run: op.usable ? () => op.run() : null, repeats: repeats(op.action), whileHeld: whileHeld(op.action) };
}
