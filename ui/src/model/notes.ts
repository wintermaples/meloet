// Pure readings of a take's notes for the piano roll and the panels and menus beside it: the shown take at its positions
// in the song, the selection, the grid's steps and the texts of positions and lengths. No DOM, no px.

import type { IndexRange, TakeNotes } from "../bridge";
import { barsMap } from "../time/bars";
import { barBeatTick, tickText, ticksPerBeat, type Bars, type Meter } from "../time/position";

// ---- Notes of the shown take (read at their positions in the song) ----

export interface Shown {
  take: TakeNotes;
  /** The song position of the take's tick 0 (clip start + take_offset). */
  base: number;
  /** The longest note (to find what is visible). */
  maxLength: number;
  /** The clip's range [from, to) (in the song). Notes that start outside it (moved out by trimming the edge) are not shown. */
  from: number;
  to: number;
}

export function shownOf(take: TakeNotes, base: number, range: { from: number; to: number } = { from: -Infinity, to: Infinity }): Shown {
  let maxLength = 0;
  for (let i = 0; i < take.lengths.length; i++) maxLength = Math.max(maxLength, take.lengths[i]!);
  return { take, base, maxLength, from: range.from, to: range.to };
}

/** Whether to show note i (whether it starts inside the clip's range). */
export const noteShown = (n: Shown, i: number) => {
  const s = n.base + n.take.starts[i]!;
  return s >= n.from && s < n.to;
};

export const noteStart = (n: Shown, i: number) => n.base + n.take.starts[i]!;
export const noteEnd = (n: Shown, i: number) => n.base + n.take.starts[i]! + n.take.lengths[i]!;
export const noteCount = (n: Shown | null) => n?.take.starts.length ?? 0;

/** The first index of the notes that may touch ticks [from, to) (binary search, since they are in start order). */
export function firstNoteFrom(n: Shown, from: number): number {
  const target = from - n.base - n.maxLength;
  const s = n.take.starts;
  let lo = 0;
  let hi = s.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (s[mid]! < target) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** Passes the indexes of notes touching ticks [from, to) to each, in order. Notes that start outside the clip's range are not passed. */
export function eachNoteIn(n: Shown, from: number, to: number, each: (i: number) => void): void {
  const s = n.take.starts;
  const l = n.take.lengths;
  for (let i = firstNoteFrom(n, from); i < s.length; i++) {
    const start = n.base + s[i]!;
    if (start >= to || start >= n.to) break;
    if (start + l[i]! > from && start >= n.from) each(i);
  }
}

// ---- Selection ----

export function indexesOf(ranges: readonly IndexRange[]): number[] {
  const out: number[] = [];
  for (const r of ranges) for (let i = r.start; i < r.end; i++) out.push(i);
  return out;
}

export function selectionFlags(count: number, ranges: readonly IndexRange[]): Uint8Array {
  const flags = new Uint8Array(count);
  for (const r of ranges) flags.fill(1, Math.min(r.start, count), Math.min(r.end, count));
  return flags;
}

// ---- Grid ----

export const snapTick = (tick: number, step: number) => Math.round(tick / step) * step;

/** The list of grids (the owner's decision). 0 is one bar. */
export const GRID_DIVISIONS = [0, 2, 4, 8, 16, 32] as const;

// ---- Text ----

/** 「3.1.0000」 (bar . beat . tick). */
export function positionText(tick: number, bars: Bars): string {
  const b = barBeatTick(tick, bars);
  return `${b.bar}.${b.beat}.${tickText(b.tick)}`;
}

/** 「1.0960」 (beat . tick). */
export function lengthText(ticks: number, meter: Meter): string {
  const perBeat = ticksPerBeat(meter);
  const t = Math.max(0, Math.round(Math.abs(ticks)));
  const beats = Math.floor(t / perBeat);
  return `${beats}.${tickText(t % perBeat)}`;
}

/** 「+2」「−2」. 0 is 「+0」. */
export const signed = (v: number) => `${v < 0 ? "−" : "+"}${Math.abs(v)}`;
/** 「+0.0960」「−1.0000」。 */
export const signedLength = (ticks: number, meter: Meter) => `${ticks < 0 ? "−" : "+"}${lengthText(ticks, meter)}`;

/** 「1–4」: the bars of the clip (including the last bar). */
export function barsText(start: number, end: number, bars: Bars): string {
  const map = barsMap(bars);
  const first = map.meterAt(start).bar + 1;
  const e = map.meterAt(end);
  const last = Math.max(first, e.barTick === Math.max(0, Math.floor(end)) ? e.bar : e.bar + 1);
  return `${first}–${last}`;
}
