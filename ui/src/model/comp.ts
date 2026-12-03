// 「いいとこ取り」: which takes of a vocal clip have a row in its band, and which clips the band opens for. Read by the band's state (state/compState.svelte.ts) and the arrange.

import { COMP_ROWS_MAX, type AudioTakeView, type ClipView } from "../bridge";

/** The takes the band has rows for: the newest first, `COMP_ROWS_MAX` at most. */
export const rowTakes = (takes: readonly AudioTakeView[]): AudioTakeView[] => takes.slice(-COMP_ROWS_MAX).reverse();

/** A clip the band can be opened for: a vocal clip of two takes or more. */
export const compable = (clip: ClipView) => clip.audio !== null && clip.audio.takes.length >= 2;
