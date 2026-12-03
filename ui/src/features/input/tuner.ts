// 「チューナー」 of the input meter: the text of the reading and the place of its bar. Pure functions.
import type { MicPitch } from "../../bridge";
import { t } from "../../text";
import { noteName } from "../../model/meterFormat";

/** Cents at the ends of the bar. */
export const TUNER_CENTS = 50;

/** The cents with their sign (「+12」「−5」「+0」); the minus sign is 「−」 (U+2212), as in the spec. */
export function signedCents(cents: number): string {
  return `${cents < 0 ? "−" : "+"}${Math.abs(cents)}`;
}

/** 「A4 +12」, or 「—」 when no pitch is found. */
export function tunerText(pitch: MicPitch | null): string {
  return pitch ? t("meter.tunerReading", { note: noteName(pitch.note), cents: signedCents(pitch.cents) }) : t("meter.tunerNone");
}

/** The widest reading, which sets the width of its box so that the text never moves what is beside it. */
export function tunerWidest(): string {
  return t("meter.tunerReading", { note: noteName(61), cents: signedCents(-TUNER_CENTS) });
}

/**
 * The bar from −50 (its left end) to +50 cents (its right end): the part filled, from the middle to the cents, as a
 * part of the whole width (0..1). `null`: nothing filled.
 */
export function tunerFill(pitch: MicPitch | null): { from: number; width: number } | null {
  if (!pitch) return null;
  const at = (Math.max(-TUNER_CENTS, Math.min(TUNER_CENTS, pitch.cents)) + TUNER_CENTS) / (2 * TUNER_CENTS);
  return { from: Math.min(at, 0.5), width: Math.abs(at - 0.5) };
}

/** A number that changes when, and only when, what the tuner shows changes (the stamp of its cover slot). */
export function tunerStamp(pitch: MicPitch | null): number {
  return pitch ? pitch.note * 1000 + pitch.cents : -1000;
}
