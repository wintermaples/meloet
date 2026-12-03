// The chord of the draw tool, held by the screen only (like the tool itself), and kept when the band is folded.

import { SINGLE, type ChordPick } from "./chords";
import { prView } from "../../state/view.svelte";

export const chordPick = $state({ pick: SINGLE as ChordPick });

/** Choosing a shape or a chord of the key also takes the draw tool. */
export function chooseChord(pick: ChordPick): void {
  chordPick.pick = pick;
  prView.tool = "draw";
}
