// The fake's steps for the intents of `Command::Keys` (crates/meloet-protocol/src/command/keys.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { KeysCommand } from "../../src/bridge/generated/KeysCommand";
import type { Routes } from "./index";
import { arp, keysIn, knobLearn, outside } from "./steps";

export const keysRoutes: Routes<KeysCommand> = {
  setArp: [arp],
  learnKnob: [knobLearn],
  cancelKnobLearn: [knobLearn],
  removeKnobTie: [knobLearn],
  toggleKeysArm: [keysIn],
  setKeysFrom: [keysIn],
  setOutside: [outside],
  setMidiClock: [outside],
  prepareOutsideRecording: [outside],
};
