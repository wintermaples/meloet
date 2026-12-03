// The notes of takes that a band draws besides the shown take, fetched and kept (no drawing): the arrange's clips, and the
// other tracks' clips and the compared take of the piano roll. Each band makes its own book, which lives as long as it.

import { peekTakeNotes, takeNotes, type TakeNotes } from "../bridge";

/** The notes of takes, fetched once and then kept by id (`takeOf`); `takeVersion` goes up when one arrives. */
export function takeNotesBook() {
  let takeVersion = $state(0);
  const asked = new Set<number>();
  function takeOf(id: number): TakeNotes | undefined {
    const had = peekTakeNotes(id);
    if (had || asked.has(id)) return had;
    asked.add(id);
    try {
      // Remove from asked when it arrives (so it can be fetched again if it is cleaned up later and needed).
      takeNotes(id).then(
        () => {
          asked.delete(id);
          takeVersion += 1;
        },
        () => asked.delete(id),
      );
    } catch {
      // Before connecting. Asked again with the next state.
      asked.delete(id);
    }
    return undefined;
  }
  return {
    get takeVersion() {
      return takeVersion;
    },
    takeOf,
  };
}
