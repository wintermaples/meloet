// Round 14 E11: 「タイミングのクセ」 of the quantize panel (spec 3, round 14 E11). Rust measures the habit
// (`PianoRollView.habit`); this lays its cells out as the columns of the chart and words the cell that is read out.

import type { HabitCellView, HabitChartView } from "../../bridge";
import { t } from "../../text";

/** A part of the chart's box, in percent of its height. */
export interface Span {
  top: number;
  height: number;
}

export interface HabitColumn {
  cell: HabitCellView;
  /** In percent of the chart's width. */
  left: number;
  width: number;
  /** From the line in the middle to where the notes usually are; later is up. */
  bar: Span;
  /** The spread around that place. */
  whisker: Span;
  /** The quantize keeps this cell's habit. */
  kept: boolean;
}

/** How many ticks half the chart's height shows: the farthest any cell reaches, and never so few that a few ticks look large. */
export function habitScale(chart: HabitChartView): number {
  return Math.max(chart.step / 8, 1, ...chart.cells.map((c) => Math.abs(c.middle) + c.spread));
}

function span(from: number, to: number, scale: number): Span {
  const y = (ticks: number) => Math.min(100, Math.max(0, 50 - (ticks / scale) * 50));
  const top = y(Math.max(from, to));
  return { top, height: y(Math.min(from, to)) - top };
}

export function habitColumns(chart: HabitChartView): HabitColumn[] {
  const scale = habitScale(chart);
  return chart.cells.map((cell) => {
    const left = (cell.at / chart.bar) * 100;
    return {
      cell,
      left,
      width: Math.min((chart.step / chart.bar) * 100, 100 - left),
      bar: span(0, cell.middle, scale),
      whisker: span(cell.middle - cell.spread, cell.middle + cell.spread, scale),
      kept: cell.kept !== 0,
    };
  });
}

/** Where the lines between the beats are, in percent of the chart's width. */
export function habitBeatLines(chart: HabitChartView): number[] {
  const lines: number[] = [];
  for (let at = chart.beat; at < chart.bar; at += chart.beat) lines.push((at / chart.bar) * 100);
  return lines;
}

/** The cell read out while the pointer is on none: the strongest habit kept, else the cell farthest from its line. */
export function habitMainCell(chart: HabitChartView): HabitCellView | null {
  let best: HabitCellView | null = null;
  const weight = (c: HabitCellView) => [Math.abs(c.kept), Math.abs(c.middle)] as const;
  for (const c of chart.cells) {
    if (best === null) {
      best = c;
      continue;
    }
    const [k, m] = weight(c);
    const [bk, bm] = weight(best);
    if (k > bk || (k === bk && m > bm)) best = c;
  }
  return best;
}

function ms(ticks: number, chart: HabitChartView): string {
  return String(Math.round((ticks * chart.tickNanos) / 1e6));
}

/** The three rows under the chart for `cell`. */
export function habitReadout(chart: HabitChartView, cell: HabitCellView): { place: string; verdict: string; usual: string; spread: string } {
  const beat = Math.round((cell.at / chart.beat + 1) * 100) / 100;
  const far = Math.abs(cell.middle);
  return {
    place: t("habit.place", { beat: String(beat), hits: String(cell.hits) }),
    verdict: t(cell.kept !== 0 ? "habit.kept" : "habit.fixed"),
    usual:
      cell.middle === 0
        ? t("habit.onIt")
        : t("habit.offset", { ticks: String(far), ms: ms(far, chart), side: t(cell.middle > 0 ? "habit.late" : "habit.early") }),
    spread: t("habit.spreadValue", { ticks: String(cell.spread), ms: ms(cell.spread, chart) }),
  };
}
