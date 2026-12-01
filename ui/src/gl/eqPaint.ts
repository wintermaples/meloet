// Round 14 M5: the drawn EQ as rectangles (docs/architecture.md 27-17). No WebGL and no DOM here.
//
// On the meter's ground: the sound that comes out of the EQ (the telemetry's `eqSpectrum`) as a filled shape in gray.5 with a
// line of track.2 on its top, the lines at 50 Hz … 10 kHz and at ±12 dB, the 0 dB line, the EQ's line in the accent, and
// a point for each band in use (the chosen one in gray.10). While a band is dragged, the line and the point as the song has
// them are under the moving ones in gray.7.

import type { Batch } from "./batch";
import { rgb } from "./color";
import type { ColorName } from "../design/tokens";
import { space } from "../design/tokens";
import { EQ_SPECTRUM_BANDS, EQ_SPECTRUM_HIGHEST_HZ, EQ_SPECTRUM_LOWEST_HZ, EQ_BANDS } from "../bridge/generated/r14m5";
import { EQ_AXIS, bandAt, eqDb, inUse, xOf, yOf } from "../components/params/eq";
import { HAIR, type Box } from "./paint";

/** What the drawn EQ shows, besides the sound. */
export interface EqPicture {
  /** The values the line is drawn of: the song's, with a dragged band where it is dragged to. */
  values: readonly number[];
  /** While a band is dragged: the song's values. */
  before: readonly number[] | null;
  /** The chosen band (its point in gray.10), or null. */
  chosen: number | null;
  /** The engine's rate, for the line near the top of the range. */
  rate: number;
}

export const EQ_COLORS = {
  ground: "color.meter.ground",
  sound: "color.gray.5",
  soundTop: "color.track.2",
  grid: "color.line.grid",
  zero: "color.line.thin",
  line: "color.accent",
  before: "color.gray.7",
  point: "color.accent",
  chosen: "color.gray.10",
} as const satisfies Record<string, ColorName>;

/** The line's thickness, CSS px (line.mark). */
const LINE_PX = 2;

/** The dB of the line at each device column of a box `width` wide, for `values` at `rate`; the last one kept. */
class LineCache {
  private values: readonly number[] | null = null;
  private width = -1;
  private rate = 0;
  private db = new Float64Array(0);

  of(values: readonly number[], width: number, rate: number): Float64Array {
    if (values !== this.values || width !== this.width || rate !== this.rate) {
      this.values = values;
      this.width = width;
      this.rate = rate;
      this.db = new Float64Array(Math.max(0, width));
      for (let c = 0; c < width; c++) {
        const freq = EQ_SPECTRUM_LOWEST_HZ * (EQ_SPECTRUM_HIGHEST_HZ / EQ_SPECTRUM_LOWEST_HZ) ** ((c + 0.5) / width);
        this.db[c] = eqDb(values, freq, rate);
      }
    }
    return this.db;
  }
}

const nowLine = new LineCache();
const beforeLine = new LineCache();

/** The sound's level at column `c` of `width`, 0..1, between the middles of its bands. */
function soundAt(bands: Uint8Array, c: number, width: number): number {
  const pos = ((c + 0.5) / width) * EQ_SPECTRUM_BANDS - 0.5;
  const i = Math.max(0, Math.min(EQ_SPECTRUM_BANDS - 1, Math.floor(pos)));
  const j = Math.min(EQ_SPECTRUM_BANDS - 1, i + 1);
  const f = Math.max(0, Math.min(1, pos - i));
  return ((bands[i] ?? 0) * (1 - f) + (bands[j] ?? 0) * f) / 255;
}

function paintSound(out: Batch, box: Box, bands: Uint8Array): void {
  const { x0, y0, x1, y1 } = box;
  const width = x1 - x0;
  const height = y1 - y0;
  const fill = rgb(EQ_COLORS.sound);
  const top = rgb(EQ_COLORS.soundTop);
  let runFrom = 0;
  let runTop = -1;
  const flush = (to: number) => {
    if (runTop < 0 || runTop >= y1) return;
    out.rect(x0 + runFrom, runTop + HAIR, x0 + to, y1, fill);
    out.rect(x0 + runFrom, runTop, x0 + to, runTop + HAIR, top);
  };
  for (let c = 0; c < width; c++) {
    const level = soundAt(bands, c, width);
    const t = level <= 0 ? y1 : Math.max(y0, y1 - Math.round(level * height));
    if (t !== runTop) {
      flush(c);
      runFrom = c;
      runTop = t;
    }
  }
  flush(width);
}

function paintGrid(out: Batch, box: Box): void {
  const { x0, y0, x1, y1 } = box;
  const width = x1 - x0;
  const height = y1 - y0;
  const grid = rgb(EQ_COLORS.grid);
  for (const freq of EQ_AXIS) {
    const x = x0 + Math.round(xOf(freq, width));
    out.rect(x, y0, x + HAIR, y1, grid);
  }
  for (const db of [12, -12]) {
    const y = y0 + Math.round(yOf(db, height));
    out.rect(x0, y, x1, y + HAIR, grid);
  }
  const zero = y0 + Math.round(yOf(0, height));
  out.rect(x0, zero, x1, zero + HAIR, rgb(EQ_COLORS.zero));
}

function paintLine(out: Batch, box: Box, db: Float64Array, thick: number, color: ColorName): void {
  const { x0, y0, y1 } = box;
  const height = y1 - y0;
  const c = rgb(color);
  const half = thick / 2;
  let last = NaN;
  for (let i = 0; i < db.length; i++) {
    const y = Math.max(y0 - thick, Math.min(y1 + thick, y0 + yOf(db[i]!, height)));
    const from = Number.isNaN(last) ? y : last;
    out.rect(x0 + i, Math.min(from, y) - half, x0 + i + 1, Math.max(from, y) + half, c);
    last = y;
  }
}

/** A round point of `diameter` device px around (cx, cy), in rows. */
function paintPoint(out: Batch, cx: number, cy: number, diameter: number, color: ColorName): void {
  const c = rgb(color);
  const r = diameter / 2;
  const top = Math.round(cy - r);
  for (let row = 0; row < diameter; row++) {
    const dy = row + 0.5 - r;
    const half = Math.sqrt(Math.max(0, r * r - dy * dy));
    out.rect(Math.round(cx - half), top + row, Math.round(cx + half), top + row + 1, c);
  }
}

/** A size of the spec at the app's scale, in device px (spec 1: multiply, round, .5 goes up). */
function scaled(pair: readonly [number, number], scale: number, dpr: number): number {
  return Math.max(1, Math.round((scale === 125 ? pair[1] : pair[0]) * dpr));
}

export function paintEq(out: Batch, box: Box, pic: EqPicture, sound: Uint8Array | null, dpr: number, scale: number): void {
  const { x0, y0, x1, y1 } = box;
  const width = x1 - x0;
  const height = y1 - y0;
  out.rect(x0, y0, x1, y1, rgb(EQ_COLORS.ground));
  if (width <= 0 || height <= 0) return;
  if (sound) paintSound(out, box, sound);
  paintGrid(out, box);
  const thick = Math.max(1, Math.round(LINE_PX * dpr));
  if (pic.before) paintLine(out, box, beforeLine.of(pic.before, width, pic.rate), thick, EQ_COLORS.before);
  paintLine(out, box, nowLine.of(pic.values, width, pic.rate), thick, EQ_COLORS.line);
  const point = scaled(space["space.2"], scale, dpr);
  const chosen = scaled(space["space.3"], scale, dpr);
  const place = (values: readonly number[], band: number) => {
    const p = bandAt(values, band);
    return [x0 + xOf(p.freq, width), y0 + yOf(p.gain, height)] as const;
  };
  if (pic.before && pic.chosen !== null && inUse(pic.before, pic.chosen)) {
    const [x, y] = place(pic.before, pic.chosen);
    paintPoint(out, x, y, chosen, EQ_COLORS.before);
  }
  for (let b = 0; b < EQ_BANDS; b++) {
    if (b === pic.chosen || !inUse(pic.values, b)) continue;
    const [x, y] = place(pic.values, b);
    paintPoint(out, x, y, point, EQ_COLORS.point);
  }
  if (pic.chosen !== null && inUse(pic.values, pic.chosen)) {
    const [x, y] = place(pic.values, pic.chosen);
    paintPoint(out, x, y, chosen, EQ_COLORS.chosen);
  }
}
