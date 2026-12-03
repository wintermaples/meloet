// The fake's steps for the intents of `Command::Effects` (crates/meloet-protocol/src/command/effects.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { EffectsCommand } from "../../src/bridge/generated/EffectsCommand";
import type { Routes } from "./index";
import { compareBox, eq, sidechain } from "./steps";

export const effectsRoutes: Routes<EffectsCommand> = {
  setKey: [sidechain],
  compareInsert: [compareBox],
  setCompareIn: [compareBox],
  setCompareMatch: [compareBox],
  endCompare: [compareBox],
  setEqBand: [eq],
  addEqBand: [eq],
  removeEqBand: [eq],
};
