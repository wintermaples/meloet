// The fake's steps for the intents of `Command::Song` (crates/meloet-protocol/src/command/song.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { SongCommand } from "../../src/bridge/generated/SongCommand";
import type { Routes } from "./index";
import { automation, macros, midiImport, templates } from "./steps";

export const songRoutes: Routes<SongCommand> = {
  historyJump: [automation],
  importMidi: [midiImport],
  answerMidiImport: [midiImport],
  cancelMidiImport: [midiImport],
  newSongFromTemplate: [templates],
  keepMacro: [macros],
  runMacro: [macros],
  deleteMacro: [macros],
};
