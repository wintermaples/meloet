// The shapes of the registry of operations (registry.ts). An operation is one thing a person does by its name: a row of the
// menu bar, a row of the command palette, a key of the key list that is one operation. Does not know the DOM.

import type { AppState } from "../bridge";
import type { ListEntry } from "../parts/menu/list";
import type { TextKey } from "../text";
import type { KeyAction, Platform } from "./chords";
import type { KeyDeps } from "./keydown";
import type { KeyNames } from "./keyList";

/**
 * An operation's id. Rust keeps the keys a person sets under it (settings.json "shortcuts", crates/meloet-core/src/shortcuts.rs)
 * and the palette its recent list: an id never changes. Most are the text key of the name; a row of a ▸ list is its list's id,
 * "/" and its place.
 */
export type OpId = string;

/** What an operation reads when it is shown and when it runs. */
export interface Ctx {
  readonly state: AppState;
  /** What runs it: sends, and keydown.ts's hooks (tests give the piano roll's take and the play position). */
  readonly deps: KeyDeps;
  /** deps with the play position read as 0. usable, checked and hint read through it, so a list made from them is not made again at 60 Hz. */
  readonly look: KeyDeps;
  readonly platform: Platform;
}

export interface Op {
  readonly id: OpId;
  /** Its name. */
  readonly label: TextKey;
  /** The thin text after the name in the palette and the key list: the menu, or the part it acts on. */
  readonly where: TextKey;
  /** The intent of its default key, when it goes the same way as that key (the keys a person sets read it). */
  readonly action?: KeyAction;
  /** The default key as written (spec 4). With `c`, none when what is chosen now has no such key (no track selected). */
  readonly key?: (k: KeyNames, c?: Ctx) => string | undefined;
  /** In the command palette (default true). */
  readonly palette?: boolean;
  /** Listed in the command palette only while this holds: a row of a track's menu that the selected track's kind has. */
  listed?(c: Ctx): boolean;
  usable(c: Ctx): boolean;
  /** The choice mark of an on/off row; none for an action. */
  checked?(c: Ctx): boolean;
  /** Why it cannot be used now (shown on hover). */
  hint?(c: Ctx): TextKey | undefined;
  /** Does it to what is chosen now. */
  run?(c: Ctx): void;
  /**
   * Its ▸ list. The palette names a row of it by this id, "/" and its place: its index (headings and separators counted), or
   * its word (ListRow.place).
   */
  items?(c: Ctx): ListEntry[];
  /**
   * The rows of its ▸ list are made from the song or the PC, so their places change: the palette lists only the rows that are
   * there whatever the data, by their own word (ListRow.place).
   */
  readonly changing?: boolean;
}

/** A row of a menu tree: an operation by its id, a separator or a heading. */
export type Item = { readonly op: OpId } | { readonly kind: "separator" } | { readonly kind: "heading"; readonly label: string };
