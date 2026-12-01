// The section lane (spec 3, round 14 K1). No DOM: where a dragged box may go, the intent of a drag, the row of 「並べかえの試し聞き」
// and where the play line is while another order is heard. The rules of the sections themselves are Rust's (meloet-model
// sections/arranged.rs).

import type { Command, HeardPieceView, SectionBoxView, Telemetry } from "../../bridge";

/** A place a box can be dropped: the head of the box `before`, or after the last box (`null`). */
export interface DropPlace {
  before: number | null;
  tick: number;
}

/** The places between the boxes that are heads of bars (Rust takes no other): the head of a box that can move, or that follows one, and
 * the end of the last box when that one can move. */
export function dropPlaces(boxes: readonly SectionBoxView[]): DropPlace[] {
  const places: DropPlace[] = [];
  boxes.forEach((b, i) => {
    if (b.bars !== null || (i > 0 && boxes[i - 1]!.bars !== null)) places.push({ before: b.marker, tick: b.from });
  });
  const last = boxes.at(-1);
  if (last && last.bars !== null) places.push({ before: null, tick: last.to });
  return places;
}

/** The place nearest to `tick`; `null` with none. */
export function dropAt(places: readonly DropPlace[], tick: number): DropPlace | null {
  let best: DropPlace | null = null;
  for (const p of places) if (!best || Math.abs(p.tick - tick) < Math.abs(best.tick - tick)) best = p;
  return best;
}

/** The intent of a box dropped at `place`; `null` when nothing would change (a move to where it is) or the box cannot move. */
export function moveCommand(box: SectionBoxView, place: DropPlace | null, copy: boolean): Command | null {
  if (!place || box.bars === null) return null;
  if (!copy && place.tick >= box.from && place.tick <= box.to) return null;
  return { type: "moveSection", marker: box.marker, before: place.before, copy };
}

/** The CSS color of a box's mark: its track color, or gray.7 with none. */
export function boxColor(color: number | null): string {
  return color === null ? "var(--color-gray-7)" : `var(--color-track-${((color - 1) % 5) + 1})`;
}

// ---- 「並べかえの試し聞き」: the row (only the screen holds it) ----

/** One box of the row: a section, `times` times in a row. */
export interface OrderEntry {
  marker: number;
  times: number;
}

/** The most times one entry repeats. */
export const TIMES_MAX = 16;

/** The row a song starts with: its sections as they are. */
export function orderOf(boxes: readonly SectionBoxView[]): OrderEntry[] {
  return boxes.map((b) => ({ marker: b.marker, times: 1 }));
}

/** The row of an order as the intents take it: a section that comes several times in a row is one entry. */
export function entriesOf(order: readonly number[]): OrderEntry[] {
  const out: OrderEntry[] = [];
  for (const marker of order) {
    const last = out.at(-1);
    if (last && last.marker === marker && last.times < TIMES_MAX) last.times += 1;
    else out.push({ marker, times: 1 });
  }
  return out;
}

/** The order as the intents take it: every entry `times` times. */
export function flatOrder(entries: readonly OrderEntry[]): number[] {
  return entries.flatMap((e) => Array.from({ length: e.times }, () => e.marker));
}

/** Which entry of the row the `index`-th of the flat order is; -1 past the end. */
export function entryOfFlat(entries: readonly OrderEntry[], index: number): number {
  let n = 0;
  for (let i = 0; i < entries.length; i++) {
    n += entries[i]!.times;
    if (index < n) return i;
  }
  return -1;
}

/** Where the flat order starts for entry `entry`. */
export function flatStart(entries: readonly OrderEntry[], entry: number): number {
  return entries.slice(0, entry).reduce((n, e) => n + e.times, 0);
}

/** The row is the song as it is: 「この順にする」 would change nothing. */
export function sameOrder(boxes: readonly SectionBoxView[], entries: readonly OrderEntry[]): boolean {
  const flat = flatOrder(entries);
  return flat.length === boxes.length && flat.every((m, i) => boxes[i]!.marker === m);
}

/** The row without the entries whose section is gone (a step in between). */
export function pruned(entries: readonly OrderEntry[], boxes: readonly SectionBoxView[]): OrderEntry[] {
  return entries.filter((e) => boxes.some((b) => b.marker === e.marker));
}

/** The row can be heard and made the song: it has an entry, not more than `max` in all, and every box of the song can move. */
export function orderUsable(boxes: readonly SectionBoxView[], entries: readonly OrderEntry[], max: number): boolean {
  const n = entries.reduce((sum, e) => sum + e.times, 0);
  return n > 0 && n <= max && boxes.length > 0 && boxes.every((b) => b.bars !== null);
}

/** The row with entry `at` moved by `by` places (kept inside the row). */
export function movedEntry(entries: readonly OrderEntry[], at: number, by: number): OrderEntry[] {
  const to = Math.min(entries.length - 1, Math.max(0, at + by));
  if (at < 0 || at >= entries.length || to === at) return [...entries];
  const out = [...entries];
  const [e] = out.splice(at, 1);
  out.splice(to, 0, e!);
  return out;
}

/** The row with entry `at` repeated `by` more (or fewer) times: from 1 to `TIMES_MAX`. */
export function retimed(entries: readonly OrderEntry[], at: number, by: number): OrderEntry[] {
  return entries.map((e, i) => (i === at ? { ...e, times: Math.min(TIMES_MAX, Math.max(1, e.times + by)) } : e));
}

// ---- While another order is heard: the position is counted in what is heard ----

function pieceAt(pieces: readonly HeardPieceView[], tick: number): HeardPieceView | null {
  let found: HeardPieceView | null = null;
  for (const p of pieces) if (p.at <= tick) found = p;
  return found ?? pieces[0] ?? null;
}

/** The tick of the song that sounds at `tick` of what is heard. */
export function songTick(pieces: readonly HeardPieceView[], tick: number): number {
  const p = pieceAt(pieces, tick);
  if (!p) return tick;
  const at = p.from + (tick - p.at);
  return p.to === null ? at : Math.min(at, p.to);
}

/** Which entry of the order asked for sounds at `tick` of what is heard; `null` before the first box and after the last. */
export function heardEntry(pieces: readonly HeardPieceView[], tick: number): number | null {
  return pieceAt(pieces, tick)?.entry ?? null;
}

/** The telemetry with the position as a place of the song, so that the play line and the numbers show where the sound is from. */
export function asSong(t: Telemetry, pieces: readonly HeardPieceView[] | null): Telemetry {
  const p = t.position;
  if (!pieces || !p || p.state !== "playing") return t;
  return { ...t, position: { ...p, tick: songTick(pieces, p.tick) } };
}
