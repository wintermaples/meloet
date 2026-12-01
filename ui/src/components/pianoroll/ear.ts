// Round 14 E12, 「耳コピ」 (no mock; spec 3 E12, readings spec 7 A-33 E12): what the desk's row says, the notes it found as the note area
// draws and presses them, and where its line is while the part is heard. Pure functions that do not know the DOM.
// A note found is drawn at its pitch as a voice's blob is (between two rows when it is not on a key): a gray.5 note with a gray.8 frame,
// under the notes of the shown take. A press on it writes the nearest key there, as long as the note found (one step, `addNote`).

import { EAR_MOST_S, type Command, type EarCopyView, type EarFocus, type EarNoteView, type EarSource } from "../../bridge";
import type { Batch } from "../../gl/batch";
import { rgb } from "../../gl/color";
import { HAIR, type Box } from "../../gl/paint";
import { t, type TextKey } from "../../text";
import type { TempoMap } from "../../time/tempoMap";
import { xToTick, type RollGeom } from "./geom";

/** The speeds of the ▾, fastest first (percent). */
export const EAR_SPEEDS: readonly number[] = [100, 90, 80, 75, 70, 60, 50];

export const EAR_FOCUSES: readonly { focus: EarFocus; key: TextKey; tip: TextKey | null }[] = [
  { focus: "all", key: "ear.focusAll", tip: null },
  { focus: "low", key: "ear.focusLow", tip: "ear.focusLowTip" },
  { focus: "middle", key: "ear.focusMiddle", tip: "ear.focusMiddleTip" },
];

export const sameSource = (a: EarSource | null, b: EarSource | null): boolean =>
  a === b || (a !== null && b !== null && a.kind === b.kind && (a.kind === "reference" || (b.kind === "track" && a.id === b.id)));

/** A row of the ▾ of what is listened to. */
export function earSourceLabel(view: EarCopyView, source: EarSource | null): string {
  const row = source === null ? undefined : view.sources.find((s) => sameSource(s.source, source));
  if (!row) return t("ear.sourceNone");
  return row.source.kind === "reference" ? t("ear.sourceReference", { name: row.name }) : row.name;
}

/** What the row says on its right. */
export function earStateText(view: EarCopyView): string {
  switch (view.state) {
    case "noSource":
      return t("ear.noSource");
    case "noRange":
      return t("ear.noRange");
    case "tooLong":
      return t("ear.tooLong", { seconds: EAR_MOST_S });
    case "noOutput":
      return t("ear.noOutput");
    case "finding":
      return t("ear.finding");
    case "unreadable":
      return t("ear.unreadable");
    case "ready":
      return view.notes.length === 0 ? t("ear.nothing") : t("ear.found", { count: view.notes.length });
  }
}

/** The key a found pitch is written as: the nearest one. */
export const earKey = (cents: number): number => Math.round(cents / 100);

/** The top of a found note's rectangle in the note area (CSS px): a note's, at its pitch. */
export const earTop = (g: RollGeom, cents: number): number => (g.topKey - cents / 100) * g.rowH;

/** The found note under (x, y) of the note area (CSS px), the one that starts last when two are. */
export function earNoteAt(notes: readonly EarNoteView[], g: RollGeom, x: number, y: number): EarNoteView | null {
  if (g.drum || y < 0 || y >= g.height) return null;
  const tick = xToTick(g, x);
  let found: EarNoteView | null = null;
  for (const n of notes) {
    if (n.start > tick) break;
    if (tick >= n.end) continue;
    const top = earTop(g, n.cents);
    if (y >= top && y < top + g.rowH) found = n;
  }
  return found;
}

/** The step that writes `note` into the take `take` (`null`: as the draw tool, a new clip on the track the keys play). */
export function earWriteCommand(note: EarNoteView, take: number | null, velocity: number): Command | null {
  const key = earKey(note.cents);
  if (key < 0 || key > 127 || note.end <= note.start) return null;
  return { type: "addNote", take, start: note.start, length: note.end - note.start, key, velocity };
}

/** Where the line is `elapsedMs` after the part started to be heard from its head; `null` while it is not heard. */
export function earLineTick(view: EarCopyView, map: TempoMap, elapsedMs: number): number | null {
  if (!view.playing || view.heardMs <= 0 || view.from === null || view.to === null) return null;
  const into = ((elapsedMs % view.heardMs) + view.heardMs) % view.heardMs;
  const seconds = map.secondsAt(view.from) + (into / 1000) * (view.speed / 100);
  return Math.min(view.to, Math.max(view.from, map.tickAt(seconds)));
}

export interface EarPicture {
  notes: readonly EarNoteView[];
}

/** The notes found, on the note area's canvas, under the notes of the shown take. Coordinates as in paint.ts. */
export function paintEar(out: Batch, box: Box, g: RollGeom, p: EarPicture, noteH: number, dpr: number): void {
  if (g.drum || p.notes.length === 0) return;
  const rowH = g.rowH * dpr;
  const ppt = g.ppt * dpr;
  const from = g.scrollTick;
  const to = g.scrollTick + g.width / g.ppt;
  const fill = rgb("color.gray.5");
  const line = rgb("color.gray.8");
  for (const n of p.notes) {
    if (n.end < from) continue;
    if (n.start > to) break;
    const mid = box.y0 + (g.topKey - n.cents / 100) * rowH + rowH / 2;
    const y0 = Math.round(mid - noteH / 2);
    const y1 = y0 + noteH;
    if (y0 > box.y1 || y1 < box.y0) continue;
    const x0 = Math.round(box.x0 + (n.start - g.scrollTick) * ppt);
    const x1 = Math.max(x0 + 2 * HAIR, Math.round(box.x0 + (n.end - g.scrollTick) * ppt));
    out.rect(x0, y0, x1, y1, fill);
    out.rect(x0, y0, x1, y0 + HAIR, line);
    out.rect(x0, y1 - HAIR, x1, y1, line);
    out.rect(x0, y0, x0 + HAIR, y1, line);
    out.rect(x1 - HAIR, y0, x1, y1, line);
  }
}
