// The clip the piano roll shows, and the content of its take (notes). All parts of the piano roll (note area, velocity lane,
// note list, selected notes, keyboard column) read this. The take is taken by id from the kept takes with `takeNotes` (docs/architecture.md 3-1, item 8).
//
// Usage: the piano roll band part calls `followShownTake()` once at the start (it is inside a part, so $effect can be used).
//
// Drawing holds, sending does not (docs/architecture.md 16). An edit of notes puts a new take in the clip, and its notes
// come a frame or more after the state that names it. Until they are here, what is drawn of the take before stays as it
// was: the take (`take`), where it lies in the song (`takeClip`) and what Rust pointed at in it (`marks`). Everything
// that draws the take reads these three, so all of it changes in the one frame the new notes arrive. What sends an
// intent with indexes into the take sends only while `live` and reads the state's own selection; one that needs no index
// names the state's own take (`pianoRoll.take`).

import { untrack } from "svelte";
import { takeNotes, type ClipView, type PianoRollView, type TakeNotes, type TrackView } from "../bridge";
import { current } from "./app.svelte";
import { HOLD_MS } from "./takeBook.svelte";

/** The parts of the pianoRoll section that point into one take (`take`) by index. */
export type TakeMarks = Pick<PianoRollView, "take" | "selectedNotes" | "selectedControls" | "pedal" | "compare" | "replay">;

// $state.raw: a take's content is large typed arrays, so it is not made a deep proxy.
let clip = $state.raw<ClipView | null>(null);
let track = $state.raw<TrackView | null>(null);
let take = $state.raw<TakeNotes | null>(null);
let origin = $state.raw<TakeNotes | null>(null);
let takeSerial = 0;
/** The clip's next take has not come for HOLD_MS: the view of the take before is no longer held. */
let late = $state(false);
let waiting: ReturnType<typeof setTimeout> | null = null;
/** A part follows the shown take (`followShownTake`): only then does a wait end, so only then is anything held. */
let following = $state(false);

function waitStarts(): void {
  waiting ??= setTimeout(() => (late = true), HOLD_MS);
}
function waitOver(): void {
  if (waiting !== null) clearTimeout(waiting);
  waiting = null;
  late = false;
}

const found = $derived(findClip(current.state?.arrange.pianoRollClip ?? null));

/** What was drawn the last time `take` was the take Rust showed; let go of as soon as it cannot be held. */
let last: { take: TakeNotes; serial: number; clip: ClipView; marks: TakeMarks; recorded: boolean } | null = null;

// Read while drawing, so it is a $derived and not something the $effect below writes: the effect runs after the parts
// have drawn the new state once, and that first drawing would be the empty one.
const view = $derived.by((): { clip: ClipView | null; marks: TakeMarks | null; live: boolean } => {
  const s = current.state;
  const now = take;
  const at = found?.clip ?? null;
  if (s && now && at && takeSerial === s.song.serial) {
    const pr = s.pianoRoll;
    if (pr.take === now.id) {
      // The take a recording into this clip was made over is not held for the recorded take: that is not an edit of
      // what is drawn (the state that says "stopped" still names the take before, so this is remembered with the take).
      const recorded = s.transport.recording?.clip === at.id || (last !== null && last.take === now && last.recorded);
      last = { take: now, serial: takeSerial, clip: at, marks: pr, recorded };
      return { clip: at, marks: pr, live: true };
    }
    // Held only for the same clip of the same song, while the take the state names is on its way.
    if (following && last && !last.recorded && last.take === now && last.serial === takeSerial && last.clip.id === at.id && at.takeId === pr.take && current.connected && !late) {
      return { clip: last.clip, marks: last.marks, live: false };
    }
  }
  last = null;
  return { clip: at, marks: null, live: false };
});

export const shown = {
  /** The clip of `arrange.pianoRollClip`. Null if none (a song without clips). */
  get clip(): ClipView | null {
    return clip;
  },
  /** The clip's track. */
  get track(): TrackView | null {
    return track;
  },
  /** The content of the shown take. While fetching, the previous one stays (so it does not flicker). id is `take.id`. */
  get take(): TakeNotes | null {
    return take;
  },
  /** The content of the original take of a quantized take (to draw the border of the position before aligning). Null if none. */
  get origin(): TakeNotes | null {
    return origin;
  },
  /**
   * The clip as `take` is drawn in it (its start, end and take offset say where the notes lie): the clip of the state,
   * or, while that clip's next take is fetched, the clip as it was with `take`.
   */
  get takeClip(): ClipView | null {
    return view.clip;
  },
  /**
   * What Rust points at in `take`, to draw: the state's own while `pianoRoll.take` is `take`; while the clip's next take
   * is fetched, what it was with `take`; null when nothing points into `take` (the take of another clip stays, or none).
   * Never for an intent: while held, its indexes are not those of `pianoRoll.take`.
   */
  get marks(): TakeMarks | null {
    return view.marks;
  },
  /**
   * `marks` is the state's own (`pianoRoll` points into `take`): an intent made from `take` and `marks` may be sent. False
   * while the next take is on its way, and while no take of the shown clip is drawn.
   */
  get live(): boolean {
    return view.live;
  },
};

function findClip(id: number | null): { clip: ClipView; track: TrackView } | null {
  const s = current.state;
  if (!s || id === null) return null;
  for (const track of s.song.tracks) {
    const clip = track.clips.find((c) => c.id === id);
    if (clip) return { clip, track };
  }
  return null;
}

/** Call once at the start of the part. Keeps `shown` in step each time the state changes. */
export function followShownTake(): void {
  let asked = 0;
  $effect(() => {
    clip = found?.clip ?? null;
    track = found?.track ?? null;
    const id = found?.clip.takeId ?? null;
    const serial = current.state?.song.serial ?? 0;
    const ticket = ++asked;
    if (id === null) {
      waitOver();
      take = null;
      origin = null;
      return;
    }
    // Cannot fetch before connecting (the bridge throws). Once connected, this $effect runs again.
    // The take shown now is only read (setting it to null here does not run this $effect again).
    const now = untrack(() => take);
    if ((now?.id === id && takeSerial === serial) || !current.connected) {
      waitOver();
      return;
    }
    // "The previous one stays" is to avoid flicker, but notes of another song are not kept.
    if (now && takeSerial !== serial) {
      take = null;
      origin = null;
    }
    waitStarts();
    void takeNotes(id).then(async (got) => {
      if (ticket !== asked) return;
      // An origin Rust no longer has: the take is drawn without the places before quantizing.
      const from = got.origin !== 0 ? await takeNotes(got.origin).catch(() => null) : null;
      if (ticket !== asked) return;
      waitOver();
      takeSerial = serial;
      take = got;
      origin = from;
    }, () => {
      // Refused (an id core no longer has): show nothing rather than the take of the clip shown before.
      if (ticket !== asked) return;
      waitOver();
      take = null;
      origin = null;
    });
  });
  $effect(() => {
    following = true;
    return () => {
      following = false;
      last = null;
      waitOver();
    };
  });
}
