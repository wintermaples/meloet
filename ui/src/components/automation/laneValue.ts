// Values of automation lanes (docs/architecture.md 21-5, 21-8). Pure functions that do not know the DOM.
// Every lane value is "the position of the knob the person sees", 0 to 1. The line is straight in position, and sideways straight in ticks.
// The screen works out the value on the line itself from the points and the play line position (values are not streamed).

import type { AutoTarget, LaneName, LanePoints } from "../../bridge";
import { busIndex } from "../../bridge/sends";
import { EFFECT_PARAMS, type EffectParam } from "../../bridge/types";
import { t } from "../../text";
import { dbToFrac, fracToDb } from "../mixer/scale";
import { faderText, panText } from "../../model/mix";
import { panAt, panPosition, paramAt, paramPosition, type LaneOwner } from "../../model/lanes";
import { unitText, valueText as paramValueText } from "../../model/params";
import { curveShape } from "./curve";

/**
 * The value on the line. Before the first point, the first point; after the last point, the last point. Stepped: the nearest point at or before the position. Null if there are no points.
 * Between two points the line goes as the curve of the first of them says (curve.ts), straight when it has none.
 */
export function valueAt(p: Pick<LanePoints, "ticks" | "values" | "step" | "kinds" | "amounts">, tick: number): number | null {
  const n = p.ticks.length;
  if (n === 0) return null;
  if (tick <= p.ticks[0]!) return p.values[0]!;
  if (tick >= p.ticks[n - 1]!) return p.values[n - 1]!;
  let lo = 0;
  let hi = n - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (p.ticks[mid]! <= tick) lo = mid;
    else hi = mid;
  }
  const a = p.values[lo]!;
  if (p.step) return a;
  const t0 = p.ticks[lo]!;
  const t1 = p.ticks[hi]!;
  const steps = p.amounts?.[lo] ?? 0;
  if (steps !== 0) return a + (p.values[hi]! - a) * curveShape(p.kinds?.[lo] ?? 0, steps, (tick - t0) / (t1 - t0));
  return a + ((p.values[hi]! - a) * (tick - t0)) / (t1 - t0);
}

/** A parameter of a built-in effect (from the lane name). */
function builtinSpec(name: LaneName): EffectParam | null {
  return name.kind === "builtin" ? (EFFECT_PARAMS[name.effect][name.param] ?? null) : null;
}

/** The text of a position (「−4.8 dB」「L 20」「オン」「−18.0 dB」). Null for plugins, since the screen cannot make it (the plugin gives the value text). */
export function positionText(name: LaneName, pos: number): string | null {
  switch (name.kind) {
    case "volume":
    case "send": {
      const db = fracToDb(pos);
      return db === null ? t("common.dbSilent") : t("common.db", { value: faderText(db) });
    }
    case "pan":
      return panText(panAt(pos));
    case "mute":
      return t(pos >= 0.5 ? "param.on" : "param.off");
    case "builtin": {
      const p = builtinSpec(name);
      return p ? paramValueText(name.effect, p, paramAt(p, pos)) : null;
    }
    case "plugin":
      return null;
    case "knob":
      return t("param.value.percent", { value: String(Math.round(pos * 100)) });
  }
}

/** The text without a unit before the 「→」 of the reading (「−2.1」). For values without a unit, the same as positionText. */
export function bareText(name: LaneName, pos: number): string | null {
  switch (name.kind) {
    case "volume":
    case "send":
      return faderText(fracToDb(pos));
    case "builtin": {
      const p = builtinSpec(name);
      const text = positionText(name, pos);
      const unit = p ? unitText(p) : "";
      return text !== null && unit !== "" && text.endsWith(` ${unit}`) ? text.slice(0, -unit.length - 1) : text;
    }
    default:
      return positionText(name, pos);
  }
}

/**
 * The position of the value set by hand (when resting, the line of a lane with no points). A built-in effect's value is known only while the params panel shows
 * that slot (`values`). Null if not known.
 */
export function handPosition(track: LaneOwner, target: AutoTarget, values: readonly number[] | null): number | null {
  switch (target.kind) {
    case "volume":
      return dbToFrac(track.gainDb);
    case "pan":
      return panPosition(track.pan);
    case "send":
      return dbToFrac(track.sends[busIndex(target.bus)] ?? null);
    case "mute":
      return track.muted ? 1 : 0;
    case "insert": {
      const effect = track.slots.find((s) => s?.id === target.insert)?.effect;
      if (effect?.kind !== "builtin" || !values) return null;
      const p = EFFECT_PARAMS[effect.effect][target.param];
      const v = values[target.param];
      return p && v !== undefined ? paramPosition(p, v) : null;
    }
    case "instrument":
      return null;
  }
}
