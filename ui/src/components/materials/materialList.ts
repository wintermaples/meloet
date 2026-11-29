// Round 14 X3: what the shelf's 「素材」 list shows (spec 3, round 14 X3). Pure functions that do not know the DOM.
// The list goes folder by folder (a heading each, open at first), each folder's files in the order of their places in it, as Rust sends them.
// The query and 「お気に入り」 are the shelf's own (shelfUi in tracks.svelte.ts); a folded heading is kept only by the screen.

import type { MaterialKey, MaterialView, MaterialsView } from "../../bridge";
import { STATUS_JOIN, t } from "../../text";
import { pitchClassName } from "../format";

export interface MaterialLook {
  query: string;
  favoritesOnly: boolean;
  /** Folder headings folded or opened (only the ones changed from the first form, open). */
  open: Readonly<Record<string, boolean>>;
}

export interface MaterialRow {
  kind: "material";
  id: string;
  item: MaterialView;
  /** The file's name, without the folders it is in. */
  name: string;
}

export interface MaterialHeading {
  kind: "heading";
  id: string;
  folder: number;
  label: string;
  count: string;
  folded: boolean;
  /** The folder is not there. */
  missing: boolean;
}

export type MaterialEntry = MaterialRow | MaterialHeading;

export interface MaterialModel {
  entries: MaterialEntry[];
  /** The rows ↑ ↓ moves through (not those inside a folded heading). */
  rows: MaterialRow[];
  /** The rows the query and 「お気に入り」 leave (folded ones too). */
  shown: number;
}

export const headingId = (folder: number) => `mf:${folder}`;

/** The file's name: the last part of its place. */
export function materialName(item: MaterialView): string {
  return item.path.slice(item.path.lastIndexOf("/") + 1);
}

/** Every word of the query is in the place inside the folder or in the folder (small and capital letters alike). */
export function materialMatches(item: MaterialView, folder: string, query: string): boolean {
  const words = query.trim().toLowerCase().split(/\s+/).filter((w) => w !== "");
  const hay = `${folder}/${item.path}`.toLowerCase();
  return words.every((w) => hay.includes(w));
}

export function materialModel(view: MaterialsView, look: MaterialLook): MaterialModel {
  const entries: MaterialEntry[] = [];
  const rows: MaterialRow[] = [];
  let shown = 0;
  for (const folder of view.folders) {
    const items = view.items.filter(
      (i) => i.folder === folder.id && (!look.favoritesOnly || i.star) && materialMatches(i, folder.shownPath, look.query),
    );
    if (items.length === 0 && (look.query.trim() !== "" || look.favoritesOnly)) continue;
    shown += items.length;
    const id = headingId(folder.id);
    const folded = look.open[id] === false;
    entries.push({
      kind: "heading",
      id,
      folder: folder.id,
      label: folder.shownPath,
      count: t("material.count", { count: items.length }),
      folded,
      missing: folder.missing,
    });
    if (folded) continue;
    for (const item of items) {
      const row: MaterialRow = { kind: "material", id: `m:${item.id}`, item, name: materialName(item) };
      entries.push(row);
      rows.push(row);
    }
  }
  return { entries, rows, shown };
}

/** 「すべて」 and 「お気に入り」 of the bar. */
export function materialCounts(view: MaterialsView): { all: number; favorites: number } {
  return { all: view.items.length, favorites: view.items.filter((i) => i.star).length };
}

/** 「Am」「C」, as the piano roll names keys. */
export function keyText(key: MaterialKey): string {
  const root = pitchClassName(key.root);
  return key.minor ? t("pr.keyChordMinor", { root }) : root;
}

/** 「120」「92.5」. */
export function bpmText(bpm: number): string {
  return String(Math.round(bpm * 100) / 100);
}

/**
 * The right side of a row: a one-shot 「0.4 秒」, a loop 「2 小節 ・ 120 → 96」 (its bars at its own tempo, in the song's
 * meter), and the key after them (「1.2 秒 ・ C」). `quartersPerBar` is the song's meter where the play line is.
 */
export function materialDetail(item: MaterialView, songBpm: number, quartersPerBar: number): string {
  const parts: string[] = [];
  const seconds = item.lengthMs === null ? null : item.lengthMs / 1000;
  if (item.tempoCenti !== null) {
    const bpm = item.tempoCenti / 100;
    if (seconds !== null) {
      const bars = (seconds * bpm) / 60 / quartersPerBar;
      const whole = Math.round(bars);
      const shown = whole > 0 && Math.abs(bars - whole) / whole < 0.02 ? String(whole) : String(Math.round(bars * 10) / 10);
      parts.push(t("material.bars", { bars: shown }));
    }
    parts.push(t("material.fit", { from: bpmText(bpm), to: bpmText(songBpm) }));
  } else if (seconds !== null) {
    parts.push(t("material.seconds", { seconds: seconds < 10 ? (Math.round(seconds * 10) / 10).toFixed(1) : String(Math.round(seconds)) }));
  }
  if (item.key) parts.push(keyText(item.key));
  return parts.join(STATUS_JOIN);
}

/** ↑ ↓ from the chosen row (none: the first or the last). Stops at the ends. */
export function stepMaterial(rows: readonly MaterialRow[], chosen: number | null, delta: 1 | -1): MaterialRow | null {
  if (rows.length === 0) return null;
  const at = rows.findIndex((r) => r.item.id === chosen);
  if (at < 0) return delta > 0 ? rows[0]! : rows[rows.length - 1]!;
  return rows[Math.min(rows.length - 1, Math.max(0, at + delta))] ?? null;
}
