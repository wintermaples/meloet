// The box of an AI's proposals (`WorkspaceView.proposals`): which parts are chosen, the texts of a part, and the
// intents. Rust keeps the proposals and what is heard; which parts are chosen is the screen's (`proposalUi.svelte.ts`) and goes
// along with each intent. Pure functions that do not know the DOM.

import type { Command, LibraryView, ProposalHeardView, ProposalPartKind, ProposalPartView, ProposalView, ProposalsView, SongView } from "../../bridge";
import { t, type TextKey } from "../../text";
import { compareAmount } from "../mixer";
import type { MixLevelLine } from "../mixer";
import { stripName } from "../../model/mix";

const KIND_TEXT: Record<ProposalPartKind, TextKey> = {
  notes: "proposal.kindNotes",
  clips: "proposal.kindClips",
  mix: "proposal.kindMix",
  effects: "proposal.kindEffects",
  automation: "mixer.automation",
  sound: "proposal.kindSound",
  name: "proposal.kindName",
  rest: "proposal.kindRest",
  newTrack: "proposal.kindNewTrack",
  removedTrack: "proposal.kindRemovedTrack",
  tempo: "proposal.kindTempo",
  markers: "proposal.kindMarkers",
  other: "proposal.kindOther",
};

/** Below this the two count as equally loud (the number is to 0.1 dB). */
const SAME_DB = 0.05;

/** Every part of a proposal: what is chosen at first. */
export function allParts(proposal: ProposalView): number[] {
  return proposal.parts.map((_, i) => i);
}

/** `picked` in the order of the parts, with the parts they need and without what the proposal does not have. */
export function closedParts(proposal: ProposalView, picked: readonly number[]): number[] {
  const all = new Set<number>();
  const next = [...picked];
  while (next.length > 0) {
    const i = next.pop()!;
    const part = proposal.parts[i];
    if (!part || all.has(i)) continue;
    all.add(i);
    next.push(...part.needs);
  }
  return allParts(proposal).filter((i) => all.has(i));
}

/**
 * Part `index` chosen or not: choosing it chooses the parts it needs, and taking it out takes out the parts that need it
 * (a clip moved between two tracks goes with both or with neither).
 */
export function togglePart(proposal: ProposalView, picked: readonly number[], index: number): number[] {
  if (!proposal.parts[index]) return closedParts(proposal, picked);
  if (!picked.includes(index)) return closedParts(proposal, [...picked, index]);
  const out = new Set<number>([index]);
  for (let grew = true; grew; ) {
    grew = false;
    proposal.parts.forEach((part, i) => {
      if (!out.has(i) && part.needs.some((n) => out.has(n))) {
        out.add(i);
        grew = true;
      }
    });
  }
  return closedParts(proposal, picked).filter((i) => !out.has(i));
}

/** 「ベース ・ ノート」: the track's name as the proposal has it, a return or the master as the mixer names it, 「曲」 for the song. */
export function partText(part: ProposalPartView, song: SongView, library: LibraryView): string {
  const strip = part.strip;
  const of = strip === null ? t("proposal.ofSong") : strip.kind === "track" ? part.name : stripName(song, strip, library);
  return t("proposal.part", { of, kind: t(KIND_TEXT[part.kind]) });
}

/** What a part holds (「24 個ふえる」「3 個へる」「2 か所変わる」), the pieces that are not 0. */
export function partCounts(part: ProposalPartView): string[] {
  const pieces: string[] = [];
  if (part.added > 0) pieces.push(t("proposal.added", { count: part.added }));
  if (part.removed > 0) pieces.push(t("proposal.removed", { count: part.removed }));
  if (part.changed > 0) pieces.push(t("proposal.changed", { count: part.changed }));
  return pieces;
}

/** The proposal the box lists: the one heard, else the one last looked at, else the first. */
export function shownProposal(view: ProposalsView, looked: number | null): ProposalView {
  const by = (id: number | null | undefined) => view.list.find((p) => p.id === id);
  return by(view.heard?.id) ?? by(looked) ?? view.list[0]!;
}

/** Which of 「今の曲」 and the proposals is heard now: null for the song. */
export function heardNow(heard: ProposalHeardView | null): number | null {
  return heard?.then ? heard.id : null;
}

export function hearCommand(proposal: ProposalView, picked: readonly number[]): Command {
  return { type: "hearProposal", proposal: proposal.id, parts: closedParts(proposal, picked) };
}

/** 「今の曲」: the song with the proposal still compared; nothing to send when none is heard. */
export function hearSongCommand(heard: ProposalHeardView | null): Command | null {
  return heard?.then ? { type: "hearProposalSong" } : null;
}

/**
 * 「えらんだ N つを曲に入れる」; null with nothing chosen, with only parts chosen that change nothing together (every one of
 * them `empty`: core's rule, `ProposalPartView.empty`), or while the proposals are stale.
 */
export function acceptCommand(view: ProposalsView, proposal: ProposalView, picked: readonly number[]): Command | null {
  const parts = closedParts(proposal, picked);
  const nothing = parts.every((i) => proposal.parts[i]!.empty);
  return view.stale || nothing ? null : { type: "acceptProposal", proposal: proposal.id, parts };
}

/** The line of the loudness, as the mix box has it; null with nothing measured to say. */
export function proposalLevelLine(heard: ProposalHeardView): MixLevelLine | null {
  if (heard.parts.length === 0) return null;
  const { louderDb: db, state } = heard.level;
  if (db !== null) {
    if (Math.abs(db) < SAME_DB) return { kind: "text", text: t("proposal.levelSame") };
    return { kind: "differs", before: t("proposal.ifThen"), amount: compareAmount(db), after: t(db > 0 ? "compare.louder" : "compare.quieter") };
  }
  switch (state.kind) {
    case "measuring":
      return { kind: "text", text: t("mixListen.measuring", { percent: state.percent }) };
    case "silent":
      return { kind: "text", text: t("mixListen.silent") };
    case "failed":
      return { kind: "text", text: t("mixListen.failed") };
    case "idle":
    case "measured":
      return null;
  }
}
