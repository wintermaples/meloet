// The guide line for singing (round 14 R9): while the song plays or records, the pitch of what comes into the vocal track,
// drawn in the note area where it was sung (the telemetry's `pitch` and `pitchAgoMs`, placed against the song as it was
// heard then). Rust reads the pitch on its analysis thread (the tuner's); the screen only keeps the points of this pass. The
// newest points, those in the newest one's column of the note area, are drawn on the small pianoRollLive canvas with each
// reading; the points before are drawn on the pianoRoll canvas, again only when a point starts a new column (or the view
// changes). So no region is added, and what changes with a reading stays a small box (docs/architecture.md 7, "WebKit that
// paints on the CPU"). Pure functions that do not know the DOM.

import type { Telemetry } from "../../bridge";
import type { Batch } from "../../gl/batch";
import { rgb } from "../../gl/color";
import { HAIR, type Box } from "../../gl/paint";
import type { ColorName } from "../../design/tokens";
import { tickToX, type RollGeom } from "./geom";

/** A new reading comes about every 50 ms; the same reading in the next telemetry message is this close to itself. */
const SAME_READING_US = 20_000;
/** Points further apart than this in time are not joined (no voice between them). */
export const TRAIL_GAP_US = 150_000;
/** At most this many points are kept (about 15 minutes); the oldest go first. */
export const TRAIL_MOST = 18_000;

/** The points of this pass, in the order they came. */
export interface PitchTrail {
  /** Song ticks. */
  ticks: number[];
  /** MIDI notes with their fraction. */
  notes: number[];
  /** When each was sung (Rust's clock, µs). */
  heard: number[];
}

export function emptyTrail(): PitchTrail {
  return { ticks: [], notes: [], heard: [] };
}

/** The reading the telemetry carries for the guide line, placed where it was sung; null when it has none. */
export function trailReading(tel: Telemetry | null): { heard: number; tick: number; note: number } | null {
  const pos = tel?.position;
  if (!tel || !pos || !(pos.ticksPerUs > 0)) return null;
  const mic = tel.mics.find((m) => m.pitch !== null && m.pitchAgoMs !== undefined);
  if (!mic?.pitch || mic.pitchAgoMs === undefined) return null;
  const agoUs = mic.pitchAgoMs * 1000;
  return { heard: tel.sentUs - agoUs, tick: pos.tick - agoUs * pos.ticksPerUs, note: mic.pitch.note + mic.pitch.cents / 100 };
}

/** Adds the telemetry's reading when it is a new one. Returns whether the trail changed. */
export function addToTrail(trail: PitchTrail, tel: Telemetry | null): boolean {
  const r = trailReading(tel);
  const last = trail.heard.length > 0 ? trail.heard[trail.heard.length - 1]! : -Infinity;
  if (!r || r.heard < last + SAME_READING_US) return false;
  trail.ticks.push(r.tick);
  trail.notes.push(r.note);
  trail.heard.push(r.heard);
  if (trail.ticks.length > TRAIL_MOST) {
    const extra = trail.ticks.length - TRAIL_MOST;
    trail.ticks.splice(0, extra);
    trail.notes.splice(0, extra);
    trail.heard.splice(0, extra);
  }
  return true;
}

/** Whether points i − 1 and i are joined: close in time, and the song went on between them (not a jump or a loop). */
const joined = (trail: PitchTrail, i: number) =>
  i > 0 && trail.heard[i]! - trail.heard[i - 1]! <= TRAIL_GAP_US && trail.ticks[i]! >= trail.ticks[i - 1]!;

/** The live canvas draws the points in a column of the note area this wide (CSS px), from its left edge. */
export const LIVE_SPAN = 320;
/** The live canvas reaches this far into the next column, for the line's thickness at a column's right edge. */
const LIVE_ROOM = 4;

const columnOf = (g: RollGeom, tick: number) => Math.floor(tickToX(g, tick) / LIVE_SPAN);

/**
 * The first point the live canvas draws: the newest points back to the last one that lies in another column than the
 * newest. The trail's length when there is none (no points, or drums).
 */
export function freshFrom(trail: PitchTrail, g: RollGeom): number {
  const n = trail.ticks.length;
  if (n === 0 || g.drum) return n;
  const column = columnOf(g, trail.ticks[n - 1]!);
  let i = n - 1;
  while (i > 0 && columnOf(g, trail.ticks[i - 1]!) === column) i--;
  return i;
}

/**
 * What the pianoRoll canvas's part of the line depends on besides the view: when the first point of the live canvas was
 * sung; -1 while the live canvas draws every point.
 */
export function settledKey(trail: PitchTrail, g: RollGeom): number {
  const i = freshFrom(trail, g);
  return i > 0 && i < trail.heard.length ? trail.heard[i]! : -1;
}

/**
 * The box (CSS px of the note area) of the live canvas: the newest point's column, over the rows of the points in it. Its
 * left and top are on device pixels, so the line lands on the same pixels as on the pianoRoll canvas.
 */
export function trailBox(trail: PitchTrail, g: RollGeom, dpr: number): { left: number; top: number; width: number; height: number } | null {
  const n = trail.ticks.length;
  const from = freshFrom(trail, g);
  if (from >= n) return null;
  let low = Infinity;
  let high = -Infinity;
  for (let i = from; i < n; i++) {
    low = Math.min(low, trail.notes[i]!);
    high = Math.max(high, trail.notes[i]!);
  }
  const column = columnOf(g, trail.ticks[n - 1]!);
  const left = Math.max(0, Math.floor(column * LIVE_SPAN * dpr) / dpr);
  const right = Math.min(g.width, (column + 1) * LIVE_SPAN + LIVE_ROOM);
  const top = Math.max(0, Math.floor((g.topKey - high - 0.5) * g.rowH * dpr) / dpr);
  const bottom = Math.min(g.height, (g.topKey - low + 1.5) * g.rowH);
  if (!(right > left && bottom > top)) return null;
  return { left, top, width: right - left, height: bottom - top };
}

/** What `paintTrail` needs: the box the canvas stands in (CSS px of the note area), and the line's color and thickness (device px). */
export interface TrailPicture {
  g: RollGeom;
  trail: PitchTrail;
  /**
   * The points of one canvas, by `freshFrom`: "settled" those before the first fresh point and the step into it (the
   * pianoRoll canvas), "fresh" the rest (the live canvas). Every point when left out.
   */
  part?: "settled" | "fresh";
  left: number;
  top: number;
  color: ColorName;
  thick: number;
}

/** The trail as a line through its points, a rectangle per step, as the voice's line (voicePaint.ts). */
export function paintTrail(out: Batch, box: Box, p: TrailPicture, dpr: number): void {
  const { g, trail } = p;
  const c = rgb(p.color);
  const t = Math.max(HAIR, p.thick);
  const X = (tick: number) => box.x0 + (tickToX(g, tick) - p.left) * dpr;
  const Y = (note: number) => box.y0 + ((g.topKey - note) * g.rowH + g.rowH / 2 - p.top) * dpr;
  const n = trail.ticks.length;
  const fresh = p.part ? freshFrom(trail, g) : 0;
  const from = p.part === "fresh" ? fresh : 0;
  const to = p.part !== "settled" ? n : fresh > 0 && fresh < n && joined(trail, fresh) ? fresh + 1 : fresh;
  for (let i = from; i < to; i++) {
    const x = Math.round(X(trail.ticks[i]!));
    const y = Math.round(Y(trail.notes[i]!) - t / 2);
    if (i === from || !joined(trail, i)) {
      out.rect(x, y, x + t, y + t, c);
      continue;
    }
    const px = Math.round(X(trail.ticks[i - 1]!));
    const py = Math.round(Y(trail.notes[i - 1]!) - t / 2);
    if (x < box.x0 - t && px < box.x0 - t) continue;
    // At the first height up to the middle, then up or down, then on at the second.
    const mid = Math.round((px + x) / 2);
    out.rect(px, py, Math.max(px + t, mid), py + t, c);
    out.rect(mid, Math.min(py, y), mid + t, Math.max(py, y) + t, c);
    out.rect(mid, y, Math.max(mid + t, x + t), y + t, c);
  }
}
