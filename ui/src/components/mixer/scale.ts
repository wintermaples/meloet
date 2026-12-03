// Fader / send positions and the scale marks of the mixer (spec 2 "Scale marks of meters and faders"). Pure functions that do not know the DOM.
// The words of its numbers are in model/mix.ts.

import { meterScale } from "../../design/tokens";

const MINUS = "−";
const TOP_DB = meterScale[0]![0];
const FLOOR_DB = meterScale[meterScale.length - 1]![0];

/** dB (null is −∞) → length 0..1 (bottom is 0). Quieter than −60 is 0, louder than +6 is 1. */
export function dbToFrac(db: number | null): number {
  if (db === null || db < FLOOR_DB) return 0;
  if (db >= TOP_DB) return 1;
  for (let i = 1; i < meterScale.length; i++) {
    const [hiDb, hiLen] = meterScale[i - 1]!;
    const [loDb, loLen] = meterScale[i]!;
    if (db >= loDb) return (loLen + ((db - loDb) / (hiDb - loDb)) * (hiLen - loLen)) / 100;
  }
  return 0;
}

/** Length 0..1 → dB (steps of 0.1). The bottom (0) is −∞ (null). */
export function fracToDb(frac: number): number | null {
  if (frac <= 0) return null;
  if (frac >= 1) return TOP_DB;
  const len = frac * 100;
  for (let i = 1; i < meterScale.length; i++) {
    const [hiDb, hiLen] = meterScale[i - 1]!;
    const [loDb, loLen] = meterScale[i]!;
    if (len >= loLen) return Math.round((loDb + ((len - loLen) / (hiLen - loLen)) * (hiDb - loDb)) * 10) / 10;
  }
  return null;
}

/** Scale mark text (+6, 0, −6, −12, −24, −60) and its length 0..1. −3 is where the color changes, so it gets no text (mock F4-Mixer). */
export const SCALE_MARKS: readonly { label: string; frac: number }[] = meterScale
  .filter(([db]) => db !== -3)
  .map(([db, len]) => ({ label: db > 0 ? `+${db}` : String(db).replace("-", MINUS), frac: len / 100 }));

/** Pan knob needle angle (degrees). Far left −150, far right 150 (L 20 is −30° in mock F4-Mixer). */
export function panAngle(pan: number): number {
  return (pan / 100) * 150;
}

/** The shortest fader length (px at 100 %). The band table in spec 3: 「516 (toolbar 32 + strips 484; keeps a fader length of 120)」. */
export const FADER_MIN = 120;
