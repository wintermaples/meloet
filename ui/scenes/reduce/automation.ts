// The fake's steps for the intents of `Command::Automation` (crates/meloet-protocol/src/command/automation.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { AutomationCommand } from "../../src/bridge/generated/AutomationCommand";
import type { Routes } from "./index";
import { automation } from "./steps";

export const automationRoutes: Routes<AutomationCommand> = {
  addLane: [automation],
  deleteLane: [automation],
  foldLane: [automation],
  addAutoPoint: [automation],
  moveAutoPoints: [automation],
  deleteAutoPoints: [automation],
  selectAutoPoints: [automation],
  setLaneWrite: [automation],
  restoreLane: [automation],
  addFadeOut: [automation],
  setAutoCurve: [automation],
  insertAutoShape: [automation],
  scaleAutoPoints: [automation],
};
