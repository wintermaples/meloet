// What a part goes on drawing after a release (where the thing was dropped, the value it was let go at), until the state
// that carries the result is here: the state of the rev the reply names. The reply alone is not that sign: a diff of
// 8 KiB or more comes by a fetch of its own and can come after it (tauri `ipc/channel.rs`). A refused intent is answered
// with a rev the screen has already, and a send that failed with none: either way the look goes at once.
// A part may let go sooner on a sign of its own (what was moved is no longer where the look began) with `drop`.

import { current } from "../state/app.svelte";

export interface KeptLook<T> {
  /** The look, or null once the state of the reply's rev is here and nothing more of the result is coming. */
  readonly now: T | null;
  /** Keeps `look` until the state of the rev `sent` resolves to is here (at once when it resolves to null). */
  keep(look: T, sent: Promise<number | null>): void;
  drop(): void;
}

/**
 * `coming`: for a result drawn later than its state (a new take whose notes, or a voice, are fetched by id), whether it
 * is still on its way with the state of the reply's rev here.
 */
export function keptLook<T>(coming: (look: T) => boolean = () => false): KeptLook<T> {
  let kept = $state.raw<{ look: T; rev: number | null } | null>(null);
  return {
    get now() {
      const k = kept;
      if (!k) return null;
      return k.rev !== null && current.rev >= k.rev && !coming(k.look) ? null : k.look;
    },
    keep(look, sent) {
      const made = { look, rev: null };
      kept = made;
      const answered = (rev: number | null) => {
        if (kept === made) kept = { look, rev: rev ?? -Infinity };
      };
      sent.then(answered, () => answered(null));
    },
    drop() {
      kept = null;
    },
  };
}
