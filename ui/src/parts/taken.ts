// What an action that lasts (a drag, a wheel turn made a step later, a typed box, an open menu) acts on: read once when it
// begins, so that its intent never names what the part shows by the time it ends (undo brings its own selection back, the AI
// link changes things at any time).

export interface Taken<T> {
  /** What was read when the action began. The intent is built from this only. */
  readonly at: T;
  /** Whether `read` still gives the same; false once the part shows another one. */
  still(): boolean;
}

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function taken<T>(read: () => T, same: (a: T, b: T) => boolean = sameJson): Taken<T> {
  const at = read();
  return { at, still: () => same(at, read()) };
}
