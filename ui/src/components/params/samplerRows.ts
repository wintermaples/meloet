// The rows of a sound of the song's audio on every key (round 14 E4; SamplerPanel.svelte). Pure functions that do not know the DOM.
// The values are the song's (frames of the piece, ms, percent, a key); Rust brings what is sent into the piece
// (`KeysForm::tidied`), so the screen only keeps each bar inside its own range.

import { MAX_ENVELOPE_MS, type SamplerFormView, type SamplerKeysView, type SamplerView } from "../../bridge";
import { t } from "../../text";
import { noteName } from "../meterFormat";

/** How a bar maps to its values: straight, or (`time`) squared so the short times have room. `step` and `fine` are what ← → move. */
export interface SamplerScale {
  min: number;
  max: number;
  time?: boolean;
  step: number;
  fine: number;
}

export function samplerFraction(scale: SamplerScale, v: number): number {
  const span = scale.max - scale.min;
  if (span <= 0) return 0;
  const f = Math.min(1, Math.max(0, (v - scale.min) / span));
  return scale.time ? Math.sqrt(f) : f;
}

/** The whole value at `fraction` of the bar. */
export function samplerValue(scale: SamplerScale, fraction: number): number {
  const f = Math.min(1, Math.max(0, fraction));
  return Math.round(scale.min + (scale.time ? f * f : f) * (scale.max - scale.min));
}

/** A field of the keys form a row moves. */
export type KeysField = "start" | "end" | "loop" | "loopStart" | "loopEnd" | "root" | "attackMs" | "decayMs" | "sustain" | "releaseMs";

export interface KeysRow {
  field: KeysField;
  name: string;
  value: number;
  scale: SamplerScale;
  text: (v: number) => string;
  disabled: boolean;
  toggle: boolean;
}

/** The values of a sound on every key, as `setSamplerKeys` takes them; null for slices. */
export function keysOf(form: SamplerFormView): SamplerKeysView | null {
  if (form.kind !== "keys") return null;
  const { start, end, looped, root, attackMs, decayMs, sustain, releaseMs } = form;
  return { start, end, looped, root, attackMs, decayMs, sustain, releaseMs };
}

/** The loop a switched-on 「ループ」 gets: the second half of what a key plays. */
export function loopOf(keys: SamplerKeysView): [number, number] {
  return [keys.start + Math.floor((keys.end - keys.start) / 2), keys.end];
}

/** The keys form with `field` at `v`. */
export function withField(keys: SamplerKeysView, field: KeysField, v: number): SamplerKeysView {
  switch (field) {
    case "loop":
      return { ...keys, looped: v >= 0.5 ? loopOf(keys) : null };
    case "loopStart":
      return keys.looped ? { ...keys, looped: [v, keys.looped[1]] } : keys;
    case "loopEnd":
      return keys.looped ? { ...keys, looped: [keys.looped[0], v] } : keys;
    default:
      return { ...keys, [field]: v };
  }
}

/** The rows, top first: 「はじめ」「おわり」「ループ」 and its two ends, 「もとの高さ」, then the envelope. */
export function keysRows(view: SamplerView, keys: SamplerKeysView): KeysRow[] {
  const rate = Math.max(1, view.sampleRate);
  const ms = Math.max(1, Math.round(rate / 1000));
  const place: SamplerScale = { min: 0, max: view.frames, step: 10 * ms, fine: ms };
  const seconds = (v: number) => t("param.value.s", { value: (v / rate).toFixed(3) });
  const time: SamplerScale = { min: 0, max: MAX_ENVELOPE_MS, time: true, step: 10, fine: 1 };
  const msText = (v: number) => t("param.value.ms", { value: Math.round(v) });
  const looped = keys.looped;
  const row = (field: KeysField, name: string, value: number, scale: SamplerScale, text: (v: number) => string, disabled = false, toggle = false): KeysRow => ({
    field,
    name,
    value,
    scale,
    text,
    disabled,
    toggle,
  });
  return [
    row("start", t("sampler.start"), keys.start, place, seconds),
    row("end", t("sampler.end"), keys.end, place, seconds),
    row("loop", t("sampler.loop"), looped ? 1 : 0, { min: 0, max: 1, step: 1, fine: 1 }, (v) => t(v >= 0.5 ? "param.on" : "param.off"), false, true),
    row("loopStart", t("sampler.loopStart"), looped?.[0] ?? keys.start, place, seconds, looped === null),
    row("loopEnd", t("sampler.loopEnd"), looped?.[1] ?? keys.end, place, seconds, looped === null),
    row("root", t("sampler.root"), keys.root, { min: 0, max: 127, step: 1, fine: 1 }, noteName),
    row("attackMs", t("knob.attack"), keys.attackMs, time, msText),
    row("decayMs", t("sampler.decay"), keys.decayMs, time, msText),
    row("sustain", t("sampler.sustain"), keys.sustain, { min: 0, max: 100, step: 5, fine: 1 }, (v) => t("param.value.percent", { value: Math.round(v) })),
    row("releaseMs", t("knob.release"), keys.releaseMs, time, msText),
  ];
}

/** 「1.52 秒の音 ・ ステレオ」. */
export function pieceText(view: SamplerView): string {
  const seconds = (view.frames / Math.max(1, view.sampleRate)).toFixed(2);
  return t("sampler.piece", { seconds, channels: t(view.channels === 2 ? "sampler.stereo" : "sampler.mono") });
}
