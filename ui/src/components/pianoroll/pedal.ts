// 「ペダルのにごり取り」: which spots the box shows, their words, the frames on the sustain lane and the
// command of 「直す」. Pure functions; Rust finds the spots and works out where the pedal goes (`PianoRollView.pedal`).

import type { Command, PedalFixView, PedalSpotView } from "../../bridge";
import { STATUS_JOIN, t } from "../../text";
import { noteName } from "../../model/meterFormat";
import { barBeatTick, type Bars } from "../../time/position";

/** 「強さ」: 0 「はっきりにごる所だけ」, 1 「ふつう」, 2 「全部」. */
export type PedalStrength = 0 | 1 | 2;
export const PEDAL_STRENGTHS: readonly PedalStrength[] = [0, 1, 2];
export const PEDAL_STRENGTH_DEFAULT: PedalStrength = 1;

export function strengthLabel(strength: PedalStrength): string {
  return t(strength === 0 ? "pedal.strengthClear" : strength === 1 ? "pedal.strengthUsual" : "pedal.strengthAll");
}

/** The fix moves something of this spot. */
export const pedalFixable = (spot: PedalSpotView) => spot.release !== null || spot.repress !== null;

/** The indexes (in `view.spots`) of the spots shown at `strength`, in the order of the song. */
export function shownSpots(view: PedalFixView, strength: PedalStrength): number[] {
  const least = 2 - strength;
  return view.spots.flatMap((s, i) => (s.grade >= least ? [i] : []));
}

/** 「5 小節 1 拍」. */
export function spotPlace(spot: PedalSpotView, bars: Bars): string {
  const b = barBeatTick(spot.at, bars);
  return t("pedal.place", { bar: b.bar, beat: b.beat });
}

/** What was found: 「離すのが 180 ms 遅い」, 「踏み直しが早い（前の音をもう一度つかんでいる）」 … */
export function spotWhat(spot: PedalSpotView): string {
  switch (spot.kind) {
    case "lateRelease":
      return t("pedal.late", { ms: spot.lateMs });
    case "earlyRepress":
      return t("pedal.earlyRepress");
    case "noChange":
      return t("pedal.noChange");
    case "fingerHeld":
      return t("pedal.fingerHeld");
  }
}

const names = (keys: readonly number[]) => keys.map(noteName).join(" ");

/** The row's words: what was found, 「にごる音 E3 G3 C4」, and the notes fingers left (with 「ここは指で残っています」 when the spot is of another kind). */
export function spotText(spot: PedalSpotView): string {
  const parts = [spotWhat(spot)];
  if (spot.keys.length > 0) parts.push(t("pedal.notes", { notes: names(spot.keys) }));
  if (spot.held.length > 0) {
    if (spot.kind !== "fingerHeld") parts.push(t("pedal.fingerHeld"));
    parts.push(t("pedal.fingerNotes", { notes: names(spot.held) }));
  }
  return parts.join(STATUS_JOIN);
}

/** The indexes 「直す」 names: the shown spots that can be put right and are not taken out (`excluded` holds their `at`). */
export function fixIndexes(view: PedalFixView, strength: PedalStrength, excluded: ReadonlySet<number>): number[] {
  return shownSpots(view, strength).filter((i) => pedalFixable(view.spots[i]!) && !excluded.has(view.spots[i]!.at));
}

export function fixCommand(take: number | null, view: PedalFixView, strength: PedalStrength, excluded: ReadonlySet<number>): Command | null {
  const spots = fixIndexes(view, strength, excluded);
  return take === null || spots.length === 0 ? null : { type: "fixPedal", take, spots };
}

/** Where 「聞く」 starts: a quarter note before the chord. */
export function listenTick(spot: PedalSpotView): number {
  return Math.max(0, spot.at - 1920);
}

/** A frame on the sustain lane: from the new chord to where the notes of the chord before stop. */
export interface PedalMark {
  at: number;
  left: number;
  width: number;
  /** 「直す」 would move this one. */
  fix: boolean;
}

/** The frames of the shown spots that are in sight (`width`: the lane's, CSS px). */
export function pedalMarks(
  view: PedalFixView,
  strength: PedalStrength,
  excluded: ReadonlySet<number>,
  g: { scrollTick: number; ppt: number },
  width: number,
): PedalMark[] {
  const out: PedalMark[] = [];
  for (const i of shownSpots(view, strength)) {
    const s = view.spots[i]!;
    const from = (s.at - g.scrollTick) * g.ppt;
    const to = (s.until - g.scrollTick) * g.ppt;
    if (to <= 0 || from >= width) continue;
    const left = Math.max(0, from);
    out.push({ at: s.at, left, width: Math.max(1, Math.min(width, to) - left), fix: pedalFixable(s) && !excluded.has(s.at) });
  }
  return out;
}
