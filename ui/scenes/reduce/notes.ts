// The fake's steps for the intents of `Command::Notes` (crates/meloet-protocol/src/command/notes.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { NotesCommand } from "../../src/bridge/generated/NotesCommand";
import type { Routes } from "./index";
import { clipEdits, drumPatterns, earCopy, takeCompare } from "./steps";

export const notesRoutes: Routes<NotesCommand> = {
  addNotes: [clipEdits],
  addNotesAt: [clipEdits],
  playPattern: [drumPatterns],
  addPattern: [drumPatterns],
  compareTake: [takeCompare],
  takeFromTake: [takeCompare],
  medianTake: [takeCompare],
  setEarCopy: [earCopy],
  setEarSource: [earCopy],
  setEarSpeed: [earCopy],
  setEarFocus: [earCopy],
  playEarCopy: [earCopy],
};
