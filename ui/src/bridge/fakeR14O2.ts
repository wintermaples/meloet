// The fake's part of round 14 O2, 「ペダルのにごり取り」. The fake finds nothing by itself: the scene `r14O2` has the three
// spots of the proposal card's picture and one that fingers left, and 「直す」 takes the spots it names off the list.

import type { Command, PedalFixView, PedalSpotView } from "./types";

export function fakePedal(): PedalFixView {
  return { spots: [] };
}

const BAR = 7680;
/** Ticks of `ms` at 120 quarter notes a minute. */
const ms = (ms: number) => Math.round(ms * 3.84);

function late(at: number, lateMs: number, grade: number, keys: number[]): PedalSpotView {
  return {
    at,
    until: at + ms(lateMs),
    kind: "lateRelease",
    grade,
    lateMs,
    ringMs: lateMs,
    keys,
    held: [],
    release: { from: at + ms(lateMs), to: at + ms(20) },
    repress: { from: at + ms(lateMs + 150), to: at + ms(170) },
  };
}

/** In a song of 4/4: bars 2 and 3 late, bar 4 beat 3 pressed again too early, bar 4 beat 4 left by fingers. */
export function fakePedalSpots(): PedalFixView {
  const early = 3 * BAR + 2 * 1920;
  const fingers = 3 * BAR + 3 * 1920;
  return {
    spots: [
      late(BAR, 180, 2, [52, 55, 60]),
      late(2 * BAR, 110, 1, [53, 57, 62]),
      {
        at: early,
        until: early + 1920,
        kind: "earlyRepress",
        grade: 2,
        lateMs: 0,
        ringMs: 480,
        keys: [50, 57],
        held: [],
        release: null,
        repress: { from: early + ms(40), to: early + ms(120) },
      },
      { at: fingers, until: fingers + 960, kind: "fingerHeld", grade: 0, lateMs: 0, ringMs: 90, keys: [], held: [48], release: null, repress: null },
    ],
  };
}

/** `take`: the id of the take the piano roll shows. */
export function reducePedal(pedal: PedalFixView, command: Command, take: number | null): PedalFixView {
  if (command.type !== "fixPedal" || command.take !== take) return pedal;
  const fixed = new Set(command.spots.filter((i) => pedal.spots[i]?.release || pedal.spots[i]?.repress));
  return fixed.size === 0 ? pedal : { spots: pedal.spots.filter((_, i) => !fixed.has(i)) };
}
