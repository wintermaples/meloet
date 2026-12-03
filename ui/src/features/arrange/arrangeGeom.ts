// Shape math for the arrange (clip pictures, take tags, paging, the overview). Pure functions that do not know the DOM.
// Positions are CSS px. x is "px from the song start − horizontal scroll". y is px from the top of the track rows.

import type { ClipView, LiveNote, TrackView } from "../../bridge";
import type { ColorName } from "../../design/tokens";
import type { GlRect } from "../../gl/slot";
import { clipBox, tickToX, trackColor, trackRowAt, type Box, type LaneDims, type View } from "../../geom/lanes";

/** A note in a clip picture. start is the tick in the song. */
export interface NoteShape {
  start: number;
  length: number;
  key: number;
}

export interface ClipColors {
  frame: ColorName;
  top: ColorName;
  note: ColorName;
}

export const CLIP_PLAIN = (track: ColorName): ClipColors => ({
  frame: "color.gray.6",
  top: track,
  note: "color.gray.8",
});
export const CLIP_SELECTED: ClipColors = {
  frame: "color.accent.ink",
  top: "color.accent.ink",
  note: "color.gray.8",
};
export const CLIP_RECORDING: ClipColors = {
  frame: "color.rec",
  top: "color.rec",
  note: "color.rec",
};

/** A clip on a muted track (spec 2 "Muted track"): only the inner lines are gray.7. The name and the color strip stay. */
export function clipColorsFor(colors: ClipColors, muted: boolean): ClipColors {
  return muted ? { ...colors, note: "color.gray.7" } : colors;
}

/** The key range (lowest and highest key). null without notes. */
export function keyRange(notes: Iterable<NoteShape>): { low: number; high: number } | null {
  let low = Infinity;
  let high = -Infinity;
  for (const n of notes) {
    low = Math.min(low, n.key);
    high = Math.max(high, n.key);
  }
  return low <= high ? { low, high } : null;
}

export interface ClipPaintOptions {
  /** Do not draw the left border (the rest of a recording clip whose first part was drawn already) */
  openLeft?: boolean;
  /** Do not draw the right border (another face draws the rest) */
  openRight?: boolean;
  /** The key range of the notes. Taken from `notes` if missing */
  range?: { low: number; high: number } | null;
  /** Cut the notes at this tick (held keys) */
  until?: number;
  /** Face color. gray.4 if missing (gray.2 for an audio clip whose sound file is not found) */
  ground?: ColorName;
}

/**
 * One clip rectangle: border, top edge, face, and a small picture of the notes (under the name line, the key range filling the height).
 * Nothing outside the visible width is drawn.
 */
export function paintClip(
  out: GlRect[],
  v: View,
  d: LaneDims,
  box: Box,
  colors: ClipColors,
  notes: readonly NoteShape[],
  o: ClipPaintOptions = {},
): void {
  const { y0, y1 } = box;
  const x0 = Math.max(box.x0, -d.hair);
  const x1 = Math.min(box.x1, v.width + d.hair);
  if (x1 <= x0 || y1 <= y0) return;
  const left = o.openLeft || box.x0 < x0 ? 0 : d.hair;
  const right = o.openRight || box.x1 > x1 ? 0 : d.hair;
  out.push({ x: x0, y: y0, w: x1 - x0, h: y1 - y0, color: colors.frame });
  out.push({ x: x0, y: y0, w: x1 - x0, h: d.mark, color: colors.top });
  out.push({
    x: x0 + left,
    y: y0 + d.mark,
    w: x1 - x0 - left - right,
    h: y1 - y0 - d.mark - d.hair,
    color: o.ground ?? "color.gray.4",
  });

  const range = o.range === undefined ? keyRange(notes) : o.range;
  if (!range) return;
  const top = y0 + d.mark + d.nameH + d.pad;
  const bottom = y1 - d.hair - d.pad - d.noteH;
  if (bottom < top) return;
  const span = range.high - range.low;
  const inL = box.x0 + (o.openLeft ? 0 : d.hair);
  const inR = box.x1 - (o.openRight ? 0 : d.hair);
  for (const n of notes) {
    const end = o.until === undefined ? n.start + n.length : Math.min(n.start + n.length, o.until);
    const nx0 = Math.max(tickToX(v, n.start), inL, x0);
    const nx1 = Math.min(Math.max(tickToX(v, end), tickToX(v, n.start) + d.hair), inR, x1);
    if (nx1 <= nx0) continue;
    const y = span === 0 ? (top + bottom) / 2 : top + ((range.high - n.key) / span) * (bottom - top);
    out.push({ x: nx0, y, w: nx1 - nx0, h: d.noteH, color: colors.note });
  }
}

/** Border only (spec 2 "Clip", moving: a gray.7 border at the original place). Edges outside the visible width are not drawn. */
export function paintFrame(out: GlRect[], v: View, d: LaneDims, box: Box, color: ColorName): void {
  const { y0, y1 } = box;
  const x0 = Math.max(box.x0, -d.hair);
  const x1 = Math.min(box.x1, v.width + d.hair);
  if (x1 <= x0 || y1 <= y0) return;
  const h = d.hair;
  out.push({ x: x0, y: y0, w: x1 - x0, h, color }, { x: x0, y: y1 - h, w: x1 - x0, h, color });
  if (box.x0 >= x0) out.push({ x: box.x0, y: y0, w: h, h: y1 - y0, color });
  if (box.x1 <= x1) out.push({ x: box.x1 - h, y: y0, w: h, h: y1 - y0, color });
}

/** A clip's place: its row and its ticks. */
export interface ClipPlace {
  row: number;
  start: number;
  end: number;
}

/**
 * The copies a repeat would make: copy k of each clip `k × length` later, a gray.2 face with a gray.7 border, for k = 1..count;
 * then a line.mark accent bar at the right end of `handle` after the last copy (where the handle is held). Nothing outside the visible width.
 */
export function paintRepeats(out: GlRect[], v: View, d: LaneDims, clips: readonly ClipPlace[], length: number, count: number, handle: ClipPlace): void {
  for (let k = 1; k <= count; k++) {
    for (const c of clips) {
      const box = clipBox(v, d, c.row, c.start + k * length, c.end + k * length);
      const x0 = Math.max(box.x0, -d.hair);
      const x1 = Math.min(box.x1, v.width + d.hair);
      if (x1 <= x0) continue;
      out.push({ x: x0, y: box.y0, w: x1 - x0, h: box.y1 - box.y0, color: "color.gray.2" });
      paintFrame(out, v, d, box, "color.gray.7");
    }
  }
  const box = clipBox(v, d, handle.row, handle.start, handle.end + count * length);
  if (box.x1 > 0 && box.x1 - d.mark < v.width) out.push({ x: box.x1 - d.mark, y: box.y0, w: d.mark, h: box.y1 - box.y0, color: "color.accent.ink" });
}

/**
 * Take notes (positions from tick 0 of the take) to positions in the song. Only notes that sound (start inside the clip range [start, end)).
 * Notes trimmed outside are not drawn (paintClip cuts ends that stick out).
 */
export function takeShapes(
  clip: Pick<ClipView, "start" | "end" | "takeOffset">,
  take: {
    starts: ArrayLike<number>;
    lengths: ArrayLike<number>;
    keys: ArrayLike<number>;
  },
): NoteShape[] {
  const at = clip.start + clip.takeOffset;
  const out: NoteShape[] = [];
  for (let i = 0; i < take.starts.length; i++) {
    const start = at + take.starts[i]!;
    const length = take.lengths[i]!;
    if (start >= clip.end || start < clip.start) continue;
    out.push({ start, length, key: take.keys[i]! });
  }
  return out;
}

/** Recording notes to shapes. Held keys (length null) go to `now`. Notes that ended before `from` are dropped. */
export function liveShapes(notes: readonly LiveNote[], now: number, from = -Infinity): NoteShape[] {
  const out: NoteShape[] = [];
  for (const n of notes) {
    const length = n.length ?? Math.max(0, now - n.start);
    if (n.start + length < from) continue;
    out.push({ start: n.start, length, key: n.key });
  }
  return out;
}

/** The tag before the name: none, 「2/3」, or only a square when there is not enough width. */
export type TakeMark = "none" | "tag" | "square";

export function takeMark(clip: Pick<ClipView, "takes">, width: number, minWidth: number): TakeMark {
  if (clip.takes < 2) return "none";
  return width < minWidth ? "square" : "tag";
}

/** The clip at the pressed place (null if none). */
export function clipAt(v: View, d: LaneDims, tracks: readonly TrackView[], x: number, y: number): number | null {
  const row = trackRowAt(d, y);
  const track = tracks[row];
  if (!track) return null;
  for (const c of track.clips) {
    const b = clipBox(v, d, row, c.start, c.end);
    if (x >= b.x0 && x < b.x1 && y >= b.y0 && y < b.y1) return c.id;
  }
  return null;
}

/** The clip lines per track in the overview. Stretched vertically if taller than 40 (size.overview). */
export function overviewRects(
  v: View,
  tracks: readonly TrackView[],
  height: number,
  base: { overviewH: number; lineH: number; gap: number; hair: number },
  recording: { track: number; from: number; now: number } | null,
): GlRect[] {
  const n = tracks.length;
  if (n === 0 || !(height > 0)) return [];
  const stretch = Math.max(1, height / base.overviewH);
  let stride = (base.lineH + base.gap) * stretch;
  let lineH = base.lineH * stretch;
  if (stride * n > height) {
    stride = height / n;
    lineH = Math.max(base.hair, stride - base.gap);
  }
  const top = (height - (stride * n - (stride - lineH))) / 2;
  const out: GlRect[] = [];
  tracks.forEach((track, i) => {
    const y = top + i * stride;
    const line = (start: number, end: number, color: ColorName) => {
      const x0 = Math.max(tickToX(v, start), 0);
      const x1 = Math.min(tickToX(v, end) - base.gap, v.width);
      if (x1 > x0) out.push({ x: x0, y, w: x1 - x0, h: lineH, color });
    };
    for (const c of track.clips) line(c.start, c.end, trackColor(track));
    if (recording && recording.track === track.id && recording.now > recording.from) {
      line(recording.from, recording.now, "color.rec");
    }
  });
  return out;
}

/** The scroll (px) after a horizontal wheel move. Right up to `max` (or up to where it is, if paging already went past). */
export function wheelScroll(scrollX: number, dx: number, max: number): number {
  return Math.max(0, Math.min(scrollX + dx, Math.max(max, scrollX)));
}

/** The right end of horizontal scrolling: until the last thing in the song (`end`, from songEnd) or the play position comes to the middle of the screen. */
export function scrollMax(end: number, position: number, v: Omit<View, "scrollX">): number {
  return Math.max(0, Math.max(end, position) * v.pxPerTick - v.width / 2);
}

// ---- Horizontal zoom in and out, and the "visible range frame" of the overview (spec 3) ----

/** Every how many bars the ruler shows a number (1, 2, 4, 8 …), so that numbers are not closer than minGap px. */
export function labelEvery(barPx: number, minGap: number): number {
  let every = 1;
  while (every * barPx < minGap && every < 1024) every *= 2;
  return every;
}

/** One step of Mod + wheel (WheelEvent px), so that one notch of a normal mouse is one step. */
export const WHEEL_ZOOM_STEP = 50;

/**
 * Mod + wheel to steps. Turning up (deltaY < 0) zooms in (+1). One event moves at most one step.
 * Line or page units (deltaMode 1, 2) are one step per event. Pixel units (fine touchpad moves) are one step each time WHEEL_ZOOM_STEP adds up.
 */
export function wheelZoomSteps(acc: number, deltaY: number, deltaMode: number): { steps: number; acc: number } {
  if (deltaY === 0) return { steps: 0, acc };
  if (deltaMode !== 0) return { steps: deltaY < 0 ? 1 : -1, acc: 0 };
  const next = Math.sign(acc) === Math.sign(deltaY) ? acc + deltaY : deltaY;
  if (Math.abs(next) < WHEEL_ZOOM_STEP) return { steps: 0, acc: next };
  return { steps: next < 0 ? 1 : -1, acc: 0 };
}

/**
 * The "visible range frame" of the overview (1px accent; inset at top and bottom). The range is ticks in the song.
 * Lines align with screen pixels. Edges outside the visible width are not drawn.
 */
export function rangeFrameRects(
  v: View,
  range: { start: number; end: number },
  height: number,
  o: { inset: number; hair: number; dpr: number },
): GlRect[] {
  const snap = (x: number) => Math.round(x * o.dpr) / o.dpr;
  const x0 = snap(tickToX(v, range.start));
  const x1 = snap(tickToX(v, range.end));
  const y0 = o.inset;
  const y1 = height - o.inset;
  const l = Math.max(x0, 0);
  const r = Math.min(x1, v.width);
  if (r <= l || y1 - y0 < 2 * o.hair) return [];
  const color: ColorName = "color.accent.ink";
  const out: GlRect[] = [
    { x: l, y: y0, w: r - l, h: o.hair, color },
    { x: l, y: y1 - o.hair, w: r - l, h: o.hair, color },
  ];
  if (x0 >= 0) out.push({ x: x0, y: y0, w: o.hair, h: y1 - y0, color });
  if (x1 <= v.width) out.push({ x: x1 - o.hair, y: y0, w: o.hair, h: y1 - y0, color });
  return out;
}

/**
 * If the frame [startPx, endPx) (px from the song start) does not fit in the overview, the scrollX after paging. If it fits, unchanged.
 * When the frame is wider than the overview, put its left edge at the overview's left edge. Otherwise, center it.
 */
export function revealRange(startPx: number, endPx: number, scrollX: number, width: number): number {
  if (!(width > 0)) return scrollX;
  if (startPx >= scrollX && endPx <= scrollX + width) return scrollX;
  const span = endPx - startPx;
  return Math.max(0, span >= width ? startPx : startPx - (width - span) / 2);
}
