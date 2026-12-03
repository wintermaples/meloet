// Automation lanes as the screen names them (docs/architecture.md 21-5, 21-8): the key of a lane, its home and owner, and
// the position (0 to 1) of a value. Pure functions that do not know the DOM.

import type { AutoTarget, LaneHome, LaneRef, LaneView, MasterView, TrackView } from "../bridge";
import { sendsOf } from "../bridge/sends";
import type { EffectParam } from "../bridge/types";
import { fractionOf, valueAt as paramValueAt } from "./params";

export const targetKey = (target: AutoTarget): string => {
  switch (target.kind) {
    case "send":
      return `send:${target.bus}`;
    case "instrument":
      return `instrument:${target.param}`;
    case "insert":
      return `insert:${target.insert}:${target.param}`;
    default:
      return target.kind;
  }
};
export const sameTarget = (a: AutoTarget, b: AutoTarget) => targetKey(a) === targetKey(b);
export const laneKey = (track: number, target: AutoTarget) => `${track}/${targetKey(target)}`;
/**
 * The number that stands for the master where the screen names the home of lanes by a track's id (the master
 * has one lane, of its volume). No track has it: ids from Rust are not negative.
 */
export const MASTER_HOME = -1;
export const masterHome: LaneHome = { kind: "master" };
/** The home of a track's lanes in the intents (`LaneHome`); of the master's for `MASTER_HOME`. */
export const trackHome = (track: number): LaneHome => (track === MASTER_HOME ? masterHome : { kind: "track", track });
export const isOnMaster = (lane: LaneRef) => lane.home.kind === "master";
/** Whether the lane is a lane of that track (of the master for `MASTER_HOME`). */
export const isOnTrack = (lane: LaneRef, track: number) =>
  track === MASTER_HOME ? isOnMaster(lane) : lane.home.kind === "track" && lane.home.track === track;
/** What the lane parts read of the one whose lanes they show: a track, or the master standing in as one. */
export type LaneOwner = Pick<TrackView, "id" | "lanes" | "gainDb" | "pan" | "sends" | "muted" | "slots">;
/** The master as the owner of its lane: the hand's value of the lane is its fader. */
export const masterOwner = (master: MasterView): LaneOwner => ({
  id: MASTER_HOME,
  lanes: master.lanes,
  gainDb: master.gainDb,
  pan: master.pan,
  sends: sendsOf(null, null),
  muted: false,
  slots: master.slots,
});
export const hasLaneRef = (list: readonly LaneRef[], track: number, target: AutoTarget) =>
  list.some((l) => isOnTrack(l, track) && sameTarget(l.target, target));

/** The track's lane for that thing. */
export const laneOf = (track: Pick<LaneOwner, "lanes">, target: AutoTarget): LaneView | undefined =>
  track.lanes.find((l) => sameTarget(l.target, target));

/** The position of steps and on/off is n / (number of steps − 1) (21-5). */
function stepsOf(p: EffectParam): number {
  return p.shape === "switch" ? 2 : p.steps.length;
}

/** Position → value of a built-in effect (the bar position in the params panel; steps are the step index, on/off is 0 or 1). */
export function paramAt(p: EffectParam, pos: number): number {
  if (p.shape === "continuous") return paramValueAt(p, pos);
  const n = stepsOf(p);
  return Math.max(0, Math.min(n - 1, Math.round(pos * (n - 1))));
}

/** Value of a built-in effect → position. */
export function paramPosition(p: EffectParam, value: number): number {
  if (p.shape === "continuous") return fractionOf(p, value);
  const n = stepsOf(p);
  return n > 1 ? Math.max(0, Math.min(1, Math.round(value) / (n - 1))) : 0;
}

export const panAt = (pos: number) => Math.max(-100, Math.min(100, Math.round(pos * 200 - 100)));
export const panPosition = (pan: number) => (pan + 100) / 200;

/** Whether the lane is moving a value now (not resting, not resting for now, and with points). */
export function laneMoves(lane: LaneView | undefined, held: readonly LaneRef[], track: number): boolean {
  return lane !== undefined && !lane.resting && lane.points > 0 && !hasLaneRef(held, track, lane.target);
}

/** Whether automation is moving it (moving) or it is resting (resting). Null for no lane (spec 2, "Handle moved by automation"). */
export type AutoLook = "moving" | "resting" | null;
export interface StripAuto {
  gain: AutoLook;
  pan: AutoLook;
  /** By the place of the send's letter (`busIndex`). */
  sends: readonly AutoLook[];
  /** Whether to show the line below the fader value (if any track has a gain lane, it is shown in every strip so the heights line up). */
  row: boolean;
  /** 「もどす」 for the gain lane. */
  restore: (() => void) | null;
  /** The master's strip: the mark by the fader's value that makes (or unfolds) the lane of its volume. */
  mark?: { on: boolean; usable: boolean; add: () => void };
}
