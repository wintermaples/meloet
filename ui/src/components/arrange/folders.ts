// Folders in the arrange (spec 3, round 13 P1). Pure functions that do not know the DOM.
// A folder's row (size.row) is right above its first track; folded (▸), its tracks have no rows and the row shows their clips thin.
// x is as in arrangeGeom: "px from the song start − horizontal scroll"; y is px from the top of the track rows.

import type { FolderView, TrackView } from "../../bridge";
import type { GlRect } from "../../gl/slot";
import { tickToX, trackColor, type View } from "../arrangeGeom";

/** A folder's row: before the shown track at `at` (`shown.length`: after the last one). */
export interface FolderSpot {
  folder: FolderView;
  at: number;
}

export interface FolderLayout {
  /** The tracks that have a row: those of a folded folder do not. */
  shown: TrackView[];
  spots: FolderSpot[];
}

export function folderLayout(tracks: readonly TrackView[], folders: readonly FolderView[]): FolderLayout {
  const shown: TrackView[] = [];
  const spots: FolderSpot[] = [];
  const of = new Map<number, FolderView>();
  for (const f of folders) for (const id of f.tracks) of.set(id, f);
  for (const track of tracks) {
    const f = of.get(track.id);
    if (f && f.tracks[0] === track.id) spots.push({ folder: f, at: shown.length });
    if (!f?.folded) shown.push(track);
  }
  return { shown, spots };
}

/** The folder `track` (an id) is in. */
export function folderOf(folders: readonly FolderView[], track: number): FolderView | undefined {
  return folders.find((f) => f.tracks.includes(track));
}

/**
 * The clips of a folded folder's tracks in its row: one thin line per track, top to bottom in their order, in the track's color
 * (as the overview draws them). `pad`: above and below the lines and between them.
 */
export function folderClipRects(
  v: View,
  members: readonly TrackView[],
  top: number,
  height: number,
  o: { pad: number; hair: number; lineMax: number },
): GlRect[] {
  const n = members.length;
  if (n === 0) return [];
  const room = height - 2 * o.pad;
  const stride = room / n;
  const lineH = Math.max(o.hair, Math.min(o.lineMax, stride - o.hair));
  const out: GlRect[] = [];
  members.forEach((track, i) => {
    const y = top + o.pad + i * stride + (stride - lineH) / 2;
    for (const c of track.clips) {
      const x0 = Math.max(tickToX(v, c.start), -o.hair);
      const x1 = Math.min(tickToX(v, c.end) - o.hair, v.width + o.hair);
      if (x1 > x0) out.push({ x: x0, y, w: x1 - x0, h: lineH, color: trackColor(track) });
    }
  });
  return out;
}

/** A row of the track column as a drop place: a track's row with what is under it, or a folder's row. */
export type DropEntry =
  | { kind: "track"; top: number; bottom: number; track: TrackView }
  | { kind: "folder"; top: number; bottom: number; folder: FolderView };

/**
 * Where a track dragged by its head lands: before the track at `before` of `tracks` (`tracks.length`: after the last), in `folder` (an id;
 * null: in none). `lineY`: where the accent line goes. Over a track's row, its upper half is before it and its lower half after it, in its
 * folder. Over a folder's row, its upper half is above the folder (in none) and its lower half into it: at its head, or at its end when it
 * is folded. Below the last track of a folder is out of it only over the row that follows.
 */
export interface Drop {
  before: number;
  folder: number | null;
  lineY: number;
}

export function trackDrop(entries: readonly DropEntry[], y: number, tracks: readonly TrackView[], folders: readonly FolderView[]): Drop {
  const index = (id: number) => tracks.findIndex((t) => t.id === id);
  const first = entries[0];
  if (!first || y < first.top) return { before: 0, folder: null, lineY: first?.top ?? 0 };
  const hit = entries.find((e) => y >= e.top && y < e.bottom);
  if (!hit) return { before: tracks.length, folder: null, lineY: entries[entries.length - 1]!.bottom };
  const upper = y < (hit.top + hit.bottom) / 2;
  if (hit.kind === "track") {
    const at = index(hit.track.id);
    const folder = folderOf(folders, hit.track.id)?.id ?? null;
    return upper ? { before: at, folder, lineY: hit.top } : { before: at + 1, folder, lineY: hit.bottom };
  }
  const f = hit.folder;
  const head = index(f.tracks[0]!);
  if (upper) return { before: head, folder: null, lineY: hit.top };
  return f.folded ? { before: index(f.tracks[f.tracks.length - 1]!) + 1, folder: f.id, lineY: hit.bottom } : { before: head, folder: f.id, lineY: hit.bottom };
}

/** The `PlaceTrack` of a drop of the track at `from`; null when it changes nothing. */
export function placeOf(drop: Drop, from: number, track: TrackView, folders: readonly FolderView[]): { to: number; folder: number | null } | null {
  const to = drop.before > from ? drop.before - 1 : drop.before;
  const now = folderOf(folders, track.id)?.id ?? null;
  return to === from && drop.folder === now ? null : { to, folder: drop.folder };
}
