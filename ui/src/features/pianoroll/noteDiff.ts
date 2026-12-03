// Notes that go and notes that come, drawn over the shown take (also used by 「弾き直し」). Pure functions that do not know the DOM.
// A NoteDiff says which notes of the shown take go (drawn faint) and holds the notes that come as a small take of their own, read at song
// positions: a note that is new is a gray.10 frame with nothing inside, the same note at another place a dashed gray.10 frame, the same note
// with another strength a gray.10 frame over the note that is there. A picked note that comes has the face of a selected note.
// Who makes the diff decides what "comes" and "goes" mean: here, the other take of 「テイク N とくらべる」 (Rust pairs the notes; `diffOfTakes`).

import type { Command, ReplayView, TakeCompareView, TakeNotes } from "../../bridge";
import type { Batch } from "../../gl/batch";
import { rgb, type Rgb } from "../../gl/color";
import { HAIR } from "../../gl/paint";
import { eachNoteIn, noteEnd, noteStart, shownOf, type Shown } from "../../model/notes";
import { hitNote, notesInBox, type RollGeom } from "./geom";

/** A note only the other side has. */
export const COME_NEW = 1;
/** The same note at another place. */
export const COME_MOVED = 2;
/** The same note at the same place, with another strength. */
export const COME_CHANGED = 3;

export interface NoteDiff {
  /** The notes that come, and only they, as a take read at song positions. */
  coming: Shown;
  /** For each note of `coming`: COME_NEW, COME_MOVED or COME_CHANGED. */
  kinds: Uint8Array;
  /** For each note of `coming`: the name its maker knows it by (for compared takes: its index in the other take). */
  ids: Uint32Array;
  /** For each note of the shown take: 1 when it goes. Null when none goes. */
  goes: Uint8Array | null;
}

/** How much of a note that goes is left of its colors, over the ground (the mock's 「うすい音」). */
export const GOING_STRENGTH = 0.4;

/** `color` as it looks at GOING_STRENGTH over the note area's ground. */
export function goingColor(color: Rgb): Rgb {
  const ground = rgb("color.gray.1");
  const mix = (a: number, b: number) => b + (a - b) * GOING_STRENGTH;
  return [mix(color[0], ground[0]), mix(color[1], ground[1]), mix(color[2], ground[2])];
}

/** A take holding only the notes of `take` at `indexes` (in order), with no control points. */
function takeOf(take: TakeNotes, indexes: readonly number[]): TakeNotes {
  const n = indexes.length;
  const out: TakeNotes = {
    id: take.id,
    length: take.length,
    origin: 0,
    starts: new Uint32Array(n),
    lengths: new Uint32Array(n),
    keys: new Uint8Array(n),
    velocities: new Uint8Array(n),
    froms: new Uint32Array(n).fill(0xffffffff),
    controlTicks: new Uint32Array(0),
    controlKinds: new Uint8Array(0),
    controlNumbers: new Uint8Array(0),
    controlValues: new Int16Array(0),
  };
  indexes.forEach((i, k) => {
    out.starts[k] = take.starts[i]!;
    out.lengths[k] = take.lengths[i]!;
    out.keys[k] = take.keys[i]!;
    out.velocities[k] = take.velocities[i]!;
  });
  return out;
}

/**
 * The diff of 「テイク N とくらべる」: `compare` is Rust's pairing of the shown take (of `shownCount` notes) with `other`, a take of the
 * same clip. Notes only the other take has come as new, pairs that differ come as moved or changed, and notes only the shown take has go.
 */
export function diffOfTakes(
  compare: Pick<TakeCompareView, "offset" | "onlyMine" | "onlyTheirs" | "changed">,
  shownCount: number,
  other: TakeNotes,
  clip: { start: number; end: number },
): NoteDiff {
  const count = other.starts.length;
  const kind = new Uint8Array(count);
  for (const j of compare.onlyTheirs) if (j < count) kind[j] = COME_NEW;
  for (const p of compare.changed) if (p.theirs < count) kind[p.theirs] = p.moved ? COME_MOVED : COME_CHANGED;
  const indexes: number[] = [];
  for (let j = 0; j < count; j++) if (kind[j]) indexes.push(j);
  let goes: Uint8Array | null = null;
  for (const i of compare.onlyMine) {
    if (i >= shownCount) continue;
    goes ??= new Uint8Array(shownCount);
    goes[i] = 1;
  }
  return {
    coming: shownOf(takeOf(other, indexes), clip.start + compare.offset, { from: clip.start, to: clip.end }),
    kinds: Uint8Array.from(indexes, (j) => kind[j]!),
    ids: Uint32Array.from(indexes),
    goes,
  };
}

/** `shownCount` marks with a 1 at each of `indexes` (those past the end left out); null when none is marked. */
function marks(indexes: readonly number[], shownCount: number): Uint8Array | null {
  let goes: Uint8Array | null = null;
  for (const i of indexes) {
    if (i >= shownCount) continue;
    goes ??= new Uint8Array(shownCount);
    goes[i] = 1;
  }
  return goes;
}

const NO_NOTES: readonly number[] = [];

/**
 * The diff of 「弾き直し」: Rust says which notes of the shown take (of `shownCount` notes) what was played replaces
 * (`goes`) and the notes that come in their place (`comes`, at song positions, in order of start). Every note that comes is new.
 */
export function diffOfReplay(replay: Pick<ReplayView, "goes" | "comes">, shownCount: number): NoteDiff {
  const n = replay.comes.length;
  const take = takeOf(EMPTY_TAKE, NO_NOTES);
  take.starts = Uint32Array.from(replay.comes, (c) => c.start);
  take.lengths = Uint32Array.from(replay.comes, (c) => c.length);
  take.keys = Uint8Array.from(replay.comes, (c) => c.key);
  take.velocities = Uint8Array.from(replay.comes, (c) => c.velocity);
  take.froms = new Uint32Array(n).fill(0xffffffff);
  return {
    coming: shownOf(take, 0),
    kinds: new Uint8Array(n).fill(COME_NEW),
    ids: Uint32Array.from(replay.comes, (_, k) => k),
    goes: marks(replay.goes, shownCount),
  };
}

/** The diff while recording with 「弾き直し」: the notes at `going` go; the notes that come are the live notes, drawn by the roll as always. */
export function diffOfGoing(going: readonly number[], shownCount: number): NoteDiff | null {
  const goes = marks(going, shownCount);
  return goes ? { coming: shownOf(takeOf(EMPTY_TAKE, NO_NOTES), 0), kinds: new Uint8Array(0), ids: new Uint32Array(0), goes } : null;
}

const EMPTY_TAKE: TakeNotes = {
  id: 0,
  length: 0,
  origin: 0,
  starts: new Uint32Array(0),
  lengths: new Uint32Array(0),
  keys: new Uint8Array(0),
  velocities: new Uint8Array(0),
  froms: new Uint32Array(0),
  controlTicks: new Uint32Array(0),
  controlKinds: new Uint8Array(0),
  controlNumbers: new Uint8Array(0),
  controlValues: new Int16Array(0),
};

/** How many notes differ (「違う音 N 個」). */
export const differCount = (c: Pick<TakeCompareView, "onlyMine" | "onlyTheirs" | "changed">) => c.onlyMine.length + c.onlyTheirs.length + c.changed.length;

/** The id of the note that comes under (x, y), or null. Of two, the one drawn later. */
export function comingAt(d: NoteDiff, g: RollGeom, x: number, y: number): number | null {
  const hit = hitNote(d.coming, g, x, y, 0);
  return hit ? d.ids[hit.note]! : null;
}

/** The ids of the notes that come touched by the box (CSS px, in any direction). */
export function comingInBox(d: NoteDiff, g: RollGeom, ax: number, ay: number, bx: number, by: number): number[] {
  return notesInBox(d.coming, g, ax, ay, bx, by).map((k) => d.ids[k]!);
}

/** `picked` with `id` put in or taken out. */
export function togglePicked(picked: readonly number[], id: number): number[] {
  return picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id].sort((a, b) => a - b);
}

/** 「こちらをもらう」: the selected notes of the shown take and the picked notes that come. Null with neither. */
export function takeFromTakeCommand(take: number, other: number, mine: readonly number[], theirs: readonly number[]): Command | null {
  if (mine.length === 0 && theirs.length === 0) return null;
  return { type: "takeFromTake", take, other, mine: [...mine], theirs: [...theirs] };
}

/** The rows of 「真ん中をとる…」: every take of the clip by number, taken (checked) unless it is in `left`. */
export function medianRows(takes: number, left: readonly number[]): { number: number; checked: boolean }[] {
  return Array.from({ length: takes }, (_, i) => ({ number: i + 1, checked: !left.includes(i + 1) }));
}

/** 「真ん中をとる」 of the takes not in `left`. Null with fewer than two. */
export function medianTakeCommand(take: number, takes: number, left: readonly number[]): Command | null {
  const numbers = medianRows(takes, left)
    .filter((r) => r.checked)
    .map((r) => r.number);
  return numbers.length < 2 ? null : { type: "medianTake", take, numbers };
}

/** The lengths of a dash and of the gap after it, in device pixels. */
const DASH = 3 * HAIR;
const GAP = 2 * HAIR;

function solidFrame(out: Batch, x0: number, y0: number, x1: number, y1: number, c: Rgb): void {
  out.rect(x0, y0, x1, y0 + HAIR, c);
  out.rect(x0, y1 - HAIR, x1, y1, c);
  out.rect(x0, y0, x0 + HAIR, y1, c);
  out.rect(x1 - HAIR, y0, x1, y1, c);
}

function dashedFrame(out: Batch, x0: number, y0: number, x1: number, y1: number, c: Rgb): void {
  for (let x = x0; x < x1; x += DASH + GAP) {
    const e = Math.min(x1, x + DASH);
    out.rect(x, y0, e, y0 + HAIR, c);
    out.rect(x, y1 - HAIR, e, y1, c);
  }
  out.rect(x0, y0, x0 + HAIR, y1, c);
  out.rect(x1 - HAIR, y0, x1, y1, c);
}

/**
 * The notes that come, over the notes of the shown take. `rectOf` gives the place of a note in the picture (device pixels; the same
 * place a note of the shown take would have), or null when it is out of view; ticks [from, to) are in view.
 */
export function paintComing(
  out: Batch,
  d: NoteDiff,
  picked: ReadonlySet<number> | null,
  from: number,
  to: number,
  rectOf: (start: number, end: number, key: number) => { x0: number; y0: number; x1: number; y1: number } | null,
): void {
  const n = d.coming;
  const line = rgb("color.gray.10");
  eachNoteIn(n, from, to, (k) => {
    const q = rectOf(noteStart(n, k), noteEnd(n, k), n.take.keys[k]!);
    if (!q) return;
    if (picked?.has(d.ids[k]!)) {
      out.rect(q.x0, q.y0, q.x1, q.y1, line);
      solidFrame(out, q.x0, q.y0, q.x1, q.y1, rgb("color.accent.ink"));
    } else if (d.kinds[k] === COME_MOVED) dashedFrame(out, q.x0, q.y0, q.x1, q.y1, line);
    else solidFrame(out, q.x0, q.y0, q.x1, q.y1, line);
  });
}
