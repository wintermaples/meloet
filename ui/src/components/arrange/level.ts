// Round 14 R5: the volume line inside a vocal clip (docs/architecture.md 27-16; spec 3 "Rules added in round 14", R5).
// The line is the clip gain line (accent, the scale of the fader) with points: at each place it is the clip's volume plus
// the line's gain there. Between two points the line goes straight in dB (as `meloet_model::level_db_at`); before the first
// and after the last it keeps their values. Pure functions that know neither the DOM nor WebGL.

import type { ClipView, LevelPointView } from "../../bridge";
import { CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB } from "../../bridge/types";
import type { ColorName } from "../../design/tokens";
import type { GlRect } from "../../gl/slot";
import { tickToX, xToTick, type Box, type LaneDims, type View } from "../arrangeGeom";
import { clampGain, gainAtY, gainLineY, waveArea, type WaveArea } from "./audioClipGeom";
import type { AudioDragValue } from "./audioDrag.svelte";

/** The line's gain (dB) at `tick`, from the clip's start. 0 with no points. */
export function levelDbAt(points: readonly LevelPointView[], tick: number): number {
  const first = points[0];
  const last = points[points.length - 1];
  if (!first || !last) return 0;
  if (!(tick > first.tick)) return first.db;
  if (tick >= last.tick) return last.db;
  let lo = 0;
  let hi = points.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (points[mid]!.tick <= tick) lo = mid;
    else hi = mid;
  }
  const a = points[lo]!;
  const b = points[hi]!;
  return a.db + ((b.db - a.db) * (tick - a.tick)) / (b.tick - a.tick);
}

/** The clip's volume and line as drawn now: the values of a drag laid over (its own, or the shift of a group). */
export function shownLevel(clip: ClipView, drag: AudioDragValue | null): { gainDb: number; points: readonly LevelPointView[] } {
  const a = clip.audio!;
  const own = drag?.clip === clip.id ? drag : null;
  const shifted = own === null && drag?.shift?.clips.includes(clip.id) ? clampGain(a.gainDb + drag.shift.byDb) : null;
  return { gainDb: own?.gainDb ?? shifted ?? a.gainDb, points: own?.level ?? a.level };
}

/** Whether the clip draws its line here (it has points, or a drag gives it some): else the plain gain line does. */
export const hasLevel = (clip: ClipView, drag: AudioDragValue | null) => shownLevel(clip, drag).points.length > 0;

/** The y of the line at screen x. */
export function levelLineY(v: View, area: WaveArea, start: number, shown: { gainDb: number; points: readonly LevelPointView[] }, x: number): number {
  return gainLineY(area, clampGain(shown.gainDb + levelDbAt(shown.points, xToTick(v, x) - start)));
}

/** A point of the line where it is drawn. `square`: it has its square (a point too near the square before it does not). */
export interface LevelMark {
  index: number;
  tick: number;
  db: number;
  x: number;
  y: number;
  square: boolean;
}

/** The points of the line in view; `room`: the least distance between two squares. */
export function levelMarks(v: View, area: WaveArea, clip: ClipView, drag: AudioDragValue | null, room: number): LevelMark[] {
  const shown = shownLevel(clip, drag);
  const out: LevelMark[] = [];
  let lastSquare = -Infinity;
  shown.points.forEach((p, index) => {
    const x = tickToX(v, clip.start + p.tick);
    if (x < -room || x > v.width + room) return;
    const square = x - lastSquare >= room;
    if (square) lastSquare = x;
    out.push({ index, tick: p.tick, db: p.db, x, y: gainLineY(area, clampGain(shown.gainDb + p.db)), square });
  });
  return out;
}

/** A line of hair rects that follows `y(x)` from `x0` to `x1`, one step every hair. */
function curveRects(out: GlRect[], x0: number, x1: number, y: (x: number) => number, hair: number, color: ColorName): void {
  if (x1 <= x0) return;
  const at = (x: number) => Math.round(y(x) / hair) * hair;
  let runX = x0;
  let runY = at(x0);
  for (let x = x0 + hair; x < x1; x += hair) {
    const yy = at(x);
    if (yy === runY) continue;
    out.push({ x: runX, y: runY, w: x - runX, h: hair, color });
    out.push({ x, y: Math.min(runY, yy), w: hair, h: Math.abs(yy - runY) + hair, color });
    runX = x;
    runY = yy;
  }
  out.push({ x: runX, y: runY, w: x1 - runX, h: hair, color });
}

/**
 * The line of a chosen clip that has points (accent ink, as the gain line) and the squares of its points (`size`, gray.10).
 * While it is dragged, the line as it was is drawn under it in gray.7, with gray.7 frames where its points were.
 */
export function levelRects(out: GlRect[], v: View, d: LaneDims, box: Box, clip: ClipView, drag: AudioDragValue | null, size: number): void {
  if (!clip.audio || clip.audio.state === "missing" || !hasLevel(clip, drag)) return;
  const area = waveArea(d, box);
  const x0 = Math.max(area.x0, 0);
  const x1 = Math.min(area.x1, v.width);
  const room = 2 * size;
  const moving = drag !== null && (drag.clip === clip.id || drag.shift?.clips.includes(clip.id) === true);
  if (moving) {
    const before = shownLevel(clip, null);
    if (before.points.length > 0) {
      curveRects(out, x0, x1, (x) => levelLineY(v, area, clip.start, before, x), d.hair, "color.gray.7");
      for (const m of levelMarks(v, area, clip, null, room)) if (m.square) frame(out, m.x, m.y, size, d.hair, "color.gray.7");
    }
  }
  const shown = shownLevel(clip, drag);
  curveRects(out, x0, x1, (x) => levelLineY(v, area, clip.start, shown, x), d.hair, "color.accent.ink");
  for (const m of levelMarks(v, area, clip, drag, room)) {
    if (m.square) out.push({ x: m.x - size / 2, y: m.y - size / 2, w: size, h: size, color: "color.gray.10" });
  }
}

/** A frame of hair lines, `size` wide, around (x, y). */
function frame(out: GlRect[], x: number, y: number, size: number, hair: number, color: ColorName): void {
  const x0 = x - size / 2;
  const y0 = y - size / 2;
  out.push(
    { x: x0, y: y0, w: size, h: hair, color },
    { x: x0, y: y0 + size - hair, w: size, h: hair, color },
    { x: x0, y: y0, w: hair, h: size, color },
    { x: x0 + size - hair, y: y0, w: hair, h: size, color },
  );
}

/** The point (with its square) under (x, y), up to `grab` px around it: the nearest one's index, or -1. */
export function levelPointAt(marks: readonly LevelMark[], x: number, y: number, grab: number): number {
  let best = -1;
  let bestD = Infinity;
  for (const m of marks) {
    if (!m.square) continue;
    const dx = Math.abs(m.x - x);
    const dy = Math.abs(m.y - y);
    if (dx <= grab && dy <= grab && dx + dy < bestD) {
      best = m.index;
      bestD = dx + dy;
    }
  }
  return best;
}

/** Whether (x, y) is on the line of the clip, up to `grab` px above or below it, inside the clip. */
export function onLevelLine(v: View, area: WaveArea, clip: ClipView, drag: AudioDragValue | null, x: number, y: number, grab: number): boolean {
  if (x < area.x0 || x >= area.x1) return false;
  return Math.abs(levelLineY(v, area, clip.start, shownLevel(clip, drag), x) - y) <= grab;
}

/**
 * The line with point `index` dragged to `tick` (from the clip's start) and to the height `y`: the tick stays between the
 * points beside it (a tick apart) and inside the clip; the point's gain is what the height reads less the clip's volume,
 * in steps of 0.1 dB, inside the range of the clip volume. As `meloet_model::move_level_point`.
 */
export function movedLine(
  points: readonly LevelPointView[],
  index: number,
  tick: number,
  y: number,
  area: WaveArea,
  gainDb: number,
  length: number,
): LevelPointView[] {
  const low = index > 0 ? points[index - 1]!.tick + 1 : 0;
  const high = index + 1 < points.length ? points[index + 1]!.tick - 1 : length;
  const t = Math.min(Math.max(low, Math.round(tick)), Math.max(low, high));
  const db = Math.round(Math.min(CLIP_GAIN_MAX_DB, Math.max(CLIP_GAIN_MIN_DB, gainAtY(area, y) - gainDb)) * 10) / 10;
  return points.map((p, i) => (i === index ? { tick: t, db } : p));
}

/** The point a press on the line puts at screen x: on the line as it is there (a clip with no points has it at 0 dB). */
export function pointOnLine(v: View, clip: ClipView, x: number): LevelPointView {
  const length = clip.end - clip.start;
  const tick = Math.min(length, Math.max(0, Math.round(xToTick(v, x) - clip.start)));
  const db = Math.round(levelDbAt(clip.audio?.level ?? [], tick) * 100) / 100;
  return { tick, db };
}
