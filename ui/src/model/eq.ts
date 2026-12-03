// The drawn view of the built-in EQ (docs/architecture.md 27-17). Pure functions that do not know the DOM.
// The bands and their rows are `meloet_model::effects::eq4::band`; the line is `meloet_model::effects::eq_curve`, checked against
// the table Rust writes (ui/tests/fixtures/eq-curve-table.json), so what is drawn is what is heard.

import { EFFECT_PARAMS, type EffectParam } from "../bridge/types";
import { EQ_BANDS, EQ_SPECTRUM_HIGHEST_HZ, EQ_SPECTRUM_LOWEST_HZ } from "../bridge/generated/r14m5";
import { t, type TextKey } from "../text";

const TABLE: readonly EffectParam[] = EFFECT_PARAMS.eq4;
const at = (id: string): number => {
  const i = TABLE.findIndex((p) => p.id === id);
  if (i < 0) throw new Error(`the EQ has no row ${id}`);
  return i;
};

/** The rows of one band (`band` 0 is 「低い音」, 3 「高い音」, 4 to 7 bands 5 to 8). */
export interface EqBandRows {
  freq: number;
  gain: number;
  /** The peaks. */
  width: number | null;
  /** Bands 5 to 8: whether the band is in use. */
  on: number | null;
  /** The low and the high band: the cut and its slope. */
  cut: { on: number; slope: number } | null;
}

const shelf = (name: "low" | "high"): EqBandRows => ({
  freq: at(`${name}Freq`),
  gain: at(`${name}Gain`),
  width: null,
  on: null,
  cut: { on: at(`${name}Cut`), slope: at(`${name}Slope`) },
});
const peak = (name: string, on: boolean): EqBandRows => ({
  freq: at(`${name}Freq`),
  gain: at(`${name}Gain`),
  width: at(`${name}Width`),
  on: on ? at(`${name}On`) : null,
  cut: null,
});

/** The bands in the order of their numbers. */
export const EQ_BAND_ROWS: readonly EqBandRows[] = [
  shelf("low"),
  peak("lowMid", false),
  peak("highMid", false),
  shelf("high"),
  peak("band5", true),
  peak("band6", true),
  peak("band7", true),
  peak("band8", true),
];

/** The band a row of the table belongs to; null for none. */
export function bandOfRow(param: number): number | null {
  const i = EQ_BAND_ROWS.findIndex((b) => [b.freq, b.gain, b.width, b.on, b.cut?.on, b.cut?.slope].includes(param));
  return i < 0 ? null : i;
}

/** `v` brought into the range of row `param`, as `ParamSpec::clamp`. */
function clamp(param: number, v: number): number {
  const spec = TABLE[param]!;
  const clamped = Number.isNaN(v) ? spec.default : Math.min(spec.max, Math.max(spec.min, v));
  return spec.shape === "continuous" ? clamped : Math.round(clamped);
}

function value(values: readonly number[], param: number): number {
  return clamp(param, values[param] ?? TABLE[param]!.default);
}

/** Whether `band` changes the sound: bands 5 to 8 only while in use. */
export function inUse(values: readonly number[], band: number): boolean {
  const rows = EQ_BAND_ROWS[band];
  return rows !== undefined && (rows.on === null || value(values, rows.on) >= 0.5);
}

/** Whether the low (0) or the high (3) band cuts in place of its shelf. */
export function cuts(values: readonly number[], band: number): boolean {
  const cut = EQ_BAND_ROWS[band]?.cut;
  return cut !== null && cut !== undefined && value(values, cut.on) >= 0.5;
}

/** The first of bands 5 to 8 not in use; null when all four are. */
export function freeBand(values: readonly number[]): number | null {
  for (let b = 4; b < EQ_BANDS; b++) if (!inUse(values, b)) return b;
  return null;
}

// ---- The line: a port of `eq_curve.rs`. ----

interface Svf {
  g: number;
  k: number;
  m0: number;
  m1: number;
  m2: number;
}

const MOST_OF_RATE = 0.45;
const SLOPES = 4;

function butterworthQ(sections: number, i: number): number {
  return 1 / (2 * Math.cos((Math.PI * (2 * i + 1)) / (4 * Math.max(1, sections))));
}

function peakQ(width: number): number {
  return 1 / (2 * Math.sinh(Math.LN2 * 0.5 * width));
}

type Shape = "lowShelf" | "peak" | "highShelf" | "highPass" | "lowPass";

function svf(shape: Shape, freq: number, gainDb: number, q: number, rate: number): Svf {
  const f = Math.min(freq, MOST_OF_RATE * rate);
  const tan = Math.tan((Math.PI * f) / rate);
  const a = 10 ** (gainDb / 40);
  switch (shape) {
    case "peak": {
      const k = 1 / (q * a);
      return { g: tan, k, m0: 1, m1: k * (a * a - 1), m2: 0 };
    }
    case "lowShelf":
      return { g: tan / Math.sqrt(a), k: Math.SQRT2, m0: 1, m1: Math.SQRT2 * (a - 1), m2: a * a - 1 };
    case "highShelf":
      return { g: tan * Math.sqrt(a), k: Math.SQRT2, m0: a * a, m1: Math.SQRT2 * (1 - a) * a, m2: 1 - a * a };
    case "highPass":
      return { g: tan, k: 1 / q, m0: 1, m1: -1 / q, m2: -1 };
    case "lowPass":
      return { g: tan, k: 1 / q, m0: 0, m1: 0, m2: 1 };
  }
}

/** |H|² at `tan` = tan(π f / rate). */
function power(s: Svf, tan: number): number {
  const w = tan / s.g;
  const dRe = 1 - w * w;
  const dIm = s.k * w;
  const nRe = s.m0 * dRe + s.m2;
  const nIm = s.m0 * dIm + s.m1 * w;
  return (nRe * nRe + nIm * nIm) / (dRe * dRe + dIm * dIm);
}

/** The filters of `band` as its values say; none for a band not in use. */
function bandFilters(values: readonly number[], band: number, rate: number): Svf[] {
  const rows = EQ_BAND_ROWS[band];
  if (!rows || !inUse(values, band)) return [];
  const freq = value(values, rows.freq);
  const gain = value(values, rows.gain);
  if (rows.cut) {
    if (cuts(values, band)) {
      const n = Math.min(SLOPES, Math.max(0, value(values, rows.cut.slope))) + 1;
      const shape = band === 0 ? "highPass" : "lowPass";
      return Array.from({ length: n }, (_, i) => svf(shape, freq, 0, butterworthQ(n, i), rate));
    }
    return [svf(band === 0 ? "lowShelf" : "highShelf", freq, gain, 0, rate)];
  }
  return [svf("peak", freq, gain, peakQ(rows.width === null ? 1 : value(values, rows.width)), rate)];
}

/** What `band` does at `freq` Hz, in dB; 0 for a band not in use. */
export function bandDb(values: readonly number[], band: number, freq: number, rate: number): number {
  const tan = Math.tan((Math.PI * Math.min(freq, 0.4999 * rate)) / rate);
  let p = 1;
  for (const f of bandFilters(values, band, rate)) p *= power(f, tan);
  return 10 * Math.log10(Math.max(p, 1e-30));
}

/** What the whole EQ does at `freq` Hz, in dB. */
export function eqDb(values: readonly number[], freq: number, rate: number): number {
  let db = 0;
  for (let b = 0; b < EQ_BANDS; b++) db += bandDb(values, b, freq, rate);
  return db;
}

// ---- Where things are in the drawn view. ----

/** The line's dB at the top of the view (and its negative at the bottom). */
export const EQ_VIEW_DB = 20;

/** The frequency at `x` of `width`, on the log scale of the view (20 Hz to 20 kHz). */
export function freqAt(x: number, width: number): number {
  const f = width <= 0 ? 0 : Math.min(1, Math.max(0, x / width));
  return EQ_SPECTRUM_LOWEST_HZ * (EQ_SPECTRUM_HIGHEST_HZ / EQ_SPECTRUM_LOWEST_HZ) ** f;
}

export function xOf(freq: number, width: number): number {
  return (Math.log(Math.max(freq, 1e-9) / EQ_SPECTRUM_LOWEST_HZ) / Math.log(EQ_SPECTRUM_HIGHEST_HZ / EQ_SPECTRUM_LOWEST_HZ)) * width;
}

export function yOf(db: number, height: number): number {
  return ((EQ_VIEW_DB - db) / (2 * EQ_VIEW_DB)) * height;
}

export function dbAt(y: number, height: number): number {
  return height <= 0 ? 0 : EQ_VIEW_DB - (y / height) * 2 * EQ_VIEW_DB;
}

/** Where a band is and how wide (what a drag moves); a band that cuts is on the 0 dB line. */
export interface EqBandAt {
  freq: number;
  gain: number;
  width: number;
}

export function bandAt(values: readonly number[], band: number): EqBandAt {
  const rows = EQ_BAND_ROWS[band]!;
  return {
    freq: value(values, rows.freq),
    gain: cuts(values, band) ? 0 : value(values, rows.gain),
    width: rows.width === null ? 1 : value(values, rows.width),
  };
}

/** `values` with `band` moved to `to`, as the song will have them (into range, a cut keeping its gain). */
export function withBand(values: readonly number[], band: number, to: EqBandAt): number[] {
  const rows = EQ_BAND_ROWS[band]!;
  const out = TABLE.map((_, i) => value(values, i));
  out[rows.freq] = clamp(rows.freq, to.freq);
  if (!cuts(values, band)) out[rows.gain] = clamp(rows.gain, to.gain);
  if (rows.width !== null) out[rows.width] = clamp(rows.width, to.width);
  return out;
}

/** The point of a drag at (x, y) of a view `width` × `height`: the frequency in its band's range, the gain to 0.1 dB. */
export function dragTo(band: number, x: number, y: number, width: number, height: number, from: EqBandAt): EqBandAt {
  const rows = EQ_BAND_ROWS[band]!;
  const spec = TABLE[rows.freq]!;
  const freq = Math.min(spec.max, Math.max(spec.min, freqAt(x, width)));
  const gain = Math.round(Math.min(18, Math.max(-18, dbAt(y, height))) * 10) / 10;
  return { freq: Math.round(freq * 10) / 10, gain, width: from.width };
}

/** One press of the wheel on a peak: wider (up) or narrower, by a sixth of an octave's ratio. */
export function wheelWidth(width: number, up: boolean): number {
  const spec = TABLE[EQ_BAND_ROWS[1]!.width!]!;
  const next = up ? width * 1.12 : width / 1.12;
  return Math.round(Math.min(spec.max, Math.max(spec.min, next)) * 100) / 100;
}

/** The band whose point is nearest (x, y) within `reach`, of those in use; null for none. Later bands win a tie. */
export function bandNear(values: readonly number[], x: number, y: number, width: number, height: number, reach: number): number | null {
  let best: number | null = null;
  let bestD = reach * reach;
  for (let b = 0; b < EQ_BANDS; b++) {
    if (!inUse(values, b)) continue;
    const p = bandAt(values, b);
    const dx = xOf(p.freq, width) - x;
    const dy = yOf(p.gain, height) - y;
    const d = dx * dx + dy * dy;
    if (d <= bestD) {
      bestD = d;
      best = b;
    }
  }
  return best;
}

/** 「−4.5 dB」「+3.0 dB」「0.0 dB」, as the rows say a gain. */
function gainText(db: number): string {
  let s = (Math.round(db * 10) / 10).toFixed(1);
  if (/^-0(\.0*)?$/.test(s)) s = s.slice(1);
  if (Number(s) > 0) s = `+${s}`;
  return t("param.value.db", { value: s.replace("-", "−") });
}

/** 「120 Hz」「2.4 kHz」. */
export function freqText(freq: number): string {
  // Rounded first, so the form is the rounded value's: 999.6 is 「1.0 kHz」, 9990 「10 kHz」.
  const hz = Math.round(freq);
  if (hz < 1000) return t("eq.hz", { value: String(hz) });
  const tenths = Math.round(freq / 100);
  return t("eq.khz", { value: tenths < 100 ? (tenths / 10).toFixed(1) : String(Math.round(freq / 1000)) });
}

/** What the view says of the chosen band (「選択：帯域 3 ・ 2.4 kHz ・ −4.5 dB ・ 幅 1.2」). */
export function chosenText(values: readonly number[], band: number, now: EqBandAt = bandAt(values, band)): string {
  const rows = EQ_BAND_ROWS[band]!;
  const n = band + 1;
  const freq = freqText(now.freq);
  if (rows.cut && cuts(values, band)) {
    const step = TABLE[rows.cut.slope]!.steps[value(values, rows.cut.slope)] ?? "";
    const slope = t(`param.eq4.step.${step}` as TextKey);
    return t("eq.selectedCut", { band: n, freq, slope });
  }
  const gain = gainText(now.gain);
  if (rows.width === null) return t("eq.selectedShelf", { band: n, freq, gain });
  const width = (Math.round(now.width * 10) / 10).toFixed(1);
  return t("eq.selected", { band: n, freq, gain, width });
}

/** The marks under the view, Hz. */
export const EQ_AXIS = [50, 100, 500, 1000, 5000, 10000] as const;

export function axisText(freq: number): string {
  return freq >= 1000 ? t("eq.axisK", { value: String(freq / 1000) }) : String(freq);
}

/** The rows the panel lists for the EQ: those of bands 5 to 8 only while in use; null for every row (other effects). */
export function eqRowShown(values: readonly number[], param: number): boolean {
  const band = bandOfRow(param);
  return band === null || inUse(values, band);
}

/** A row that does nothing now: the gain of a band that cuts. (Its slope can be chosen before it cuts.) */
export function eqRowIdle(values: readonly number[], param: number): boolean {
  const band = bandOfRow(param);
  return band !== null && cuts(values, band) && param === EQ_BAND_ROWS[band]!.gain;
}
