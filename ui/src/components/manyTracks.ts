// Songs of more tracks than the speed is promised for (docs/architecture.md 27-1): the mixer and the arrange build only
// the strips and rows near the view. Up to MANY_TRACKS every strip and row is built, as before.

export const MANY_TRACKS = 128;

/** One item built in its place, or a run of items left out (the page puts one empty box as wide as them). */
export type Run<T> = { kind: "one"; at: number; item: T } | { kind: "gap"; at: number; count: number };

/** The items from `from` to `to` (not included) and those at the places in `keep`, in order, with a gap for each run between them. */
export function runsNear<T>(items: readonly T[], from: number, to: number, keep: readonly number[]): Run<T>[] {
  const built = new Set<number>();
  for (let i = Math.max(0, from); i < Math.min(items.length, to); i++) built.add(i);
  for (const i of keep) if (i >= 0 && i < items.length) built.add(i);
  const out: Run<T>[] = [];
  let next = 0;
  for (const i of [...built].sort((a, b) => a - b)) {
    if (i > next) out.push({ kind: "gap", at: next, count: i - next });
    out.push({ kind: "one", at: i, item: items[i]! });
    next = i + 1;
  }
  if (next < items.length) out.push({ kind: "gap", at: next, count: items.length - next });
  return out;
}

/** The items, `pitch` apart from 0, that a view `width` wide at `left` shows, with `extra` more on each side. */
export function inView(left: number, width: number, pitch: number, count: number, extra: number): { from: number; to: number } {
  const p = Math.max(1, pitch);
  return {
    from: Math.min(count, Math.max(0, Math.floor(left / p) - extra)),
    to: Math.min(count, Math.max(0, Math.ceil((left + Math.max(0, width)) / p) + extra)),
  };
}

/**
 * `runsNear`, giving an item that is at the same place as the last time the entry it had then (`kept` holds them): a strip
 * or row that stays built keeps its entry, so nothing in it is worked out again when the view moves.
 */
export function runsKept<T extends object>(items: readonly T[], from: number, to: number, keep: readonly number[], kept: WeakMap<T, Run<T>>): Run<T>[] {
  return runsNear(items, from, to, keep).map((r) => {
    if (r.kind === "gap") return r;
    const had = kept.get(r.item);
    if (had && had.at === r.at) return had;
    kept.set(r.item, r);
    return r;
  });
}

// Track rows with what goes with them (the folder rows above, the bands and lanes below; automation/autoGeom.ts): row `i`
// spans from `bottoms[i - 1]` (0 for the first) to `bottoms[i]`.

/** The rows from `from` to `to` (not included) whose spans meet [y0, y1). */
export function spansMeeting(bottoms: readonly number[], y0: number, y1: number): { from: number; to: number } {
  let lo = 0;
  let hi = bottoms.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (bottoms[mid]! <= y0) lo = mid + 1;
    else hi = mid;
  }
  const from = lo;
  hi = bottoms.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if ((mid > 0 ? bottoms[mid - 1]! : 0) < y1) lo = mid + 1;
    else hi = mid;
  }
  return { from, to: Math.max(from, lo) };
}

/** The height of the spans of `count` rows from `at`. */
export const spansHeight = (bottoms: readonly number[], at: number, count: number) =>
  count <= 0 ? 0 : bottoms[at + count - 1]! - (at > 0 ? bottoms[at - 1]! : 0);

/** The items by a key, in their order (each row takes its own from it, not by going over all the items). */
export function byKey<T, K>(items: readonly T[], key: (item: T) => K): Map<K, T[]> {
  const out = new Map<K, T[]>();
  for (const item of items) {
    const k = key(item);
    const list = out.get(k);
    if (list) list.push(item);
    else out.set(k, [item]);
  }
  return out;
}

/** The row whose span holds y: the first above the top, the last below the bottom (-1 with no rows). */
export function spanAt(bottoms: readonly number[], y: number): number {
  let lo = 0;
  let hi = bottoms.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (bottoms[mid]! <= y) lo = mid + 1;
    else hi = mid;
  }
  return hi;
}
