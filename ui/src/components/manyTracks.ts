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
