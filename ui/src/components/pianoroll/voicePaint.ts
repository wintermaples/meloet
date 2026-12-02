// The voice of a vocal clip on the note area's canvas (round 13, V5; no region of its own): the blobs as notes on
// the key rows, and the pitch as a thin gray.8 line. Does not know the DOM. Coordinates are screen pixels of the
// region's canvas, as in paint.ts.
// A blob is a note at its pitch: in the middle of a key's row when it is on the note, between two rows when it is not.
// A chosen blob is gray.10, as a chosen note. Where a moved blob was sung is a gray.7 border, as the position of a
// note before aligning; while blobs are dragged up or down, where they were is an accent border, as for notes.
// The line is the pitch as it will sound: inside a blob, with the blob's move and with its wobble flattened.
// Round 14 R4: a blob is drawn where the take's warp markers put it; the gray.7 border is where it was sung, in pitch
// and in time. While blobs are dragged to the side, `layout` is the voice placed with the drag's markers and `before`
// the voice as it is: where the dragged blobs were before the drag is the gray.7 border, and their border of where
// they were sung is left out until the drag ends, so one gray.7 border belongs to each dragged blob.

import { rgb } from "../../gl/color";
import type { Batch } from "../../gl/batch";
import { HAIR, type Box } from "../../gl/paint";
import type { ColorName } from "../../design/tokens";
import { DRAW_VELOCITY, type RollGeom } from "./geom";
import { paintNote, type RollSizes } from "./paint";
import { fixedNote, movedCents, type VoiceLayout, type VoiceMoving } from "./voice";

export interface VoicePicture {
  g: RollGeom;
  sizes: RollSizes;
  layout: VoiceLayout;
  /** The chosen blobs, by their names. */
  selected: ReadonlySet<number>;
  /** The blobs being dragged (or sent and not here yet), and how far. */
  moving: VoiceMoving | null;
  /** The blobs of `moving` are still held: where they were is framed. */
  dragging: boolean;
  /** A drag in time is held: the voice before it, and the blobs that are dragged. */
  before?: { layout: VoiceLayout; froms: ReadonlySet<number> } | null;
}

const LINE: ColorName = "color.gray.8";
/** Where a blob was sung, and where a blob dragged to the side was before the drag. */
const WAS: ColorName = "color.gray.7";

function frame(out: Batch, x0: number, y0: number, x1: number, y1: number, color: ColorName): void {
  const c = rgb(color);
  const a = Math.round(x0) + HAIR;
  const b = Math.max(a + 2 * HAIR, Math.round(x1) - HAIR);
  out.rect(a, y0, b, y0 + HAIR, c);
  out.rect(a, y1 - HAIR, b, y1, c);
  out.rect(a, y0, a + HAIR, y1, c);
  out.rect(b - HAIR, y0, b, y1, c);
}

/** The first point of the line at or after `tick`. */
function firstPointFrom(ticks: Float64Array, tick: number): number {
  let lo = 0;
  let hi = ticks.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (ticks[mid]! < tick) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** A line from (xa, ya) to (xb, yb), xa ≤ xb, as rectangles one pixel thick. */
function segment(out: Batch, xa: number, ya: number, xb: number, yb: number, c: ReturnType<typeof rgb>): void {
  const x0 = Math.round(xa);
  const x1 = Math.max(x0, Math.round(xb));
  const y0 = Math.round(ya);
  const y1 = Math.round(yb);
  if (x1 === x0 || y0 === y1) {
    out.rect(x0, Math.min(y0, y1), x1 + HAIR, Math.max(y0, y1) + HAIR, c);
    return;
  }
  // Half of the way at the first height, then up or down, then the rest at the second.
  const mid = Math.round((x0 + x1) / 2);
  out.rect(x0, y0, mid, y0 + HAIR, c);
  out.rect(mid, Math.min(y0, y1), mid + HAIR, Math.max(y0, y1) + HAIR, c);
  out.rect(mid, y1, x1 + HAIR, y1 + HAIR, c);
}

export function paintVoice(out: Batch, box: Box, p: VoicePicture, dpr: number): void {
  const { g, sizes, layout } = p;
  const rowH = g.rowH * dpr;
  const ppt = g.ppt * dpr;
  const X = (tick: number) => box.x0 + (tick - g.scrollTick) * ppt;
  const mid = (note: number) => box.y0 + (g.topKey - note) * rowH + rowH / 2;
  const noteH = Math.round(sizes.noteH * dpr);
  const edge = Math.round(sizes.edge * dpr);
  const top = (note: number) => Math.round(mid(note) - noteH / 2);
  const from = g.scrollTick;
  const to = g.scrollTick + g.width / g.ppt;

  for (const b of layout.blobs) {
    if (b.end < from || b.start > to) continue;
    const cents = movedCents(b, p.moving);
    const y = top(b.sung + cents / 100);
    const movedInTime = Math.abs(X(b.sungStart) - X(b.start)) >= 1 || Math.abs(X(b.sungEnd) - X(b.end)) >= 1;
    const dragged = p.before?.froms.has(b.from) ?? false;
    if ((cents !== 0 || movedInTime) && b.sungEnd > b.sungStart && !dragged) frame(out, X(b.sungStart), top(b.sung), X(b.sungEnd), top(b.sung) + noteH, WAS);
    if (y > box.y1 || y + noteH < box.y0) continue;
    paintNote(out, X(b.start), X(b.end), y, noteH, edge, p.selected.has(b.from) ? "selected" : DRAW_VELOCITY);
  }
  if (p.moving && p.dragging) {
    for (const b of layout.blobs) {
      if (!p.moving.froms.has(b.from) || b.end < from || b.start > to || movedCents(b, p.moving) === b.cents) continue;
      const y = top(b.sung + b.cents / 100);
      frame(out, X(b.start), y, X(b.end), y + noteH, "color.accent.ink");
    }
  }

  if (p.before) {
    for (const b of p.before.layout.blobs) {
      if (!p.before.froms.has(b.from) || b.end < from || b.start > to) continue;
      const y = top(b.sung + b.cents / 100);
      frame(out, X(b.start), y, X(b.end), y + noteH, WAS);
    }
  }

  const c = rgb(LINE);
  const { lineTicks, lineNotes, lineBlobs } = layout;
  let px = 0;
  let py = Number.NaN;
  for (let i = Math.max(0, firstPointFrom(lineTicks, from) - 1); i < lineTicks.length; i++) {
    const tick = lineTicks[i]!;
    const note = lineNotes[i]!;
    if (Number.isNaN(note)) {
      py = Number.NaN;
      if (tick > to) break;
      continue;
    }
    const owner = lineBlobs[i]!;
    const x = X(tick);
    const y = mid(fixedNote(note, owner < 0 ? null : layout.blobs[owner]!, p.moving));
    if (!Number.isNaN(py)) segment(out, px, py, x, y, c);
    px = x;
    py = y;
    if (tick > to) break;
  }
}
