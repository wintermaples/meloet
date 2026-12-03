// The fake's part of the proposals of an AI. The fake has no AI: a scene puts proposals in
// `workspace.proposals`. Hearing changes nothing but `proposals.heard` (the loudness is made up as the mix box's);
// 「曲に入れる」 is one step that closes every proposal and changes nothing else of the fake's song.

import type { FakeState } from "./fake";
import { fakeMixLevel } from "./fakeMixSnapshots";
import type { Change, Command, HistoryRow, MixMatchOver, ProposalHeardView, ProposalView, ProposalsView } from "../src/bridge/types";

const busy = (s: FakeState) => s.transport.state === "recording" || s.transport.state === "countIn";

/** `picked` with the parts they need, in the order of the parts. */
function closed(proposal: ProposalView, picked: readonly number[]): number[] {
  const all = new Set<number>();
  const next = [...picked];
  while (next.length > 0) {
    const i = next.pop()!;
    const part = proposal.parts[i];
    if (!part || all.has(i)) continue;
    all.add(i);
    next.push(...part.needs);
  }
  return proposal.parts.map((_, i) => i).filter((i) => all.has(i));
}

/** Two proposals for a song with the tracks 1 to 3: notes, an effect and a new track; and another mix. */
export function fakeProposals(): ProposalsView {
  const part = (strip: ProposalView["parts"][number]["strip"], kind: ProposalView["parts"][number]["kind"], name: string) => ({
    strip,
    kind,
    name,
    added: 0,
    removed: 0,
    changed: 0,
    needs: [] as number[],
    heard: true,
    empty: false,
  });
  return {
    list: [
      {
        id: 1,
        parts: [
          { ...part({ kind: "track", id: 2 }, "notes", "ベース"), added: 24 },
          { ...part({ kind: "track", id: 3 }, "effects", "歌"), changed: 1 },
          { ...part({ kind: "master" }, "mix", ""), changed: 1 },
          { ...part({ kind: "track", id: 90 }, "newTrack", "ストリングス"), heard: false },
        ],
      },
      {
        id: 2,
        parts: [
          { ...part({ kind: "track", id: 2 }, "mix", "ベース"), changed: 2 },
          { ...part(null, "tempo", "") },
        ],
      },
    ],
    stale: false,
    heard: null,
  };
}

/** What hearing `parts` of `proposal` says, as the fake makes it up. */
export function fakeProposalHeard(state: FakeState, proposal: ProposalView, parts: readonly number[], was: ProposalHeardView | null): ProposalHeardView {
  const over: MixMatchOver = was?.level.over ?? (state.song.loopOn && state.song.loopRange ? { kind: "loop" } : { kind: "here" });
  const heard = closed(proposal, parts).filter((i) => proposal.parts[i]!.heard);
  const level = fakeMixLevel(state, over, was?.level.matched ?? true);
  return { id: proposal.id, parts: heard, then: true, lost: 0, level: heard.length > 0 ? level : { ...level, louderDb: null, state: { kind: "idle" } } };
}

/** `null`: not one of these commands. `row`: the step made, at `row.index`. */
export function reduceProposals(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const ws = state.workspace;
  const view = ws.proposals;
  const nothing = { changes: [] as Change[], row: null };
  const set = (proposals: ProposalsView | null) => ({
    changes: JSON.stringify(proposals) === JSON.stringify(view) ? [] : [{ section: "workspace", value: { ...ws, proposals } } as Change],
    row: null,
  });
  switch (command.type) {
    case "hearProposal": {
      const proposal = view?.list.find((p) => p.id === command.proposal);
      if (!view || !proposal || view.stale || busy(state)) return nothing;
      return set({ ...view, heard: fakeProposalHeard(state, proposal, command.parts, view.heard) });
    }
    case "hearProposalSong":
      return view?.heard ? set({ ...view, heard: { ...view.heard, then: false } }) : nothing;
    case "endHearProposal":
      return view ? set({ ...view, heard: null }) : nothing;
    case "setListenMixMatch":
      return view?.heard ? set({ ...view, heard: { ...view.heard, level: { ...view.heard.level, matched: command.on } } }) : null;
    case "measureListenMix":
      return view?.heard ? set({ ...view, heard: { ...view.heard, level: fakeMixLevel(state, command.over, view.heard.level.matched) } }) : null;
    case "back":
      return view?.heard ? set({ ...view, heard: null }) : null;
    case "dropProposals": {
      if (!view) return nothing;
      const list = command.proposal === null ? [] : view.list.filter((p) => p.id !== command.proposal);
      const heard = view.heard && list.some((p) => p.id === view.heard!.id) ? view.heard : null;
      return set(list.length > 0 ? { ...view, list, heard } : null);
    }
    case "acceptProposal": {
      const proposal = view?.list.find((p) => p.id === command.proposal);
      if (!view || !proposal || view.stale || busy(state)) return nothing;
      const parts = closed(proposal, command.parts);
      if (parts.every((i) => proposal.parts[i]!.empty)) return nothing;
      const song = { ...state.song, undoCount: state.song.undoCount + 1, redoCount: 0, file: "changed" as const };
      const row: HistoryRow = {
        index: song.undoCount,
        step: song.undoCount,
        name: { kind: "acceptProposal", count: parts.length },
        what: { kind: "none" },
        place: null,
      };
      return {
        changes: [
          { section: "song", value: song },
          { section: "workspace", value: { ...ws, proposals: null } },
        ],
        row,
      };
    }
    default:
      return null;
  }
}
