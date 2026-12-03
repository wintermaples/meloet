// How the input meter fits across (spec 1 "Sizes" size.meter.name and size.meter.name.slim, "Rules for the scale",
// spec 3 "Keyboard names are also shown as the real names..."). All widths are CSS px at the current scale.
import { partAt, size, type Scale } from "../../design/tokens";
import { fold, type FoldStep } from "../../parts/fit";

/** The value name used for the width of the name field. The CSS variable is `--` plus the name with dots turned into hyphens. */
export type NameWidth =
  | "size.meter.name"
  | "part.meter.name.long"
  | "size.meter.name.slim"
  | "part.meter.name.slim-narrow";

/** When full, the name field widens if the name is longer than this many characters. */
export const LONG_NAME_CHARS = 8;

export interface MeterFitInput {
  meter: "full" | "slim";
  scale: Scale;
  /** Number of characters in the keyboard name. */
  nameChars: number;
  /** The usable width in the row. */
  available: number;
  /** Width of all parts and gaps, except the name, pitch bend and modulation. */
  rest: number;
  /** When slim: the width of the link mark and the name, not cut. */
  name: number;
  /** Widths of pitch bend and modulation (with the gap before). */
  pitchBend: number;
  modulation: number;
  /**
   * Only when full: the width saved by narrow keys in the keyboard picture, saved by leaving out the instrument name of the target,
   * saved by leaving out the 「弾くと鳴る先」 label, and the width of sustain (with the gap before).
   */
  narrowKeys?: number;
  instrument?: number;
  targetLabel?: number;
  sustain?: number;
  /** Width of each sentence when a hint is shown at the right end. rest includes all the sentences. */
  sentences?: readonly number[];
  /** Widths of 「キーで弾く」 and then of its octave, each with the gap before. rest includes them. */
  typed?: readonly number[];
  /** Width of 「アルペジオ」 with its ▾ and the gap before. rest includes it. */
  arp?: number;
  /** Width of the overflow button with the gap before it (0 when not given). */
  overflow?: number;
}

/** A part of the row that can go into the overflow part (spec 3 "Fitting in the smallest window", Input meter). */
export type MeterOverflow = "typed" | "octave" | "arp" | "sustain" | "pitchBend" | "modulation";

export interface MeterFit {
  nameWidth: NameWidth;
  pitchBend: boolean;
  modulation: boolean;
  /** Draw the keyboard picture with narrow keys (white key width 8). */
  narrowKeys: boolean;
  /** Show the instrument name in the target value (the track is always shown). */
  instrument: boolean;
  /** Show the 「弾くと鳴る先」 label. */
  targetLabel: boolean;
  sustain: boolean;
  /** How many hint sentences to show from the front. The first stays; if it does not fit, the screen cuts its end with 「…」. */
  sentences: number;
  /** How many of `typed` to show, from the front: only in the room the rest leaves. */
  typed: number;
  /** Show 「アルペジオ」 and its ▾: only in the room left, before `typed` takes any. */
  arp: boolean;
  /** What left the row for the overflow part. The row lists them in row order. */
  inOverflow: ReadonlySet<MeterOverflow>;
}

type Step = "modulation" | "pitchBend" | "narrowKeys" | "instrument" | "targetLabel" | "sustain" | "name" | `sentence${number}`;

const ov = (part: Step): FoldStep<Step> => ({ part, leaves: "overflow" });
const hide = (part: Step): FoldStep<Step> => ({ part, leaves: "hide" });
/** The hint sentences from the 2nd on, from the end. */
const sentenceSteps = (count: number): FoldStep<Step>[] =>
  Array.from({ length: Math.max(0, count - 1) }, (_, i) => hide(`sentence${count - 1 - i}`));

/**
 * The orders of hiding (spec 1 "Rules for the scale"): full with the target at the right end, full with a hint, slim. The
 * name step is the slim name lowered from 176 to 128.
 */
const TARGET_ORDER: readonly FoldStep<Step>[] = [
  ov("modulation"),
  ov("pitchBend"),
  hide("narrowKeys"),
  hide("instrument"),
  hide("targetLabel"),
  ov("sustain"),
];
const messageOrder = (count: number): FoldStep<Step>[] => [ov("modulation"), ov("pitchBend"), hide("narrowKeys"), ...sentenceSteps(count), ov("sustain")];
const slimOrder = (count: number): FoldStep<Step>[] => [ov("modulation"), ov("pitchBend"), hide("name"), ...sentenceSteps(count)];

export function nameWidthPx(name: NameWidth, scale: Scale): number {
  const i = scale === 100 ? 0 : 1;
  return name === "size.meter.name" || name === "size.meter.name.slim" ? size[name][i] : partAt(name, scale);
}

/**
 * Which readings to show, and the width of the name field.
 * When slim: hide modulation, then pitch bend; if still not enough, lower the name limit from 176 to 128.
 * After that, hide the hint sentences from the 2nd on.
 * When full with 「弾くと鳴る先」 at the right end: modulation → pitch bend → narrow keys → instrument name →
 * the 「弾くと鳴る先」 label → sustain.
 * When full with a hint at the right end: modulation → pitch bend → narrow keys → hint sentences from the 2nd on → sustain.
 * A name or hint that still does not fit is cut with 「…」. Modulation, pitch bend and sustain go into the overflow part.
 * 「キーで弾く」 and its octave came after these rules: they are fitted as if they were not there, and shown only in the room
 * left, so they never push out what the spec shows. 「アルペジオ」 is fitted the same way, before them. What has no room goes
 * into the overflow part; its button (`overflow`) is counted once, as soon as anything goes in.
 */
export function meterFit(input: MeterFitInput): MeterFit {
  const { meter, scale, available, pitchBend, modulation } = input;
  const typedWidths = input.typed ?? [];
  const arpWidth = input.arp ?? null;
  const overflow = input.overflow ?? 0;
  const rest = typedWidths.reduce((r, w) => r - w, input.rest - (arpWidth ?? 0));
  const sentenceWidths = input.sentences ?? [];
  const count = sentenceWidths.length;
  const steps: Record<Step, number> = { modulation, pitchBend, narrowKeys: 0, instrument: 0, targetLabel: 0, sustain: 0, name: 0 };
  sentenceWidths.forEach((w, i) => (steps[`sentence${i}`] = w));
  const fullName: NameWidth = input.nameChars > LONG_NAME_CHARS ? "part.meter.name.long" : "size.meter.name";
  let order: readonly FoldStep<Step>[];
  let total: number;
  if (meter === "full") {
    steps.narrowKeys = input.narrowKeys ?? 0;
    steps.instrument = input.instrument ?? 0;
    steps.targetLabel = input.targetLabel ?? 0;
    steps.sustain = input.sustain ?? 0;
    order = input.sentences ? messageOrder(count) : TARGET_ORDER;
    total = rest + nameWidthPx(fullName, scale) + pitchBend + modulation;
  } else {
    const slimName = Math.min(input.name, nameWidthPx("size.meter.name.slim", scale));
    steps.name = slimName - Math.min(input.name, nameWidthPx("part.meter.name.slim-narrow", scale));
    order = slimOrder(count);
    total = rest + slimName + pitchBend + modulation;
  }
  // A reading with no width is not in the row (no keyboard): it has nothing to give, and no row in the overflow part.
  order = order.filter((s) => s.leaves !== "overflow" || steps[s.part] > 0);
  const widths = { ...steps, base: order.reduce((b, s) => b - steps[s.part], total) };
  let folded = fold(order, available, widths, {}, overflow);
  const extras = (arpWidth ?? 0) + typedWidths.reduce((a, w) => a + w, 0);
  if (folded.inOverflow.size === 0 && extras > 0 && folded.need + extras > available) {
    // Some of them go into the overflow part: its button takes its room before the rest is fitted. What the button made
    // leave is not room for them (they never take the room of a part the spec shows).
    const again = fold(order, available - overflow, widths, {}, 0);
    folded = { ...again, need: Math.max(again.need, folded.need) + overflow };
  }
  // A step that is not in this order is never hidden.
  const shown = (part: Step) => folded.shown[part] !== false;
  const inOverflow = new Set<MeterOverflow>();
  for (const part of folded.inOverflow) inOverflow.add(part as MeterOverflow);
  let need = folded.need;
  // 「アルペジオ」 is offered the room first; where it has none, the narrower 「キーで弾く」 may still fit.
  const arp = arpWidth !== null && need + arpWidth <= available;
  if (arp) need += arpWidth;
  else if (arpWidth !== null) inOverflow.add("arp");
  let typed = 0;
  for (const w of typedWidths) {
    if (need + w > available) break;
    need += w;
    typed += 1;
  }
  if (typedWidths.length > 0 && typed < 1) inOverflow.add("typed");
  if (typedWidths.length > 1 && typed < 2) inOverflow.add("octave");
  let sentences = count;
  for (let i = 1; i < count; i++) if (!shown(`sentence${i}`)) sentences -= 1;
  return {
    nameWidth: meter === "full" ? fullName : shown("name") ? "size.meter.name.slim" : "part.meter.name.slim-narrow",
    pitchBend: shown("pitchBend"),
    modulation: shown("modulation"),
    narrowKeys: !shown("narrowKeys"),
    instrument: shown("instrument"),
    targetLabel: shown("targetLabel"),
    sustain: shown("sustain"),
    sentences,
    typed,
    arp,
    inOverflow,
  };
}

/** Whether two fits show the row the same (the row keeps the fit it has then, so what reads it does not run again). */
export function sameMeterFit(a: MeterFit, b: MeterFit): boolean {
  const keys = Object.keys(a) as (keyof MeterFit)[];
  if (a.inOverflow.size !== b.inOverflow.size || [...a.inOverflow].some((p) => !b.inOverflow.has(p))) return false;
  return keys.every((k) => k === "inOverflow" || a[k] === b[k]);
}

/** Splits a text after 「。」, or after ". " in English (the space stays with the sentence before it). */
export function sentences(text: string): string[] {
  if (!text.includes("。")) return text.split(/(?<=\. )/);
  return text.match(/[^。]+。?/g) ?? [text];
}

/** Number of characters (a surrogate pair counts as 1). */
export function charCount(text: string): number {
  return [...text].length;
}
