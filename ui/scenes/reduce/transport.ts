// The fake's steps for the intents of `Command::Transport` (crates/meloet-protocol/src/command/transport.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { TransportCommand } from "../../src/bridge/generated/TransportCommand";
import type { Routes } from "./index";
import { clipEdits, replay } from "./steps";

export const transportRoutes: Routes<TransportCommand> = {
  setOverdub: [clipEdits],
  keepPlayed: [clipEdits],
  setReplay: [replay],
  replayPlayed: [replay],
};
