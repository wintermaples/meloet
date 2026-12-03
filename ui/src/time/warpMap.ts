// The map the warp markers of an audio clip make, and a dragged marker (docs/architecture.md 27-6).
// Same arithmetic and same answers as `WarpMap` and `warp_moved` in crates/meloet-model/src/audio/warp.rs (matches
// ui/tests/fixtures/warp-table.json; ui/tests/features/arrange/warp.test.ts). Numbers only: knows neither clips nor the DOM.
//
// A marker `{src, at}`, in file frames, says: the audio of frame `src` sounds at the moment frame `at` would sound with
// no warp. Straight lines between the markers; the file's own speed before the first and after the last.

/** As `WarpMarkerView`. */
export interface Marker {
  src: number;
  at: number;
}

/** The most a stretch between two markers is faster or slower than the file (`WARP_SPEED_MOST`). */
export const WARP_SPEED_MOST = 2;

function along(markers: readonly Marker[], x: number, from: "at" | "src", to: "at" | "src"): number {
  const n = markers.length;
  if (n === 0) return x;
  const first = markers[0]!;
  const last = markers[n - 1]!;
  if (x <= first[from]) return first[to] + (x - first[from]);
  if (x >= last[from]) return last[to] + (x - last[from]);
  // The first marker past `x`: there is one, and one before it.
  let lo = 1;
  let hi = n - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (markers[mid]![from] <= x) lo = mid + 1;
    else hi = mid;
  }
  const a = markers[lo - 1]!;
  const b = markers[lo]!;
  return a[to] + ((x - a[from]) * (b[to] - a[to])) / (b[from] - a[from]);
}

/** The frame that sounds at the moment `at` would sound with no warp. */
export const srcAt = (markers: readonly Marker[], at: number) => along(markers, at, "at", "src");

/** The moment the audio of frame `src` sounds, as the frame that would sound then with no warp. */
export const atOf = (markers: readonly Marker[], src: number) => along(markers, src, "src", "at");

/** One marker dragged: the audio of `src` is to sound at `at`; `before` and `after` stay where they sound now. */
export interface WarpMove {
  src: number;
  at: number;
  before: number;
  after: number;
}

/** `markers` with a marker at `src` wherever the audio of `src` sounds now (`pinned` of the model). */
export function pinned(markers: Marker[], src: number): void {
  let i = 0;
  while (i < markers.length && markers[i]!.src < src) i++;
  if (markers[i]?.src === src) return;
  markers.splice(i, 0, { src, at: Math.max(0, Math.round(atOf(markers, src))) });
}

/**
 * The markers after `mv`: `before` and `after` are held where they sound now, and `src` goes to `at`, as far as the audio
 * beside it is stretched to no more than twice or half its speed. null where the move cannot be.
 */
export function warpMoved(markers: readonly Marker[], mv: WarpMove): Marker[] | null {
  if (!(mv.before < mv.src && mv.src < mv.after)) return null;
  const out = markers.map((m) => ({ ...m }));
  for (const src of [mv.before, mv.src, mv.after]) pinned(out, src);
  const i = out.findIndex((m) => m.src === mv.src);
  const prev = out[i - 1];
  const next = out[i + 1];
  const own = out[i];
  if (!prev || !next || !own || !(prev.at < own.at && own.at < next.at)) return null;
  const d1 = mv.src - prev.src;
  const d2 = next.src - mv.src;
  const most = WARP_SPEED_MOST;
  const lo = Math.min(own.at, Math.max(prev.at + Math.ceil(d1 / most), Math.max(0, next.at - d2 * most)));
  const hi = Math.max(own.at, Math.min(prev.at + d1 * most, Math.max(0, next.at - Math.ceil(d2 / most))));
  own.at = Math.min(hi, Math.max(lo, mv.at));
  return out;
}

/** The onsets beside `onset` in `onsets` (in order): the ends of the take where there is none. null when it is no onset. */
export function besideOnset(onsets: readonly number[], onset: number, firstFrame: number, frames: number): { before: number; after: number } | null {
  const i = onsets.indexOf(onset);
  if (i < 0) return null;
  return { before: onsets[i - 1] ?? firstFrame, after: onsets[i + 1] ?? firstFrame + frames };
}
