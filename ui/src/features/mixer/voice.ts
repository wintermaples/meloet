// 「声の音 ▾」 and 「強さ」 of a vocal track's strip: the words and values the parts in VoicePreset.svelte show.

import { VOICE_STRENGTH_DEFAULT, VOICE_STRENGTH_MAX, type VoicePresetView } from "../../bridge";
import { t } from "../../text";
import { tidy } from "../../model/valueClamp";

/** The name on the button, before the mark ▾: 「声の音」, 「くっきり」 or 「くっきり（変えてあります）」. */
export function voiceLabel(voice: VoicePresetView): string {
  if (voice.preset === null) return t("voice.title");
  const name = t(`voice.preset.${voice.preset}`);
  return voice.changed ? t("voice.changed", { name }) : name;
}

export const clampStrength = (v: number): number => Math.max(0, Math.min(VOICE_STRENGTH_MAX, Math.round(v)));

/** 「強さ」 after the bar was moved `dx` CSS px from where it was held: 1 px is 1 % at 100 % zoom, as the pan knob. */
export function strengthAt(start: number, dx: number, scalePercent: number): number {
  return clampStrength(start + dx / (scalePercent / 100));
}

/** Keys on the bar: ← → and ↑ ↓ by 1 %, by 10 % with Shift; Home is 60 %. undefined for another key. */
export function stepStrength(value: number, key: string, shift: boolean): number | undefined {
  const by = shift ? 10 : 1;
  if (key === "ArrowRight" || key === "ArrowUp") return clampStrength(value + by);
  if (key === "ArrowLeft" || key === "ArrowDown") return clampStrength(value - by);
  return undefined;
}

export const STRENGTH_HOME = VOICE_STRENGTH_DEFAULT;

/** A typed 「強さ」 (「70」「70 %」「７０％」), brought into 0–100. undefined if it cannot be read. */
export function parseStrength(text: string): number | undefined {
  const s = tidy(text).replace(/\s*%$/, "");
  if (!/^\d+(\.\d*)?$/.test(s)) return undefined;
  return clampStrength(Number(s));
}

export const strengthText = (v: number): string => t("param.value.percent", { value: String(v) });
