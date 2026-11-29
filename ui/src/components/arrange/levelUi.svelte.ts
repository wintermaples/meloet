// Round 14 R5: the settings of 「大きさをそろえる」 in the panel 「選んだクリップ」 (the screen's own: not in the song, not
// saved; they go with the intent `evenLevel`).

import { LEVEL_MOST_DB_DEFAULT, LEVEL_MOST_DB_MAX, LEVEL_MOST_DB_MIN, LEVEL_STRENGTH_DEFAULT, type EvenLevelAsk, type LevelInto } from "../../bridge/types";

export const levelUi = $state<{ strength: number; mostDb: number; targetDb: number | null; into: LevelInto }>({
  strength: LEVEL_STRENGTH_DEFAULT,
  mostDb: LEVEL_MOST_DB_DEFAULT,
  targetDb: null,
  into: "clip",
});

/** The intent's settings as the panel has them now. */
export const levelAsk = (): EvenLevelAsk => ({
  strength: Math.min(100, Math.max(0, Math.round(levelUi.strength))),
  mostDb: Math.min(LEVEL_MOST_DB_MAX, Math.max(LEVEL_MOST_DB_MIN, levelUi.mostDb)),
  targetDb: levelUi.targetDb,
  into: levelUi.into,
});
