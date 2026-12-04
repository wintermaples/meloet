// The notes of takes that a band draws besides the shown take, fetched and kept (no drawing): the arrange's clips, and the
// other tracks' clips and the compared take of the piano roll. Each band makes its own book, which lives as long as it.
//
// A clip whose take was replaced (an edit of notes) is drawn from the take it drew last until the new one's notes are
// here (`takeFor`), so the clip does not go empty for the frames between (docs/architecture.md 16).

import { untrack } from "svelte";
import { peekTakeNotes, takeNotes, type ClipView, type TakeNotes } from "../bridge";
import { current } from "./app.svelte";

/** How long a take that was replaced is still drawn while the next one does not come. */
export const HOLD_MS = 500;

/** A take where a clip draws it: tick 0 of the take is at `start + takeOffset`, and only [start, end) is drawn. */
export interface ClipTake {
  readonly take: TakeNotes;
  readonly start: number;
  readonly end: number;
  readonly takeOffset: number;
}

interface Drawn extends ClipTake {
  /** The take the clip waits for (0: `take` is the clip's own), and since when (ms). */
  want: number;
  since: number;
  round: number;
}

type Place = Pick<ClipView, "id" | "takeId" | "start" | "end" | "takeOffset">;

/**
 * The notes of takes, fetched once and then kept by id (`takeOf`); `takeVersion` goes up when one arrives, and when a
 * clip stops being drawn from the take before. Made while a part is set up (it follows the song with an $effect).
 */
export function takeNotesBook() {
  let takeVersion = $state(0);
  const asked = new Set<number>();
  /** Takes Rust refused for the song section `refusedOf` (its answer is made from the song): not asked again until it changes. */
  const refused = new Set<number>();
  let refusedOf: unknown = null;
  const songNow = () => untrack(() => current.state?.song ?? null);
  /** What each clip (by id) drew last. Only an entry that waits holds a take the song no longer uses, and it ends by HOLD_MS. */
  const drawn = new Map<number, Drawn>();
  let serial: number | null = null;
  let round = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;

  function takeOf(id: number): TakeNotes | undefined {
    const had = peekTakeNotes(id);
    if (had || asked.has(id)) return had;
    const song = songNow();
    if (song !== refusedOf) {
      refused.clear();
      refusedOf = song;
    }
    if (refused.has(id)) return undefined;
    asked.add(id);
    try {
      // Remove from asked when it arrives (so it can be fetched again if it is cleaned up later and needed).
      takeNotes(id).then(
        () => {
          asked.delete(id);
          takeVersion += 1;
        },
        () => {
          asked.delete(id);
          if (songNow() === song && refusedOf === song) refused.add(id);
          // Refused: the clips that waited for it show nothing rather than the take before.
          let dropped = false;
          for (const [clip, d] of drawn) if (d.want === id) dropped = drawn.delete(clip) || dropped;
          if (dropped) takeVersion += 1;
        },
      );
    } catch {
      // Before connecting. Asked again with the next state.
      asked.delete(id);
    }
    return undefined;
  }

  /**
   * The take a clip is drawn from, and where: its own take once the notes are here; until then the take it was drawn
   * from last, where it lay then. Undefined when there is none to draw (never drawn, another song, refused, or HOLD_MS passed).
   */
  function takeFor(clip: Place): ClipTake | undefined {
    // Not a reason to draw again by itself: the clip handed in is of the state the caller already read.
    const now = untrack(() => current.state?.song.serial ?? null);
    if (now !== serial) {
      // Clip and take ids start again in another song.
      serial = now;
      drawn.clear();
    }
    const take = takeOf(clip.takeId);
    const had = drawn.get(clip.id);
    if (!take) return had;
    if (had && had.take === take && had.start === clip.start && had.end === clip.end && had.takeOffset === clip.takeOffset) return had;
    const next: Drawn = { take, start: clip.start, end: clip.end, takeOffset: clip.takeOffset, want: 0, since: 0, round };
    drawn.set(clip.id, next);
    return next;
  }

  function letGoLate(): void {
    timer = null;
    const now = performance.now();
    let dropped = false;
    let next = Infinity;
    for (const [clip, d] of drawn) {
      if (d.want === 0) continue;
      if (now - d.since >= HOLD_MS) dropped = drawn.delete(clip) || dropped;
      else next = Math.min(next, d.since + HOLD_MS - now);
    }
    if (next !== Infinity) timer = setTimeout(letGoLate, next);
    if (dropped) takeVersion += 1;
  }

  // Each time the song changes: forget the clips that went, and start the wait of each clip whose take was replaced
  // (also of the clips out of sight, whose new take nobody asks for).
  $effect(() => {
    const song = current.state?.song;
    if (!song || drawn.size === 0) {
      drawn.clear();
      return;
    }
    round += 1;
    let waits = false;
    for (const track of song.tracks) {
      for (const clip of track.clips) {
        const d = drawn.get(clip.id);
        if (!d) continue;
        d.round = round;
        if (d.take.id === clip.takeId) {
          d.want = 0;
          continue;
        }
        if (d.want === 0) d.since = performance.now();
        d.want = clip.takeId;
        waits = true;
      }
    }
    for (const [clip, d] of drawn) if (d.round !== round) drawn.delete(clip);
    if (waits && timer === null) timer = setTimeout(letGoLate, HOLD_MS);
  });
  $effect(() => () => {
    if (timer !== null) clearTimeout(timer);
    drawn.clear();
  });

  return {
    get takeVersion() {
      return takeVersion;
    },
    takeOf,
    takeFor,
    /** How many clips are drawn from a take the song no longer names (for tests). */
    held(): number {
      let n = 0;
      for (const d of drawn.values()) if (d.want !== 0) n += 1;
      return n;
    },
  };
}
