// Automation lanes as the screen names them (docs/architecture.md 21-5, 21-8): the key of a lane, its home and owner, and
// the position (0 to 1) of a value. Pure functions that do not know the DOM.

import type { AutoTarget, LaneHome, LaneRef, LaneView, MasterView, ParamKind, PluginSlotRef, TrackView } from "../bridge";
import { sendsOf } from "../bridge/sends";
import { EFFECT_PARAMS, type EffectParam } from "../bridge/types";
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

/**
 * The nearest of `steps` values spread evenly over 0 to 1 (step n is n / (steps − 1)); from the middle between two, the later one,
 * so the mute is on from 0.5. Where core puts a value of a lane of steps (`on_step`, 21-5), as the f32 the song keeps. With fewer
 * than two steps, the value as it is.
 */
export function onStep(value: number, steps: number): number {
  if (steps < 2 || Number.isNaN(value)) return value;
  const last = steps - 1;
  return Math.fround(Math.round(Math.min(1, Math.max(0, value)) * last) / last);
}

/**
 * How many values core gives the points of `lane` of `owner` (21-5): the mute and an on/off of meloet's own effects 2, a stepped
 * one its steps. A plugin's parameter by `pluginKind`, its kind in the table of the plugin the params panel shows at that place:
 * core knows a plugin's steps only then. Null: any value (a lane not of steps, the master's, a plugin not shown).
 */
export function laneSteps(
  owner: Pick<LaneOwner, "id" | "slots">,
  lane: Pick<LaneView, "step" | "target">,
  pluginKind: (place: PluginSlotRef, param: number) => ParamKind | undefined,
): number | null {
  const target = lane.target;
  if (!lane.step) return null;
  if (target.kind === "mute") return 2;
  if (owner.id === MASTER_HOME) return null;
  let kind: ParamKind | undefined;
  if (target.kind === "instrument") kind = pluginKind({ kind: "instrument", track: owner.id }, target.param);
  else if (target.kind === "insert") {
    const slot = owner.slots.findIndex((s) => s?.id === target.insert);
    const held = owner.slots[slot]?.effect;
    if (held?.kind === "builtin") {
      const p = EFFECT_PARAMS[held.effect][target.param];
      return p && p.shape !== "continuous" ? stepsOf(p) : null;
    }
    if (held) kind = pluginKind({ kind: "insert", insert: { strip: { kind: "track", id: owner.id }, slot } }, target.param);
  }
  return kind?.kind === "toggle" ? 2 : kind?.kind === "steps" ? kind.steps : null;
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
