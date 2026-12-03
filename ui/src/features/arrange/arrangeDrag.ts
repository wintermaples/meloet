// The mouse on arrange clips (spec 3, the arrange clip part; spec 4; mock R3-Arrange). Does not know the DOM.
// Press → move → release. While moving, only the look changes; on release, exactly one MoveClips, TrimClip or RepeatClips is sent (architecture 17).
// Moving and repeating take all selected clips together. Trimming or extending an edge is only for the one grabbed clip.
// Coordinates are the same as geom/lanes.ts (x from the left edge of the visible part, y from the top of the track rows, CSS px).

import { REPEAT_COUNT_MAX, type ClipEdge, type ClipView, type Command, type TrackView } from "../../bridge";
import { t } from "../../text";
import { blockAt, clipBox, trackRowAt, type Box, type LaneDims, type View } from "../../geom/lanes";
import { positionText, signed, snapTick } from "../../model/notes";
import { barFloat, barsMap } from "../../time/bars";
import { tickText, ticksPerBar, ticksPerBeat, type Bars, type Meter } from "../../time/position";

export interface ClipHit {
  clip: ClipView;
  row: number;
  /** The id of the row's track. */
  track: number;
  /** The left or right edge (part.clip.edge). null when not on an edge. */
  edge: ClipEdge | null;
  /** On the repeat handle. It comes before `edge`. */
  repeat: boolean;
}

/** The repeat handle: `width` px at the right end of the name strip, at most 1/3 of the clip; none on a clip narrower than `minClip`. */
export interface RepeatGrip {
  width: number;
  minClip: number;
}

/** Where the repeat handle of a clip box is; null when the clip has none. */
export function repeatGripBox(d: LaneDims, b: Box, grip: RepeatGrip): Box | null {
  const w = b.x1 - b.x0;
  if (w < grip.minClip) return null;
  return { x0: b.x1 - Math.min(grip.width, w / 3), x1: b.x1, y0: b.y0, y1: Math.min(b.y1, b.y0 + d.mark + d.nameH) };
}

/** The clip under (x, y). The edge width is at most 1/3 of the clip width, so a narrow clip keeps a middle. */
export function clipHit(v: View, d: LaneDims, tracks: readonly TrackView[], x: number, y: number, edgePx: number, grip?: RepeatGrip): ClipHit | null {
  const row = trackRowAt(d, y);
  const track = tracks[row];
  if (!track) return null;
  for (const clip of track.clips) {
    const b = clipBox(v, d, row, clip.start, clip.end);
    if (x < b.x0 || x >= b.x1 || y < b.y0 || y >= b.y1) continue;
    const e = Math.min(edgePx, (b.x1 - b.x0) / 3);
    const edge: ClipEdge | null = x < b.x0 + e ? "start" : x >= b.x1 - e ? "end" : null;
    const r = grip ? repeatGripBox(d, b, grip) : null;
    const repeat = r !== null && x >= r.x0 && y < r.y1;
    return { clip, row, track: track.id, edge, repeat };
  }
  return null;
}

interface Press {
  x: number;
  y: number;
  /** true once it moved more than space.1 (until then, it was only a press) */
  moved: boolean;
}

/** One of the clips that move together. `track`: the id of its track (rows may change during a drag; ids do not). */
export interface GroupClip {
  clip: ClipView;
  track: number;
}

export type ClipDrag =
  /**
   * clip, track: the grabbed clip and its track's id. group: the clips that move together (including the grabbed clip; in track order, then start order).
   * ticks: how far to move from the original start. rows: how many shown rows down (up when negative) from their own rows. ok: all stay inside tracks and overlap nothing.
   */
  | { kind: "move"; press: Press; clip: ClipView; track: number; group: GroupClip[]; copy: boolean; ticks: number; rows: number; ok: boolean }
  /** start, end: the current edge positions (ticks in the song). */
  | { kind: "trim"; press: Press; clip: ClipView; track: number; edge: ClipEdge; start: number; end: number }
  /**
   * The repeat handle. group: the clips repeated as one block (as for a move). count: the copies now (whole ones, 0 at first).
   * room: how many copies fit before another clip, up to REPEAT_COUNT_MAX (null until it first moves).
   */
  | { kind: "repeat"; press: Press; clip: ClipView; track: number; group: GroupClip[]; count: number; room: number | null };

export interface DragInput {
  view: View;
  dims: LaneDims;
  /** The tracks that have rows (not those of a folded folder). */
  tracks: readonly TrackView[];
  /** Every track of the song, in its order: `moveClips.tracks` counts these rows. */
  all: readonly TrackView[];
  /** Ticks of one grid step (the arrange usually uses 1 bar). null with Shift. */
  step: number | null;
  /** Snap to the grid (for songs where time signature changes alter the bar length; otherwise steps of step). */
  snap?: (tick: number) => number;
  /** Movement still taken as a plain press (space.1) */
  stillPx: number;
}

export interface DragMods {
  shift: boolean;
  alt: boolean;
}

/** The clips of ids, in track order, then start order. Missing clips are dropped. */
export function groupOf(tracks: readonly TrackView[], ids: Iterable<number>): GroupClip[] {
  const want = new Set(ids);
  const out: GroupClip[] = [];
  tracks.forEach((track) => {
    for (const clip of track.clips) if (want.has(clip.id)) out.push({ clip, track: track.id });
  });
  return out;
}

/** group: the clips that move (or repeat) together (only the grabbed clip if it is not in them). Not used when an edge is grabbed. */
export function startClipDrag(hit: ClipHit, x: number, y: number, mods: DragMods, group: readonly GroupClip[] = []): ClipDrag {
  const press = { x, y, moved: false };
  const { clip, track } = hit;
  const members = group.some((g) => g.clip.id === clip.id) ? [...group] : [{ clip, track }];
  if (hit.repeat) return { kind: "repeat", press, clip, track, group: members, count: 0, room: null };
  if (hit.edge) return { kind: "trim", press, clip, track, edge: hit.edge, start: clip.start, end: clip.end };
  return { kind: "move", press, clip, track, group: members, copy: mods.alt, ticks: 0, rows: 0, ok: true };
}

const rowIn = (tracks: readonly TrackView[], id: number) => tracks.findIndex((t) => t.id === id);

/** Whether every clip of the drag is still on its track and that track still has a row. When not, the drag ends as with Esc. */
export function dragShown(d: ClipDrag, shown: readonly TrackView[]): boolean {
  const on = (clip: ClipView, id: number) => shown.some((t) => t.id === id && t.clips.some((c) => c.id === clip.id));
  return on(d.clip, d.track) && (d.kind === "trim" || d.group.every((g) => on(g.clip, g.track)));
}

/**
 * `rows` shown rows down (up when negative) for every clip of the group, as one number of rows of `all` (what `moveClips.tracks` counts).
 * null when a clip would leave the shown rows, or when the clips would need different numbers (a folded folder between their rows).
 */
export function songRows(all: readonly TrackView[], shown: readonly TrackView[], group: readonly GroupClip[], rows: number): number | null {
  let out: number | null = null;
  for (const g of group) {
    const from = rowIn(shown, g.track);
    const to = from < 0 ? undefined : shown[from + rows];
    if (!to) return null;
    const n = rowIn(all, to.id) - rowIn(all, g.track);
    if (out !== null && n !== out) return null;
    out = n;
  }
  return out;
}

/** The block a group repeats as: the earliest start to the latest end. */
export function repeatBlock(group: readonly GroupClip[]): { first: number; last: number; length: number } {
  const first = Math.min(...group.map((g) => g.clip.start));
  const last = Math.max(...group.map((g) => g.clip.end));
  return { first, last, length: last - first };
}

/** How many copies of the group's block fit one after another before a clip is in the way (at most `limit`). */
export function repeatRoom(tracks: readonly TrackView[], group: readonly GroupClip[], limit = REPEAT_COUNT_MAX): number {
  const { length } = repeatBlock(group);
  if (!(length > 0)) return 0;
  const fits = (k: number) =>
    group.every(({ clip, track }) => {
      const start = clip.start + k * length;
      const end = clip.end + k * length;
      return !tracks[rowIn(tracks, track)]?.clips.some((c) => c.start < end && start < c.end);
    });
  let n = 0;
  while (n < limit && fits(n + 1)) n++;
  return n;
}

/** Whether [start, end) can go on row. without: clips not counted (the moving ones). Ends that only touch do not overlap. */
export function placeable(tracks: readonly TrackView[], row: number, start: number, end: number, without: number | null): boolean {
  const track = tracks[row];
  if (!track || start < 0) return false;
  return !track.clips.some((c) => c.id !== without && c.start < end && start < c.end);
}

/**
 * Whether group can be placed after moving by ticks and by rows of `tracks`. false if any one goes outside the tracks, onto a track of the other kind
 * (an audio clip only on a vocal track, a keyboard clip only on a keyboard track), before the song start, or overlaps another clip.
 * For a copy, the original clips are in the way too.
 */
export function groupPlaceable(tracks: readonly TrackView[], group: readonly GroupClip[], ticks: number, rows: number, copy: boolean): boolean {
  const moving = copy ? null : new Set(group.map((g) => g.clip.id));
  return group.every(({ clip, track: id }) => {
    const from = rowIn(tracks, id);
    const track = from < 0 ? undefined : tracks[from + rows];
    const start = clip.start + ticks;
    const end = clip.end + ticks;
    if (!track || start < 0) return false;
    if ((clip.audio !== null) !== (track.kind.kind === "vocal")) return false;
    return !track.clips.some((c) => !moving?.has(c.id) && c.start < end && start < c.end);
  });
}

/** Clips touching the dragged rectangle (from either corner). In track order, then start order. */
export function clipsInBox(v: View, d: LaneDims, tracks: readonly TrackView[], ax: number, ay: number, bx: number, by: number): number[] {
  const x0 = Math.min(ax, bx);
  const x1 = Math.max(ax, bx);
  const y0 = Math.min(ay, by);
  const y1 = Math.max(ay, by);
  const out: number[] = [];
  tracks.forEach((track, row) => {
    for (const c of track.clips) {
      const b = clipBox(v, d, row, c.start, c.end);
      if (b.x0 <= x1 && x0 < b.x1 && b.y0 <= y1 && y0 < b.y1) out.push(c.id);
    }
  });
  return out;
}

/** On the same track, the end of the clip just before clip (0 if none) and the start of the clip just after (Infinity if none). */
export function neighbours(track: TrackView, clip: ClipView): { floor: number; ceiling: number } {
  let floor = 0;
  let ceiling = Infinity;
  for (const c of track.clips) {
    if (c.id === clip.id) continue;
    if (c.end <= clip.start) floor = Math.max(floor, c.end);
    if (c.start >= clip.end) ceiling = Math.min(ceiling, c.start);
  }
  return { floor, ceiling };
}

const sameMove = (a: Extract<ClipDrag, { kind: "move" }>, b: Omit<typeof a, "kind" | "press" | "clip" | "track" | "group">) =>
  a.ticks === b.ticks && a.rows === b.rows && a.copy === b.copy && a.ok === b.ok;

/** Moved while pressed. Returns a new object if the look changed, the same one if not. */
export function dragClipTo(d: ClipDrag, i: DragInput, x: number, y: number, mods: DragMods): ClipDrag {
  let press = d.press;
  if (!press.moved) {
    if (Math.hypot(x - press.x, y - press.y) < i.stillPx) return d;
    press = { ...press, moved: true };
  }
  const dx = (x - press.x) / i.view.pxPerTick;
  const snap = (tick: number) => (i.step ? (i.snap ? i.snap(tick) : snapTick(tick, i.step)) : Math.round(tick));
  const c = d.clip;
  if (d.kind === "repeat") {
    // Whole copies only: the nearest whole number of block lengths, stopping before a clip in the way.
    const room = d.room ?? repeatRoom(i.tracks, d.group);
    const count = Math.min(room, Math.max(0, Math.round(dx / repeatBlock(d.group).length) || 0));
    if (press === d.press && count === d.count && room === d.room) return d;
    return { ...d, press, count, room };
  }
  if (d.kind === "move") {
    // The grabbed clip snaps to the grid; the others follow with the same gaps. The front clip stops at the song start.
    const earliest = Math.min(...d.group.map((g) => g.clip.start));
    const ticks = Math.max(snap(c.start + dx) - c.start, -earliest) || 0;
    const from = rowIn(i.tracks, d.track);
    if (from < 0) return d;
    const toRow = Math.min(i.tracks.length - 1, Math.max(0, from + blockAt(i.dims, y) - blockAt(i.dims, press.y)));
    const copy = mods.alt;
    const song = songRows(i.all, i.tracks, d.group, toRow - from);
    const next = {
      ticks,
      rows: toRow - from,
      copy,
      ok: song !== null && groupPlaceable(i.all, d.group, ticks, song, copy),
    };
    if (press === d.press && sameMove(d, next)) return d;
    return { ...d, press, ...next };
  }
  const track = i.tracks[rowIn(i.tracks, d.track)];
  if (!track) return d;
  const { floor, ceiling } = neighbours(track, c);
  // When snapping, do not make it shorter than one grid step (or the original length, if that was shorter).
  const shortest = i.step ? Math.min(i.step, c.end - c.start) : 1;
  let start = c.start;
  let end = c.end;
  if (d.edge === "start") start = Math.min(Math.max(snap(c.start + dx), floor), c.end - shortest);
  else end = Math.max(Math.min(snap(c.end + dx), ceiling), c.start + shortest);
  if (press === d.press && start === d.start && end === d.end) return d;
  return { ...d, press, start, end };
}

/**
 * The intent to send on release. null for a plain press, a place where it cannot go, or no change.
 * shown: the tracks that have rows; all: every track of the song (as in DragInput).
 */
export function clipDragCommand(d: ClipDrag, shown: readonly TrackView[], all: readonly TrackView[]): Command | null {
  if (!d.press.moved) return null;
  if (d.kind === "repeat") return d.count > 0 ? { type: "repeatClips", clips: d.group.map((g) => g.clip.id), count: d.count } : null;
  if (d.kind === "move") {
    const tracks = songRows(all, shown, d.group, d.rows);
    if (!d.ok || tracks === null || (d.ticks === 0 && tracks === 0 && !d.copy)) return null;
    return { type: "moveClips", clips: d.group.map((g) => g.clip.id), ticks: d.ticks, tracks, copy: d.copy };
  }
  const ticks = d.edge === "start" ? d.start - d.clip.start : d.end - d.clip.end;
  return ticks === 0 ? null : { type: "trimClip", clip: d.clip.id, edge: d.edge, ticks };
}

/** The cursor shape (an OS shape; spec 3). */
export type ArrangeCursor = "default" | "move" | "copy" | "ew-resize" | "not-allowed";

export function hoverCursor(hit: ClipHit | null, alt: boolean): ArrangeCursor {
  if (!hit) return "default";
  if (hit.repeat) return "copy";
  if (hit.edge) return "ew-resize";
  return alt ? "copy" : "move";
}

export function clipDragCursor(d: ClipDrag): ArrangeCursor {
  if (d.kind === "trim") return "ew-resize";
  if (d.kind === "repeat") return d.press.moved && d.room === 0 ? "not-allowed" : "copy";
  if (d.press.moved && !d.ok) return "not-allowed";
  return d.copy ? "copy" : "move";
}

/** 「+1」 (bars). If moved without snapping and it lands mid-bar, 「+1.25」 (up to 3 decimals). */
export function barsDeltaText(ticks: number, perBar: number): string {
  const bars = ticks / perBar;
  if (Number.isInteger(bars)) return signed(bars);
  return `${bars < 0 ? "−" : "+"}${Number(Math.abs(bars).toFixed(3))}`;
}

/** 「2.2.0000」: the clip length as bar . beat . tick (all from 0). */
export function clipLengthText(ticks: number, meter: Meter): string {
  const perBar = ticksPerBar(meter);
  const perBeat = ticksPerBeat(meter);
  const t = Math.max(0, Math.round(ticks));
  const bars = Math.floor(t / perBar);
  const beats = Math.floor((t % perBar) / perBeat);
  return `${bars}.${beats}.${tickText(t % perBeat)}`;
}

/** The text for the reading in place and the status line. null when not shown. The length counts by the time signature at the clip start. */
export function clipDragReading(d: ClipDrag, bars: Bars): string | null {
  if (!d.press.moved) return null;
  if (d.kind === "repeat") return d.count > 0 ? t("arrange.readRepeat", { count: d.count }) : null;
  const map = barsMap(bars);
  if (d.kind === "trim") return t("arrange.readTrim", { length: clipLengthText(d.end - d.start, map.meterAt(d.start)) });
  const position = positionText(d.clip.start + d.ticks, map);
  if (d.copy) return t("arrange.readCopy", { position });
  const bars1 = barFloat(map, d.clip.start + d.ticks) - barFloat(map, d.clip.start);
  return t("arrange.readMove", { position, delta: barsDeltaText(bars1, 1) });
}
