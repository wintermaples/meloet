// The fake's steps for the intents of `Command::Mixer` (crates/meloet-protocol/src/command/mixer.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { MixerCommand } from "../../src/bridge/generated/MixerCommand";
import type { Routes } from "./index";
import { clash, mixListen, mixSnapshots, muteSets, proposals, reference, routing } from "./steps";

export const mixerRoutes: Routes<MixerCommand> = {
  saveMuteSet: [muteSets],
  recallMuteSet: [muteSets],
  deleteMuteSet: [muteSets],
  renameMuteSet: [muteSets],
  chooseReference: [reference],
  removeReference: [reference],
  setReference: [reference],
  addReturn: [routing],
  removeReturn: [routing],
  setSendPre: [routing],
  setTrackOutput: [routing],
  setFolderOutput: [routing],
  saveMixSnapshot: [mixSnapshots],
  deleteMixSnapshot: [mixSnapshots],
  renameMixSnapshot: [mixSnapshots],
  listenMix: [mixListen],
  setListenMixThen: [mixListen],
  endListenMix: [mixListen],
  applyMix: [mixSnapshots],
  setListenMixMatch: [proposals, mixListen],
  measureListenMix: [proposals, mixListen],
  showClash: [clash],
  closeClash: [clash],
  fixClash: [clash],
};
