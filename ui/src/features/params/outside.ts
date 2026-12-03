// The numbers of an outside device's settings (OutsidePanel.svelte). Pure functions.

import { tidy } from "../../model/valueClamp";

/** A whole number typed into a box, kept in `lo..=hi`; `null` for text that is not a whole number. */
export function readWhole(text: string, lo: number, hi: number): number | null {
  const s = tidy(text);
  if (!/^-?\d+$/.test(s)) return null;
  return Math.min(hi, Math.max(lo, Number(s)));
}
