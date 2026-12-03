// The rows of a menu list (MenuList.svelte): the menu bar's lists, the context menus and their ▸ lists. Does not know the DOM.

import { t, type TextKey } from "../../text";

export interface ListRow {
  kind: "row";
  label: string;
  /** The text key of the label, when the row has one: the command palette's id of the row. */
  id?: TextKey;
  /**
   * A row that is in its ▸ list whatever the song or the PC holds (「今のミックスを残す…」): the command palette names it by
   * "<list id>/<place>" with this word, not with its index.
   */
  place?: string;
  /** The intent of the row's key, when it goes the same way as a key (the command palette shows and keeps it). */
  action?: { readonly kind: string };
  /** The key written on the right of the row (as written). */
  key?: string;
  usable: boolean;
  /** The choice mark of on/off rows and choice rows. undefined is an action row (the mark stays empty). */
  checked?: boolean;
  run?: () => void;
  /** The reason it is disabled. Shown inside the row only on hover. */
  hint?: string;
  /** The ▸ child list (opens to the right). */
  sub?: ListEntry[];
  /** Thin text after the name (the place of a recent song). */
  detail?: string;
  /** Color list row (spec 2): a 24×12 color sample after the choice mark. Track colors 1–5. */
  swatch?: number;
}
export interface ListHeading {
  kind: "heading";
  label: string;
}
export interface ListSeparator {
  kind: "separator";
}
/** A reading (a number) in a list, such as in the overflow part: its name left, its value right. Not pressable. */
export interface ListReading {
  kind: "reading";
  label: string;
  value: string;
}
export type ListEntry = ListRow | ListHeading | ListSeparator | ListReading;

/** How keys are written (「Ctrl Shift S」「Cmd ,」「Shift M」). Mac uses Cmd and Option (spec 7 A-2). */
export function keyNames(platform: "mac" | "other") {
  const mod = platform === "mac" ? t("key.cmd") : t("key.ctrl");
  const alt = platform === "mac" ? t("key.option") : t("key.alt");
  return {
    mod: (k: string) => `${mod} ${k}`,
    modShift: (k: string) => `${mod} ${t("key.shift")} ${k}`,
    modAlt: (k: string) => `${mod} ${alt} ${k}`,
    shift: (k: string) => `${t("key.shift")} ${k}`,
    alt: (k: string) => `${alt} ${k}`,
  };
}
