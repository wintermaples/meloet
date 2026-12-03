// The lanes' coordinates, shared by every lane drawn on the song's time (the arrange's rows and clips, automation lanes,
// the timeline rows, the comp band, the piano roll's play line). Pure functions that do not know the DOM.
// Positions are CSS px. x is "px from the song start − horizontal scroll". y is px from the top of the track rows.

import type { FolderView, LaneRef, LaneView, TrackView } from "../bridge";
import type { ColorName } from "../design/tokens";
import { hasLaneRef, type LaneOwner } from "../model/lanes";
import { TICKS_PER_QUARTER } from "../time/ticks";
import type { FolderSpot } from "./folders";

/** Sizes at that scale (CSS px). */
export interface LaneDims {
  /** size.track: row height (including the bottom line) */
  trackH: number;
  /** From the top and bottom of the row to the clip */
  inset: number;
  /** line.hair */
  hair: number;
  /** line.mark: the top edge of a clip */
  mark: number;
  /** Line height of text.s: the name line */
  nameH: number;
  /** space.1: between the name line and the notes, and between the notes and the bottom border */
  pad: number;
  /** Height of the note picture (mock.arrange.note) */
  noteH: number;
  /** The tops of the track rows (an automation band under a row adds a gap; automation/autoGeom.ts). Without it, row number × trackH. */
  tops?: readonly number[];
  /** Track row heights (a row with audio being edited is 160; rowHeights in arrange/audioClipGeom.ts). Without it, every row is trackH. With it, tops are needed too. */
  heights?: readonly number[];
}

/** The top of track row row. */
export const rowTop = (d: LaneDims, row: number) => d.tops?.[row] ?? row * d.trackH;

/** The height of track row row (including the bottom line). */
export const rowHeight = (d: LaneDims, row: number) => d.heights?.[row] ?? d.trackH;

/** The track row under y (clip area only; -1 on a band or below the last row). */
export function trackRowAt(d: LaneDims, y: number): number {
  if (!d.tops) return y >= 0 ? Math.floor(y / d.trackH) : -1;
  for (let i = 0; i < d.tops.length; i++) if (y >= d.tops[i]! && y < d.tops[i]! + rowHeight(d, i)) return i;
  return -1;
}

/** The track rows, from `from` to `to` (not included), whose boxes meet [y0, y1); `count` rows, tops in order. */
export function rowsMeeting(d: LaneDims, count: number, y0: number, y1: number): { from: number; to: number } {
  let lo = 0;
  let hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (rowTop(d, mid) + rowHeight(d, mid) <= y0) lo = mid + 1;
    else hi = mid;
  }
  const from = lo;
  hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (rowTop(d, mid) < y1) lo = mid + 1;
    else hi = mid;
  }
  return { from, to: lo };
}

/** Which track block (the row and the bands under it) y is in. Above the top is 0; below the bottom is the last row. */
export function blockAt(d: LaneDims, y: number): number {
  if (!d.tops) return Math.floor(y / d.trackH);
  let row = 0;
  for (let i = 0; i < d.tops.length; i++) if (y >= d.tops[i]!) row = i;
  return row;
}

export interface View {
  /** px per tick */
  pxPerTick: number;
  scrollX: number;
  /** Visible width */
  width: number;
}

export const tickToX = (v: View, tick: number) => tick * v.pxPerTick - v.scrollX;
export const xToTick = (v: View, x: number) => (x + v.scrollX) / v.pxPerTick;

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** The clip box of track row `row` (from 0) for ticks [start, end). */
export function clipBox(v: View, d: LaneDims, row: number, start: number, end: number): Box {
  return {
    x0: tickToX(v, start),
    x1: tickToX(v, end),
    y0: rowTop(d, row) + d.inset,
    y1: rowTop(d, row) + rowHeight(d, row) - d.hair - d.inset,
  };
}

/**
 * The box of a clip of row `row` moved `rows` rows down (up when negative), on the row it lands on, with that row's top and height.
 * Past the first or the last of the `count` rows (a move that cannot be made), rows of trackH go on above or below them.
 */
export function movedClipBox(v: View, d: LaneDims, count: number, row: number, rows: number, start: number, end: number): Box {
  const to = row + rows;
  if (to >= 0 && to < count) return clipBox(v, d, to, start, end);
  const top = to < 0 ? rowTop(d, 0) + to * d.trackH : rowTop(d, count - 1) + rowHeight(d, count - 1) + (to - count) * d.trackH;
  return { x0: tickToX(v, start), x1: tickToX(v, end), y0: top + d.inset, y1: top + d.trackH - d.hair - d.inset };
}

export function trackColor(track: Pick<TrackView, "color">): ColorName {
  return `color.track.${((track.color - 1) % 5) + 1}` as ColorName;
}

/** Page by one page: move in steps of `width` so that position `x` (px from the song start) is visible. */
export function followScroll(x: number, scrollX: number, width: number): number {
  if (!(width > 0)) return scrollX;
  if (x >= scrollX && x < scrollX + width) return scrollX;
  return Math.max(0, scrollX + Math.floor((x - scrollX) / width) * width);
}

/** How far back the play line's box reaches: the line's move in this many seconds of play, but at least LINE_REACH_MIN px and at most LINE_REACH_MAX px. */
export const LINE_REACH_S = 0.1;
export const LINE_REACH_MIN = 8;
export const LINE_REACH_MAX = 64;

/**
 * The width (px, on device pixels) of the play line's box, which reaches back from the line. WebKit repaints a box moved by `transform`
 * at its old and its new place; for a box as thin as the line, a move of 2 device px or more between two paints leaves a gap, so the line is
 * two rectangles in every band it crosses, and with the meters and a canvas beside them that passes WebKit's 10 (architecture 7).
 * A box that reaches back further than the line moves between paints keeps its old and new place in one rectangle.
 */
export function lineReach(pxPerTick: number, fastestBpm: number, dpr: number): number {
  const pxPerS = (pxPerTick * fastestBpm * TICKS_PER_QUARTER) / 60;
  const px = Math.min(LINE_REACH_MAX, Math.max(LINE_REACH_MIN, pxPerS * LINE_REACH_S));
  return Math.ceil(px * dpr - 1e-6) / dpr;
}

// ---- Track rows and the order of lanes ----
// Just below a track's row come the open lanes (size.lane each) and the 「＋ 帯を足す ▾」 row (size.row).

export interface RowDims {
  /** size.track */
  trackH: number;
  /** size.lane: one open lane */
  laneH: number;
  /** size.row: the 「＋ 帯を足す ▾」 row */
  rowH: number;
  /** The row whose vocal is being edited (ArrangeView.tallTrack), and its height (part.track.vocal). */
  tall?: { track: number | null; h: number };
}

export interface OpenLane {
  /** The track, or the master standing in as one (`masterOwner`). */
  track: LaneOwner;
  lane: LaneView;
  top: number;
}

export interface AddRow {
  track: TrackView;
  top: number;
}

export interface ArrangeRows {
  /** The top of each track row (in track order). */
  tops: number[];
  /** The bottom of each track block (the row, and the lanes and row below it). */
  bottoms: number[];
  /** The height of each track row (only the row whose vocal is being edited is taller). */
  heights: number[];
  lanes: OpenLane[];
  rows: AddRow[];
  /** The row 「マスター」 at the foot, while the master has a lane: its lane open (size.lane), or folded (size.row). */
  master: { top: number; height: number; folded: boolean } | null;
  /** The height of the tracks' rows, without the master's. */
  tracksHeight: number;
  /** The top of the band 「いいとこ取り」, when one is open. */
  bandTop: number | null;
  /** The rows of folders (size.row each), right above their first tracks. */
  folders: { folder: FolderView; top: number; height: number }[];
  height: number;
  /** The top of the strip of the clash map, right under its track's row, when one is shown. */
  stripTop: number | null;
}

/**
 * Tracks that show the 「＋ 帯を足す ▾」 row: only tracks that have lanes (mock F7-Answers92 and F6-AutoRec 2 to 5 have no row).
 * Where to add a gain or pan lane to a track with no lanes yet is in neither the spec nor the mock (left open for the design).
 */
export const showsAddRow = (track: TrackView) => track.lanes.length > 0;

/**
 * Lanes in the order they were added. Folded lanes are not shown (they are opened again from the 「＋ 帯を足す ▾」 list).
 * `band`: the band 「いいとこ取り」 that is open, right under its track's row and above the track's lanes.
 * `spots`: the rows of folders before the tracks they say (`folderLayout`; `tracks` are then the shown ones).
 * `strip`: the strip of the clash map, right under its track's row, above the band 「いいとこ取り」.
 */
export function arrangeRows(
  tracks: readonly TrackView[],
  folded: readonly LaneRef[],
  d: RowDims,
  master: LaneOwner | null = null,
  band: { track: number; height: number } | null = null,
  spots: readonly FolderSpot[] = [],
  strip: { track: number; height: number } | null = null,
): ArrangeRows {
  const out: ArrangeRows = { tops: [], bottoms: [], heights: [], lanes: [], rows: [], master: null, tracksHeight: 0, bandTop: null, folders: [], height: 0, stripTop: null };
  let y = 0;
  const foldersAt = (at: number) => {
    for (const s of spots) {
      if (s.at !== at) continue;
      out.folders.push({ folder: s.folder, top: y, height: d.rowH });
      y += d.rowH;
    }
  };
  for (const [at, track] of tracks.entries()) {
    foldersAt(at);
    const h = d.tall && d.tall.track === track.id ? d.tall.h : d.trackH;
    out.tops.push(y);
    out.heights.push(h);
    y += h;
    if (strip && strip.track === track.id) {
      out.stripTop = y;
      y += strip.height;
    }
    if (band && band.track === track.id) {
      out.bandTop = y;
      y += band.height;
    }
    for (const lane of track.lanes) {
      if (hasLaneRef(folded, track.id, lane.target)) continue;
      out.lanes.push({ track, lane, top: y });
      y += d.laneH;
    }
    if (showsAddRow(track)) {
      out.rows.push({ track, top: y });
      y += d.rowH;
    }
    out.bottoms.push(y);
  }
  foldersAt(tracks.length);
  out.tracksHeight = y;
  const lane = master?.lanes[0];
  if (master && lane) {
    const shut = hasLaneRef(folded, master.id, lane.target);
    out.master = { top: y, height: shut ? d.rowH : d.laneH, folded: shut };
    if (!shut) out.lanes.push({ track: master, lane, top: y });
    y += out.master.height;
  }
  out.height = y;
  return out;
}
