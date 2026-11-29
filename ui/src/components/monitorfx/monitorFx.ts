// 「効果 ▾」 of a vocal track (round 13 V2): the numbers of its two bars, 「リバーブ」 0–100 % and 「明るさ」 −6.0–+6.0 dB.
// Pure; knows no DOM.

import { MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX, type MonitorEffects, type TrackView } from "../../bridge";
import { t } from "../../text";

export type MonitorFxKey = keyof MonitorEffects;

export const MONITOR_FX_KEYS: readonly MonitorFxKey[] = ["reverb", "brightnessDb"];

/** What a vocal track starts with. */
export const MONITOR_FX_OFF: MonitorEffects = { reverb: 0, brightnessDb: 0 };

const RANGE: Record<MonitorFxKey, { min: number; max: number; step: number }> = {
  reverb: { min: 0, max: MONITOR_REVERB_MAX, step: 1 },
  brightnessDb: { min: -MONITOR_BRIGHTNESS_MAX_DB, max: MONITOR_BRIGHTNESS_MAX_DB, step: 0.1 },
};

/** What the song keeps for the track (a keys track has none). */
export function monitorFxOf(track: TrackView): MonitorEffects {
  return track.monitorEffects ?? MONITOR_FX_OFF;
}

/** Rounded to the bar's step (whole percent, tenths of a dB) and put into its range. */
export function fxClamp(key: MonitorFxKey, value: number): number {
  const { min, max, step } = RANGE[key];
  const v = Math.round((Number.isFinite(value) ? value : 0) / step) * step;
  const fixed = Math.min(max, Math.max(min, v));
  return key === "reverb" ? fixed : Math.round(fixed * 10) / 10 || 0;
}

/** The value at a place on the bar, 0 (left) to 1 (right). */
export function fxAt(key: MonitorFxKey, frac: number): number {
  const { min, max } = RANGE[key];
  return fxClamp(key, min + Math.min(1, Math.max(0, frac)) * (max - min));
}

/** Where the value is on the bar, 0 to 1. */
export function fxFrac(key: MonitorFxKey, value: number): number {
  const { min, max } = RANGE[key];
  return Math.min(1, Math.max(0, (value - min) / (max - min)));
}

/** One key press ← (−1) or → (+1): 1 % or 0.1 dB. */
export function fxStep(key: MonitorFxKey, value: number, by: 1 | -1): number {
  return fxClamp(key, value + by * RANGE[key].step);
}

/** 「30 %」, 「+1.5 dB」, 「0.0 dB」, 「−2.0 dB」. */
export function fxText(key: MonitorFxKey, value: number): string {
  if (key === "reverb") return t("param.value.percent", { value: String(fxClamp(key, value)) });
  const db = fxClamp(key, value);
  const number = Math.abs(db).toFixed(1);
  return t("param.value.db", { value: db > 0 ? `+${number}` : db < 0 ? `−${number}` : number });
}

/** A typed value (「30」「30 %」「+1.5」「−2 dB」), rounded and put into the range. undefined if it cannot be read. */
export function parseFx(key: MonitorFxKey, text: string): number | undefined {
  const s = text
    .normalize("NFKC")
    .trim()
    .replace(/[−ー]/g, "-")
    .replace(key === "reverb" ? /\s*%$/ : /\s*dB$/i, "");
  if (!/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(s)) return undefined;
  return fxClamp(key, Number(s));
}

/** The values with one of them changed. */
export function withFx(effects: MonitorEffects, key: MonitorFxKey, value: number): MonitorEffects {
  return { ...effects, [key]: fxClamp(key, value) };
}
