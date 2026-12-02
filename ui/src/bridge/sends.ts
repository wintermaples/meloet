// Sends and returns by their letter (round 14 M1): a song has returns A and B always and C to H once added.
// `TrackView.sends`, `sendDefaults` and `sendsPre` are by the place of the letter; `SongView.returns` lists the returns the song has.

import type { ReturnView, SendBus, SongView, TrackView } from "./types";

export const SEND_BUSES: readonly SendBus[] = ["a", "b", "c", "d", "e", "f", "g", "h"];

/** The place of a letter in `TrackView.sends`. */
export const busIndex = (bus: SendBus): number => SEND_BUSES.indexOf(bus);

export type Sends = TrackView["sends"];
export type SendsPre = TrackView["sendsPre"];

/** Something to A and to B, nothing to the others. */
export const sendsOf = (a: number | null, b: number | null): Sends => [a, b, null, null, null, null, null, null];
export const NO_SENDS_PRE: SendsPre = [false, false, false, false, false, false, false, false];

/** The return of a letter; undefined when the song does not have it. */
export const returnOf = (song: Pick<SongView, "returns">, bus: SendBus): ReturnView | undefined => song.returns.find((r) => r.bus === bus);

/** The first letter with no return; null when the song has all eight. */
export const freeBus = (song: Pick<SongView, "returns">): SendBus | null => SEND_BUSES.find((bus) => !returnOf(song, bus)) ?? null;
