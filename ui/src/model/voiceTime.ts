// The timing of a sung line (docs/architecture.md 27-15): what a drag of blobs left or right does to the
// warp markers of the take. Same arithmetic and same answers as `warp_shifted`, `blobs_shifted` and `warp_tidied` of
// crates/meloet-model/src/audio/timing.rs and warp.rs (matches ui/tests/fixtures/voice-time-table.json;
// ui/tests/features/pianoroll/voiceTiming.test.ts). Numbers only: knows neither clips nor the DOM.
//
// The rules: what moves is a frame of the file (the head of a blob, its end, or both by the same distance with every
// marker between); what holds is the head of the blob before the first moved frame and the head of the blob after the
// last one, and every marker that is there; no stretch goes past twice or half the speed, and everything that moves
// together stops together.

import { pinned, WARP_SPEED_MOST, type Marker } from "../time/warpMap";

/** The frames `from..to` of a blob. */
export type BlobSpan = readonly [from: number, to: number];

/** As `BlobPart` of the protocol. */
export type BlobPart = "whole" | "head" | "end";

const spansAreValid = (blobs: readonly BlobSpan[]) => blobs.every((b, i) => b[0] < b[1] && (i === 0 || blobs[i - 1]![1] <= b[0]));

/** `markers` with every marker whose `src` lies in one of `ranges` (both ends counted) moved by `d`, as far as it fits, and how far that was. */
export function warpShifted(markers: readonly Marker[], ranges: readonly BlobSpan[], pins: readonly number[], d: number): { markers: Marker[]; went: number } {
  const out = markers.map((m) => ({ ...m }));
  for (const r of ranges) {
    pinned(out, r[0]);
    pinned(out, r[1]);
  }
  for (const src of pins) pinned(out, src);
  const moves = (m: Marker) => ranges.some((r) => r[0] <= m.src && m.src <= r[1]);
  const most = WARP_SPEED_MOST;
  let lo = -Infinity;
  let hi = Infinity;
  for (const m of out) if (moves(m)) lo = Math.max(lo, -m.at);
  for (let i = 0; i + 1 < out.length; i++) {
    const a = out[i]!;
    const b = out[i + 1]!;
    const ds = b.src - a.src;
    const da = b.at - a.at;
    const least = Math.ceil(ds / most);
    const longest = ds * most;
    const [ma, mb] = [moves(a), moves(b)];
    if (!ma && mb) {
      lo = Math.max(lo, least - da);
      hi = Math.min(hi, longest - da);
    } else if (ma && !mb) {
      lo = Math.max(lo, da - longest);
      hi = Math.min(hi, da - least);
    }
  }
  // As Rust's `clamp(lo.min(0), hi.max(0))`; never −0.
  const went = Math.min(Math.max(hi, 0), Math.max(Math.min(lo, 0), d)) + 0;
  for (const m of out) if (moves(m)) m.at = Math.max(0, m.at + went);
  return { markers: out, went };
}

/** The heads that hold beside the frames `first..=last`. */
function headsBeside(blobs: readonly BlobSpan[], first: number, last: number): number[] {
  const out: number[] = [];
  for (let i = blobs.length - 1; i >= 0; i--) {
    if (blobs[i]![0] < first) {
      out.push(blobs[i]![0]);
      break;
    }
  }
  const after = blobs.find((b) => b[0] > last);
  if (after) out.push(after[0]);
  return out;
}

/**
 * The markers after the blobs `chosen` (indexes into `blobs`, in order) are dragged by `d` frames, not tidied, and how far
 * they went. null for blobs that cannot be blobs and an index that names none.
 */
export function blobsShifted(
  markers: readonly Marker[],
  blobs: readonly BlobSpan[],
  chosen: readonly number[],
  part: BlobPart,
  d: number,
): { markers: Marker[]; went: number } | null {
  const inOrder = chosen.every((c, i) => i === 0 || chosen[i - 1]! < c);
  if (!spansAreValid(blobs) || !inOrder || (chosen.length > 0 && chosen[chosen.length - 1]! >= blobs.length)) return null;
  const ranges: [number, number][] = [];
  let last: number | null = null;
  for (const i of chosen) {
    const b = blobs[i]!;
    // Chosen blobs next to each other move as one piece, with what lies between.
    if (part === "whole" && last !== null && last + 1 === i) ranges[ranges.length - 1]![1] = b[1];
    else if (part === "whole") ranges.push([b[0], b[1]]);
    else if (part === "head") ranges.push([b[0], b[0]]);
    else ranges.push([b[1], b[1]]);
    last = i;
  }
  const pins = ranges.flatMap((r) => headsBeside(blobs, r[0], r[1])).filter((p) => !ranges.some((r) => r[0] <= p && p <= r[1]));
  return warpShifted(markers, ranges, pins, d);
}

/** `markers` without those that say nothing (`warp_tidied`). */
export function warpTidied(markers: readonly Marker[]): Marker[] {
  const kept = markers.map((m) => ({ ...m }));
  const ownSpeed = (a: Marker, b: Marker) => b.src - a.src === b.at - a.at;
  const saysNothing = (i: number): boolean => {
    const m = kept[i]!;
    const prev = kept[i - 1];
    const next = kept[i + 1];
    if (!prev && !next) return m.src === m.at;
    if (!prev) return ownSpeed(m, next!);
    if (!next) return ownSpeed(prev, m);
    // Whole numbers of frames: the products stay exact far past any file's length.
    return BigInt(m.at - prev.at) * BigInt(next.src - prev.src) === BigInt(m.src - prev.src) * BigInt(next.at - prev.at);
  };
  for (;;) {
    const i = kept.findIndex((_, k) => saysNothing(k));
    if (i < 0) return kept;
    kept.splice(i, 1);
  }
}
