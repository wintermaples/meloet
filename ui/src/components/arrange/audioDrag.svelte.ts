// Values while dragging the gain line or fade handles of an audio clip (only the screen moves first; release sends one setClipField or shiftClipGains).
// The handle and line parts (HTML) write them, and the waveform drawing (WebGL) reads them to change the waveform size and fade line in the same frame.

import type { LevelPointView, WarpMarkerView } from "../../bridge/types";

export type AudioDragValue = {
  /** ClipView.id */
  clip: number;
  gainDb?: number;
  /** Ticks */
  fadeIn?: number;
  /** Ticks */
  fadeOut?: number;
  /** While several gain lines move together: other clips (ClipView.id) also show their gain shifted by byDb (each stops at −60 / +12). */
  shift?: { clips: readonly number[]; byDb: number };
  /** Round 14 E3: the warp markers while one is dragged (`warpMoved`), in place of the clip's own. */
  warp?: readonly WarpMarkerView[];
  /** Round 14 R5: the clip's volume line while a point of it is dragged (`movedLine`), in place of the clip's own. */
  level?: readonly LevelPointView[];
};

export const audioDrag = $state<{ now: AudioDragValue | null }>({ now: null });
