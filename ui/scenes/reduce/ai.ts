// The fake's steps for the intents of `Command::Ai` (crates/meloet-protocol/src/command/ai.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { AiCommand } from "../../src/bridge/generated/AiCommand";
import type { Routes } from "./index";
import { aiHelp, aiPoint, clipEdits, proposals } from "./steps";

export const aiRoutes: Routes<AiCommand> = {
  setAiLink: [clipEdits],
  pointForAi: [aiPoint],
  clearAiPoint: [aiPoint],
  hearProposal: [proposals],
  hearProposalSong: [proposals],
  endHearProposal: [proposals],
  acceptProposal: [proposals],
  dropProposals: [proposals],
  openAiRecord: [aiHelp],
  closeAiRecord: [aiHelp],
  setAiNoteOnExport: [aiHelp],
};
