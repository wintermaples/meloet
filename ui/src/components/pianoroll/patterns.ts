// 「パターン ▾」 of the piano roll (round 12, P4): the rows under their headings, where 「置く」 puts the chosen one, and the
// intents of ▶ and 「置く」. Pure functions that do not know the DOM.

import { PATTERN_GROUPS, type ClipView, type Command, type PatternGroup, type PatternSampleView, type PatternView } from "../../bridge";
import { barAt } from "../../time/bars";
import type { TempoMap } from "../../time/tempoMap";
import { t, type TextKey } from "../../text";
import { firstBar } from "./progression";

export type PatternEntry =
  | { kind: "heading"; group: PatternGroup; label: string; folded: boolean }
  | { kind: "row"; id: string; pattern: PatternView; name: string };

export interface PatternModel {
  entries: PatternEntry[];
  /** The rows ↑ ↓ moves through (not the ones in a folded heading). */
  rows: string[];
}

/** What the list keeps while the app runs (screen only): the folded headings. The headings start open. */
export const patternUi: { folded: ReadonlySet<PatternGroup> } = { folded: new Set() };

export const patternName = (id: string): string => t(`pattern.${id}` as TextKey);

export function patternModel(patterns: readonly PatternView[], folded: ReadonlySet<PatternGroup>): PatternModel {
  const entries: PatternEntry[] = [];
  const rows: string[] = [];
  for (const group of PATTERN_GROUPS) {
    const items = patterns.filter((p) => p.group === group);
    if (items.length === 0) continue;
    const isFolded = folded.has(group);
    entries.push({ kind: "heading", group, label: t(`pattern.group.${group}`), folded: isFolded });
    if (isFolded) continue;
    for (const p of items) {
      entries.push({ kind: "row", id: p.id, pattern: p, name: patternName(p.id) });
      rows.push(p.id);
    }
  }
  return { entries, rows };
}

/** The row `by` rows from `chosen` (stops at the ends); the first row when the chosen one is not among them. */
export function stepPattern(rows: readonly string[], chosen: string | null, by: number): string | null {
  const i = chosen === null ? -1 : rows.indexOf(chosen);
  if (i < 0) return rows[0] ?? null;
  return rows[Math.max(0, Math.min(rows.length - 1, i + by))]!;
}

/** The tick 「置く」 starts from: the head of the bar 「進行から並べる」 would put its first chord in. */
export function patternStart(map: TempoMap, playLine: number, clip: { start: number; end: number } | null): number {
  return barAt(map, firstBar(map, playLine, clip) + 1).head;
}

/** ▶ of a row: play it with the kit of `track` (the shown track), or stop it when it is the one playing. */
export function listenCommand(sample: PatternSampleView | null, id: string, track: number | null): Command {
  return sample?.id === id ? { type: "stopSample" } : { type: "playPattern", id, track };
}

/** 「置く」 (Enter): into the shown clip's take, or with no clip onto the play target. */
export function placeCommand(map: TempoMap, playLine: number, clip: Pick<ClipView, "start" | "end" | "takeId"> | null, id: string): Command {
  return { type: "addPattern", take: clip?.takeId ?? null, id, start: patternStart(map, playLine, clip) };
}
