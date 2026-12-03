// What the transport shows when the width is not enough (spec 1 "Rules for the scale" (1), spec 3 "Fitting in the smallest
// window", Transport). The order is data; parts/fit.ts fold() does the folding. Pure, no DOM: Transport.svelte measures.

import { fold, type FoldStep } from "../../parts/fit";

/**
 * 「重ねる」 stands for itself and 「弾き直し」 beside it: the two come and go together. keys are the key hints at the right end
 * of buttons (spec 4).
 */
export type TransportPart = "keepPlayed" | "keys" | "songName" | "load" | "countIn" | "positionLabels" | "overdub";

/**
 * The order of hiding: 「さっきのを残す」 first of all (nothing that was there before gives way to it), then the key hints, then
 * spec 1 (1), and 「重ねる」 only when nothing else is left (7 A-27: 「ループ」 never hides). The song name leaves its ▾ (stubs);
 * the count-in leaves the metronome's ▾, which is always in the row.
 */
export const TRANSPORT_ORDER: readonly FoldStep<TransportPart>[] = [
  { part: "keepPlayed", leaves: "overflow" },
  { part: "keys", leaves: "hide" },
  { part: "songName", leaves: "stub" },
  { part: "load", leaves: "overflow" },
  { part: "countIn", leaves: "stub" },
  { part: "positionLabels", leaves: "hide" },
  { part: "overdub", leaves: "overflow" },
];

/**
 * Measured widths (CSS px). base is what never leaves (with the padding and gaps); each part is the width it adds when shown
 * (with the gap before it). For the count-in, the larger of its normal width and its width during the count-in (so nothing moves
 * when it starts).
 */
export type TransportWidths = { base: number } & Record<TransportPart, number>;
/** What stays of a part that leaves a ▾ of its own (the song's ▾, 28), with the gap before it. */
export type TransportStubs = Partial<Record<TransportPart, number>>;

export interface TransportFit {
  shown: Record<TransportPart, boolean>;
  /** The parts in the overflow part. */
  inOverflow: ReadonlySet<TransportPart>;
  /** The bars of the master's sound (E7). */
  spectrum: boolean;
}

/** Everything in the row (before the first measure). */
export const ALL_SHOWN: TransportFit = {
  shown: { keepPlayed: true, keys: true, songName: true, load: true, countIn: true, positionLabels: true, overdub: true },
  inOverflow: new Set(),
  spectrum: false,
};

/**
 * The parts to show in `available` CSS px. overflow is the overflow button with the gap before it. spectrum is the width the
 * bars of the master's sound add (with the gap before them), null while they are off: they come only into the room left when
 * everything else is as it would be without them, so they never push anything out, and never while the overflow part holds
 * anything (user).
 */
export function transportFit(
  available: number,
  widths: TransportWidths,
  stubs: TransportStubs,
  overflow: number,
  spectrum: number | null,
): TransportFit {
  const folded = fold(TRANSPORT_ORDER, available, widths, stubs, overflow);
  const bars = spectrum !== null && folded.inOverflow.size === 0 && folded.need + spectrum <= available;
  return { shown: folded.shown, inOverflow: folded.inOverflow, spectrum: bars };
}

export function sameFit(a: TransportFit, b: TransportFit): boolean {
  if (a.spectrum !== b.spectrum || a.inOverflow.size !== b.inOverflow.size) return false;
  return TRANSPORT_ORDER.every(({ part }) => a.shown[part] === b.shown[part] && a.inOverflow.has(part) === b.inOverflow.has(part));
}
