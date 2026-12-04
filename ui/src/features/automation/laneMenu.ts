// Right-click on an automation lane (spec 3 (Y16) 「右クリックの「帯を消す」で、点ごと消す（取り消せる 1 手）」).
// Above it, how the line under the pointer goes (「線の曲がり方」), and the shapes for the stretch chosen by a box
// (「形を入れる」, 「形の速さ」). docs/architecture.md 27-4.

import type { AutoShape, LaneView } from "../../bridge";
import { send } from "../../state/app.svelte";
import { t, type TextKey } from "../../text";
import { openContextMenu, type MenuEntry, type MenuRow } from "../../parts/menu/contextMenuState.svelte";
import { CURVE_CHOSEN, KIND_BEND, KIND_S, kindName } from "../../model/curve";
import { SHAPE_RATES, SHAPES, rateTicks, type ShapeRange } from "./curveGeom";
import { trackHome, type LaneOwner } from "../../model/lanes";
import { shapeTool } from "./shapeTool.svelte";

/** What the list of a right click acts on besides the lane itself. */
export interface LaneSpot {
  /** The line under the pointer: the index of its first point and its curve now. Null outside the points and on a stepped lane. */
  line: { point: number; kind: number; steps: number } | null;
  /** The stretch chosen by a box, or null. */
  range: ShapeRange | null;
}

const SHAPE_LABEL: Record<AutoShape, TextKey> = {
  wave: "lane.shape.wave",
  saw: "lane.shape.saw",
  stairs: "lane.shape.stairs",
  ramp: "lane.shape.ramp",
};

/** The rows of 「線の曲がり方」: the one the line has is marked. A row keeps the amount of a line that is that way already. */
export function curveRows(lane: LaneView, line: NonNullable<LaneSpot["line"]>, busy: boolean): MenuRow[] {
  const is = (kind: number, sign: number) => line.steps !== 0 && line.kind === kind && Math.sign(line.steps) === sign;
  const row = (label: TextKey, kind: number, amount: number, checked: boolean): MenuRow => ({
    kind: "row",
    label,
    usable: !busy,
    checked,
    run: () => send({ type: "setAutoCurve", lane: lane.laneId, point: line.point, curve: { kind: kindName(kind), amount } }),
  });
  return [
    row("lane.curve.line", KIND_BEND, 0, line.steps === 0),
    row("lane.curve.slow", KIND_BEND, CURVE_CHOSEN, is(KIND_BEND, 1)),
    row("lane.curve.fast", KIND_BEND, -CURVE_CHOSEN, is(KIND_BEND, -1)),
    row("lane.curve.s", KIND_S, CURVE_CHOSEN, is(KIND_S, 1)),
  ];
}

/** The rows of 「形を入れる」. A stepped lane takes the stairs only; without a stretch no row can be used, and each says why. */
export function shapeRows(lane: LaneView, range: ShapeRange | null, busy: boolean, division: number): MenuRow[] {
  return SHAPES.map((shape) => ({
    kind: "row",
    label: SHAPE_LABEL[shape],
    usable: !busy && range !== null && (!lane.step || shape === "stairs"),
    hint: range === null ? t("lane.shapeNoRange") : undefined,
    run: () => {
      if (!range) return;
      send({ type: "insertAutoShape", lane: lane.laneId, shape, start: range.start, end: range.end, rate: rateTicks(division), from: range.from, to: range.to });
    },
  }));
}

export function laneEntries(track: LaneOwner, lane: LaneView, busy: boolean, spot: LaneSpot): MenuEntry[] {
  const rates: MenuRow[] = SHAPE_RATES.map((division) => ({
    kind: "row",
    label: "lane.shapeRateValue",
    text: t("lane.shapeRateValue", { division }),
    usable: true,
    checked: shapeTool.division === division,
    run: () => (shapeTool.division = division),
  }));
  return [
    { kind: "row", label: "lane.curve", usable: spot.line !== null, run: () => {}, sub: spot.line ? curveRows(lane, spot.line, busy) : [] },
    { kind: "row", label: "lane.shape", usable: true, run: () => {}, sub: shapeRows(lane, spot.range, busy, shapeTool.division) },
    { kind: "row", label: "lane.shapeRate", usable: true, run: () => {}, sub: rates },
    { kind: "separator" },
    { kind: "row", label: "lane.delete", usable: !busy, run: () => send({ type: "deleteLane", home: trackHome(track.id), target: lane.target }) },
  ];
}

export function laneMenu(e: MouseEvent, track: LaneOwner, lane: LaneView, busy: boolean, spot: LaneSpot | null = null): void {
  const entries: MenuEntry[] = spot
    ? laneEntries(track, lane, busy, spot)
    : [{ kind: "row", label: "lane.delete", usable: !busy, run: () => send({ type: "deleteLane", home: trackHome(track.id), target: lane.target }) }];
  openContextMenu(e.clientX, e.clientY, entries);
}
