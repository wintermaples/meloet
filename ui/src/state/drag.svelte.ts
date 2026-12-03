// A drag in progress, as the rest of the screen sees it: the reading the status line shows, and the cancel Esc runs first.

// ---- The reading while dragging (spec 2 "Reading in place": the same value is also shown on the status line) ----

/** Only while dragging, the text of the value being moved (「+0.0960 ・ +2 半音」 and so on). When this is set, the status line shows it instead of the core's text. */
export const dragReading = $state({ text: null as string | null });

// ---- "Cancel the drag" at the very front of the Esc order (spec 4 "Cancel the drag and go back to before the move") ----

let cancelers: Array<() => boolean> = [];

/** A part that has a drag registers here. Remove with the returned function. canceler returns true after cancelling if dragging, otherwise false. */
export function onDragCancel(canceler: () => boolean): () => void {
  cancelers.push(canceler);
  return () => {
    cancelers = cancelers.filter((c) => c !== canceler);
  };
}

/** On Esc, the key handler calls this first. True if any drag was cancelled (then nothing else is done). */
export function cancelDrag(): boolean {
  for (const c of cancelers) if (c()) return true;
  return false;
}
