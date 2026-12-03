// What is open in the piano roll band: the side panels, the CC and velocity lanes, the folds of the right panel, other tracks' notes.
// Only the screen keeps it. It is remembered when the band folds (spec 3), so it lives outside the parts.

// ---- Whether the left and right panels (note list, selected notes) are open. Remembered when the band folds ----

/**
 * null means not decided yet (decided when the band is first shown: if the note area is less than 4 bars (640), it starts folded. The band table in spec 3).
 * inspector is 「選んだノート」 folded by its own ▾ or not; while a right panel is open, the panel is in front of it whatever this says.
 */
export const prPanels = $state({ list: null as boolean | null, inspector: null as boolean | null });

// ---- Open CC lanes (spec 3: remembered when the band folds) ----

export type LaneTag = "sustain" | "pitchBend" | "modulation" | "other";

/** open is the order opened (oldest first). other is the number chosen with 「そのほかの CC」. */
export const ccLanes = $state({ open: [] as LaneTag[], other: null as number | null });

// ---- Whether the velocity lane is open (the 「ベロシティ」 row in the band table of spec 3: when folded, 「▸ ベロシティ」 at the left end of the CC tabs). Remembered when the band folds ----

export const velocityLane = $state({ open: true });

// ---- Whether 「長さをそろえる」「ベロシティをまとめて変える」 in the right panel and 「CC の一覧」 in the left panel are open. Remembered when the band folds ----

export const inspectorFolds = $state({ sameLength: false, velocityAll: false, shapeNotes: false });
/** folded is the key of the folded kind headings (`ccGroupKey`). */
export const ccList = $state({ open: false, folded: [] as string[] });

// ---- 「ほかのトラックも見る」 (ghosts.ts). Kept until the app closes, not saved ----

/**
 * on: the notes of other tracks are drawn. hidden: the tracks taken off in its list (every track the list offers is shown at first).
 * Track ids are per song, so hidden counts only while the song's serial is `serial` (`ghostHidden` in ghosts.ts).
 */
export const ghostView = $state({ on: false, hidden: [] as number[], serial: 0 });
