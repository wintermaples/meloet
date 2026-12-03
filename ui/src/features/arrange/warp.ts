// Warp of an audio clip (docs/architecture.md 27-6): where its audio is at a tick with the markers, and
// where its onsets are drawn. The map of the markers itself is `ui/src/time/warpMap.ts`. Knows neither the DOM nor Tauri.
//
// `clipFrameAt` (follow.ts) knows "the frame that would sound with no warp" at a tick; warp is laid over it.

import type { ClipView } from "../../bridge/types";
import type { ColorName } from "../../design/tokens";
import type { GlRect } from "../../gl/slot";
import { gridTick } from "../../time/bars";
import type { TempoMap } from "../../time/tempoMap";
import { atOf, srcAt, type Marker } from "../../time/warpMap";
import { tickToX, type View } from "../../geom/lanes";
import type { WaveArea } from "./audioClipGeom";
import { cachedSourceMap, clipFrameAt, clipTickAt, followClipOf, type FollowClip } from "../../model/follow";

export { atOf, besideOnset, srcAt, warpMoved, WARP_SPEED_MOST, type Marker, type WarpMove } from "../../time/warpMap";

/** The file frame (fractional) heard at song tick `tick`, with the warp. */
export const warpedFrameAt = (song: TempoMap, source: TempoMap | null, clip: FollowClip, markers: readonly Marker[], tick: number) =>
  srcAt(markers, clipFrameAt(song, source, clip, tick));

/** The song tick at which the audio of file frame `src` sounds, with the warp. */
export const warpedTickOf = (song: TempoMap, source: TempoMap | null, clip: FollowClip, markers: readonly Marker[], src: number) =>
  clipTickAt(song, source, clip, atOf(markers, src));

/** How near a grid line (in ticks) an onset must be to count as on it: a hundredth of a quarter note. */
export const ON_GRID_TICKS = 19;

/**
 * Whether `tick` is on a line of a grid of `grid` ticks. The lines are those of the piano roll and of 「頭を拍に寄せる」 in core:
 * counted again from the head of each time signature (`gridTick`).
 */
export const onGrid = (map: TempoMap, tick: number, grid: number) => Math.abs(tick - gridTick(map, tick, grid)) <= ON_GRID_TICKS;

/** The nearest line of a grid of `grid` ticks (as `onGrid`) when it is within `near` ticks, else `tick` itself. */
export function magnet(map: TempoMap, tick: number, grid: number, near: number): number {
  const line = gridTick(map, tick, grid);
  return Math.abs(line - tick) <= near ? line : tick;
}

/** An onset as it is drawn: its file frame and the x of its line. */
export interface OnsetMark {
  onset: number;
  x: number;
  onGrid: boolean;
}

/**
 * The onsets of a clip that sound inside it, with the x of each (`ticks` gives the song tick of a file frame, with the
 * warp: `warpedTickOf`). Only those inside the clip and the visible width.
 */
export function onsetMarks(map: TempoMap, v: View, onsets: readonly number[], tickOf: (src: number) => number, start: number, end: number, grid: number): OnsetMark[] {
  const out: OnsetMark[] = [];
  for (const onset of onsets) {
    const tick = tickOf(onset);
    if (tick < start || tick >= end) continue;
    const x = tickToX(v, tick);
    if (x < 0 || x > v.width) continue;
    out.push({ onset, x, onGrid: onGrid(map, tick, grid) });
  }
  return out;
}

/** What the formulas need of an audio clip: where its take is, and the map of the audio's own tempo (null: not following). */
export const timingOf = (clip: ClipView): FollowClip & { source: TempoMap | null } => ({ ...followClipOf(clip)!, source: cachedSourceMap(clip.audio!.sourceTempo) });

/** The marks of the audio clip `clip` for its `onsets`, with `markers` as its warp (its own, or those of a drag). */
export function clipOnsetMarks(map: TempoMap, v: View, clip: ClipView, onsets: readonly number[], markers: readonly Marker[], grid: number): OnsetMark[] {
  const timing = timingOf(clip);
  return onsetMarks(map, v, onsets, (src) => warpedTickOf(map, timing.source, timing, markers, src), clip.start, clip.end, grid);
}

/** The colors of an onset's line: on the beat, and off it (the proposal's mock: orange and white). */
export const MARK_ON: ColorName = "color.accent";
export const MARK_OFF: ColorName = "color.gray.10";

/** Adds the lines of `marks` (`hair` wide, over the height of the wave) to `out`. */
export function markRects(out: GlRect[], area: WaveArea, marks: readonly OnsetMark[], hair: number): void {
  for (const m of marks) {
    if (m.x < area.x0 || m.x > area.x1) continue;
    out.push({ x: Math.round(m.x), y: area.top, w: hair, h: area.bottom - area.top, color: m.onGrid ? MARK_ON : MARK_OFF });
  }
}

/** The mark whose line is nearest to `x`, within `reach` px. */
export function markAt(marks: readonly OnsetMark[], x: number, reach: number): OnsetMark | null {
  let best: OnsetMark | null = null;
  for (const m of marks) {
    if (Math.abs(m.x - x) <= reach && (best === null || Math.abs(m.x - x) < Math.abs(best.x - x))) best = m;
  }
  return best;
}
