// What the panel 「選んだクリップ」 and the arrange share about warp (round 14 E3): the grid of 「頭を拍に寄せる」. The panel
// chooses it; the arrange colors the onsets by it and makes a dragged onset stick to its lines. Not part of the song.

import { TICKS_PER_QUARTER } from "../../time/ticks";

/** The grids that can be chosen, as the lower number of 「1/8」, with their ticks. */
export const SNAP_GRIDS = [
  { division: 4, ticks: TICKS_PER_QUARTER },
  { division: 8, ticks: TICKS_PER_QUARTER / 2 },
  { division: 16, ticks: TICKS_PER_QUARTER / 4 },
] as const;

export const warpUi = $state<{ grid: number }>({ grid: TICKS_PER_QUARTER / 2 });
