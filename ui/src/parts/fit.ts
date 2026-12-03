// What to hide when the width is not enough (spec 1 "Rules for the scale", the band tabs in spec 3).
// The rows measure their widths; band tabs are estimated in px at 100 % and multiplied by the scale. Pure functions with no DOM.

import { line, space, text } from "../design/tokens";

/** Hides in the order of order until it fits in available. widths is base and the added width of each part. stubs is the width of what stays after hiding. */
function foldParts<K extends string>(
  order: readonly K[],
  available: number,
  widths: { base: number } & Record<K, number>,
  stubs: Partial<Record<K, number>>,
): Record<K, boolean> {
  const shown = Object.fromEntries(order.map((k) => [k, true])) as Record<K, boolean>;
  let need = widths.base;
  for (const k of order) need += widths[k];
  for (const k of order) {
    if (need <= available) break;
    shown[k] = false;
    need -= widths[k] - (stubs[k] ?? 0);
  }
  return shown;
}

/**
 * How a part leaves its row (spec 3 "Fitting in the smallest window"): it goes away, it leaves a ▾ of its own (stubs),
 * or it goes into the overflow part at the right end of the row.
 */
export type Leaves = "hide" | "stub" | "overflow";
export interface FoldStep<K extends string> {
  part: K;
  leaves: Leaves;
}
export interface Folded<K extends string> {
  shown: Record<K, boolean>;
  /** The parts in the overflow part. The row's owner lists them in row order, not in the order they left. */
  inOverflow: Set<K>;
  /**
   * The width the folded row takes, the overflow part included. A part that only comes into room left fits when it adds
   * no more than `available - need`.
   */
  need: number;
}

/**
 * Hides the parts of a row in `order` until it fits in `available`. widths is base (what never leaves, with the padding
 * and gaps) and the width each part adds (with the gap before it); stubs is what stays of a "stub" part; overflow is the
 * overflow button with its gap, counted once, as soon as one part goes into it.
 */
export function fold<K extends string>(
  order: readonly FoldStep<K>[],
  available: number,
  widths: { base: number } & Record<K, number>,
  stubs: Partial<Record<K, number>>,
  overflow: number,
): Folded<K> {
  const shown = Object.fromEntries(order.map((s) => [s.part, true])) as Record<K, boolean>;
  const inOverflow = new Set<K>();
  let need = widths.base;
  for (const s of order) need += widths[s.part];
  for (const s of order) {
    if (need <= available) break;
    shown[s.part] = false;
    need -= widths[s.part];
    if (s.leaves === "stub") need += stubs[s.part] ?? 0;
    if (s.leaves === "overflow") {
      if (inOverflow.size === 0) need += overflow;
      inOverflow.add(s.part);
    }
  }
  return { shown, inOverflow, need };
}

/** The order of hiding in the piano roll tool row: the tool keys, then the clip text (mock F-PR150). */
const TOOLBAR_ORDER = ["keys", "info"] as const;
export type ToolbarPart = (typeof TOOLBAR_ORDER)[number];
export type ToolbarParts = Record<ToolbarPart, boolean>;

/** The piano roll tool row. widths has the same shape as for the transport (base is what is always shown). */
export function toolbarParts(available: number, widths: { base: number } & Record<ToolbarPart, number>): ToolbarParts {
  return foldParts(TOOLBAR_ORDER, available, widths, {});
}

/**
 * The tool row with the label 「ほかのトラックも見る」: it hides first, so it never pushes out what the row showed before
 * (its ▾ stays, and the switch moves into the ▾'s list); then the keys and the clip text as before. ghost is the width the label adds
 * (with the gap before it).
 */
export function toolbarWithGhost(
  available: number,
  widths: { base: number } & Record<ToolbarPart, number>,
  ghost: number,
): ToolbarParts & { ghost: boolean } {
  const all = TOOLBAR_ORDER.reduce((sum, k) => sum + widths[k], widths.base);
  return { ...toolbarParts(available, widths), ghost: all + ghost <= available };
}

/**
 * The tool row with the label of 「パターン ▾」 too: it hides before everything else, leaving a ▾ of its own, so
 * it never pushes out what the row showed before. widths.base has that ▾; pattern is the width the label adds.
 */
export function toolbarWithPattern(
  available: number,
  widths: { base: number } & Record<ToolbarPart, number>,
  ghost: number,
  pattern: number,
): ToolbarParts & { ghost: boolean; pattern: boolean } {
  const all = TOOLBAR_ORDER.reduce((sum, k) => sum + widths[k], widths.base) + ghost;
  return { ...toolbarWithGhost(available, widths, ghost), pattern: all + pattern <= available };
}

/** The advance of one IBM Plex Mono character (with the font size as 1). */
const MONO_ADVANCE = 0.6;

/** Estimated text width (text.s, 100 %). A Japanese character is the font size wide; others are one IBM Plex Mono character. */
export function textWidth(s: string): number {
  const em = text["text.s"].size[0];
  let w = 0;
  for (const ch of s) w += ch.charCodeAt(0) < 0x2000 ? em * MONO_ADVANCE : em;
  return w;
}

export interface BandTabWidth {
  /** Arrow, name, key, padding, divider. Always shown. */
  fixed: number;
  /** The count or current value (with the gap before it). */
  count: number;
}

/** Estimated band tab (px at 100 %). */
export function bandTabWidth(name: string, count: string, key: string): BandTabWidth {
  const pad = space["space.3"][0] * 2 + line["line.hair"];
  const gap = space["space.2"][0];
  return {
    fixed: pad + textWidth("▸") + gap + textWidth(name) + gap + textWidth(key),
    count: gap + textWidth(count),
  };
}

/**
 * Which band tab counts or current values to show. The bands on the right lose theirs first (spec 3).
 * width is the band tab row in CSS px; reserved is other width needed, such as the hint at the right end (px at 100 %).
 */
export function bandCountsShown(width: number, scale: number, tabs: readonly BandTabWidth[], reserved = 0): boolean[] {
  const room = (width * 100) / scale - reserved;
  const shown = tabs.map(() => true);
  let need = tabs.reduce((sum, tab) => sum + tab.fixed + tab.count, 0);
  for (let i = tabs.length - 1; i >= 0 && need > room; i--) {
    shown[i] = false;
    need -= tabs[i]!.count;
  }
  return shown;
}
