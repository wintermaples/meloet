// Round 14 AI3: what the screen keeps of the box of an AI's proposals: which proposal was looked at last, and which parts of
// each are chosen (all of them at first). Core keeps the proposals; the chosen parts go along with each intent.

import type { ProposalView, ProposalsView } from "../../bridge";
import { allParts, closedParts } from "./proposal";

export const proposalUi = $state({ looked: null as number | null, picked: {} as Record<number, number[]> });

export function pickedOf(proposal: ProposalView): number[] {
  const picked = proposalUi.picked[proposal.id];
  return picked ? closedParts(proposal, picked) : allParts(proposal);
}

export function setPicked(proposal: ProposalView, parts: readonly number[]): void {
  proposalUi.picked[proposal.id] = [...parts];
}

/** What is kept of proposals that do not wait any more is forgotten. */
export function forgetGone(view: ProposalsView | null): void {
  const ids = new Set((view?.list ?? []).map((p) => p.id));
  for (const id of Object.keys(proposalUi.picked).map(Number)) {
    if (!ids.has(id)) delete proposalUi.picked[id];
  }
  if (proposalUi.looked !== null && !ids.has(proposalUi.looked)) proposalUi.looked = null;
}
