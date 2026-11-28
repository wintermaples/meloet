// Lyric lines in time (spec 3 V1, round 13). Pure functions with no DOM: where a line ends, which line the play position is in,
// and how many of its characters are lit (one at a time, linearly in time from the line's start to the next line's start).

import { LYRIC_LAST_BARS, type LyricView } from "../bridge";
import type { TempoMap } from "../time/tempoMap";

const segmenter = typeof Intl !== "undefined" && "Segmenter" in Intl ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;

/** The characters as a person counts them (a letter with its marks, an emoji with its joiners: one). Spaces count. */
export function characters(text: string): string[] {
  return segmenter ? Array.from(segmenter.segment(text), (s) => s.segment) : Array.from(text);
}

/** Where the line at `index` stops: the next line's tick, or for the last one LYRIC_LAST_BARS bars after it. */
export function lineEnd(lyrics: readonly LyricView[], index: number, map: TempoMap): number {
  const next = lyrics[index + 1];
  if (next) return next.tick;
  const tick = lyrics[index]?.tick ?? 0;
  const at = map.meterAt(tick);
  return map.tickOfBar(at.bar + LYRIC_LAST_BARS) + (tick - at.barTick);
}

export interface LyricsNow {
  /** The line shown large: the one the position is in, or before the first line the first. Null after the last one ended. */
  line: number | null;
  /** The line after it, shown small. */
  next: number | null;
  /** How many characters of `line` are lit (0 before it starts). */
  lit: number;
}

/** `count`: the characters of each line (`characters(text).length`), in the order of `lyrics`. */
export function lyricsAt(lyrics: readonly LyricView[], count: readonly number[], tick: number, map: TempoMap): LyricsNow {
  if (lyrics.length === 0) return { line: null, next: null, lit: 0 };
  let line = -1;
  for (let i = 0; i < lyrics.length && lyrics[i]!.tick <= tick; i++) line = i;
  if (line < 0) return { line: 0, next: lyrics.length > 1 ? 1 : null, lit: 0 };
  const end = lineEnd(lyrics, line, map);
  if (line === lyrics.length - 1 && tick >= end) return { line: null, next: null, lit: 0 };
  const from = map.secondsAt(lyrics[line]!.tick);
  const span = map.secondsAt(end) - from;
  const n = count[line] ?? 0;
  const part = span > 0 ? (map.secondsAt(tick) - from) / span : 1;
  const lit = Math.min(n, Math.floor(part * n) + 1);
  return { line, next: line + 1 < lyrics.length ? line + 1 : null, lit: Math.max(0, lit) };
}
