// The guide line for singing (round 14 R9): while the song plays or records, the pitch of what comes into the vocal track,
// drawn in the note area where it was sung (the telemetry's `pitch` and `pitchAgoMs`, placed against the song as it was
// heard then). Rust reads the pitch on its analysis thread (the tuner's); the screen only keeps the points of this pass and
// draws them on the pianoRollLive canvas, so no region is added. Pure functions that do not know the DOM.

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

/** The box (CSS px of the note area) the points in view take: from the first one in view to the right edge, their rows. */
export function trailBox(trail: PitchTrail, g: RollGeom): { left: number; top: number; width: number; height: number } | null {
  if (g.drum) return null;
  let first = Infinity;
  let low = Infinity;
  let high = -Infinity;
  for (let i = 0; i < trail.ticks.length; i++) {
    const x = tickToX(g, trail.ticks[i]!);
    if (x < -1 || x > g.width) continue;
    first = Math.min(first, x);
    low = Math.min(low, trail.notes[i]!);
    high = Math.max(high, trail.notes[i]!);
  }
  if (!Number.isFinite(first)) return null;
  const top = Math.max(0, (g.topKey - high - 0.5) * g.rowH);
  const bottom = Math.min(g.height, (g.topKey - low + 1.5) * g.rowH);
  if (!(bottom > top)) return null;
  const left = Math.max(0, Math.floor(first) - 1);
  return { left, top, width: Math.max(1, g.width - left), height: bottom - top };
}

/** What `paintTrail` needs: the box the canvas stands in (CSS px of the note area), and the line's color and thickness (device px). */
export interface TrailPicture {
  g: RollGeom;
  trail: PitchTrail;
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
  for (let i = 0; i < trail.ticks.length; i++) {
    const x = Math.round(X(trail.ticks[i]!));
    const y = Math.round(Y(trail.notes[i]!) - t / 2);
    if (!joined(trail, i)) {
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
