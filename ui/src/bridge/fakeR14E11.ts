// The fake's part of round 14 E11, a quantize that keeps the habit. The fake measures nothing: while 「クセを残す」 is on,
// `pianoRoll.habit.chart` is a made chart (eighths in 4/4 at 120, beats 2 and 4 late), and a quantize moves the notes as before.

import type { Command, HabitChartView, HabitView } from "./types";

export function fakeHabit(): HabitView {
  return { keep: false, chart: null };
}

export function fakeHabitChart(): HabitChartView {
  const cells: [middle: number, spread: number, kept: number][] = [
    [2, 9, 0],
    [-6, 14, 0],
    [58, 12, 58],
    [4, 16, 0],
    [-3, 8, 0],
    [-21, 10, -21],
    [61, 11, 61],
    [-5, 13, 0],
  ];
  return {
    bar: 7680,
    beat: 1920,
    step: 960,
    tickNanos: 260_417,
    minHits: 4,
    cells: cells.map(([middle, spread, kept], i) => ({ at: i * 960, hits: 8, middle, spread, kept })),
  };
}

/** `shown`: the piano roll shows a clip that has notes. */
export function reduceHabit(habit: HabitView, command: Command, shown: boolean): HabitView {
  if (command.type !== "setKeepHabit") return habit;
  return { keep: command.keep, chart: command.keep && shown ? fakeHabitChart() : null };
}
