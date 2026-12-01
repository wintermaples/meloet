// 「ペダルのにごり取り」 (round 14 O2): what the screen keeps. The box is open or not, 「強さ」, and the spots taken out of
// the fix (by the tick of their chord, which stays the same when another spot is put right).

import { PEDAL_STRENGTH_DEFAULT, type PedalStrength } from "./pedal";

export const pedalFix = $state({
  open: false,
  strength: PEDAL_STRENGTH_DEFAULT as PedalStrength,
  /** The clip the spots below are of. */
  clip: null as number | null,
  excluded: [] as number[],
});

/** Forgets the spots taken out when the piano roll shows another clip. */
export function pedalFixFor(clip: number | null): void {
  if (pedalFix.clip === clip) return;
  pedalFix.clip = clip;
  pedalFix.excluded = [];
}

export function togglePedalSpot(at: number): void {
  pedalFix.excluded = pedalFix.excluded.includes(at) ? pedalFix.excluded.filter((x) => x !== at) : [...pedalFix.excluded, at];
}
