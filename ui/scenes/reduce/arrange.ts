// The fake's steps for the intents of `Command::Arrange` (crates/meloet-protocol/src/command/arrange.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { ArrangeCommand } from "../../src/bridge/generated/ArrangeCommand";
import type { Routes } from "./index";
import { audio, clipEdits, comp, takeTable } from "./steps";

export const arrangeRoutes: Routes<ArrangeCommand> = {
  stepTake: [comp],
  deleteTake: [comp],
  deleteOtherTakes: [comp],
  splitClips: [audio],
  splitClipAt: [clipEdits],
  joinClips: [clipEdits],
  renameClip: [clipEdits],
  createClip: [clipEdits],
  openPianoRoll: [clipEdits],
  setTallTrack: [audio],
  openTakeTable: [takeTable],
  closeTakeTable: [takeTable],
  hearTakeLine: [takeTable],
};
