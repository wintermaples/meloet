// Stands in for src/state/shown.svelte in part tests. The shown clip and take are set from outside.
// Use: vi.mock("../src/state/shown.svelte", () => import("./fake-shown.svelte"));
import type { ClipView, TakeNotes, TrackView } from "../../src/bridge";
import { current } from "../../src/state/app.svelte";

let clip = $state.raw<ClipView | null>(null);
let track = $state.raw<TrackView | null>(null);
let take = $state.raw<TakeNotes | null>(null);

export const shown = {
  get clip(): ClipView | null {
    return clip;
  },
  get track(): TrackView | null {
    return track;
  },
  get take(): TakeNotes | null {
    return take;
  },
  get origin(): TakeNotes | null {
    return null;
  },
  get takeClip(): ClipView | null {
    return clip;
  },
  /** Never held here: the state's own while its take is the shown one. */
  get marks() {
    const pr = current.state?.pianoRoll;
    return take && pr && pr.take === take.id ? pr : null;
  },
  get live(): boolean {
    return take !== null && current.state?.pianoRoll.take === take.id;
  },
};

export function followShownTake(): void {}

export function setShown(next: { clip: ClipView | null; track: TrackView | null; take: TakeNotes | null }): void {
  clip = next.clip;
  track = next.track;
  take = next.take;
}
