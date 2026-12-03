// The fake's answer to an intent, picked by its `type` from one table, as core reads an intent by its feature
// (crates/meloet-protocol/src/command.rs). The steps of a type are asked in the table's order; the first that answers
// wins. 「キーで弾く」 is answered before (fakeTyped.ts), and fake.ts's `reduce` answers what no step does.

import type { Change, Command, HistoryRow } from "../../src/bridge/types";
import type { FakeBands, FakeState, FakeVocalMemo } from "../fake";
import { aiRoutes } from "./ai";
import { arrangeRoutes } from "./arrange";
import { audioRoutes } from "./audio";
import { automationRoutes } from "./automation";
import { effectsRoutes } from "./effects";
import { exportRoutes } from "./export";
import { keysRoutes } from "./keys";
import { mixerRoutes } from "./mixer";
import { notesRoutes } from "./notes";
import { pluginsRoutes } from "./plugins";
import { shelfRoutes } from "./shelf";
import { songRoutes } from "./song";
import { timelineRoutes } from "./timeline";
import { tracksRoutes } from "./tracks";
import { transportRoutes } from "./transport";
import { workspaceRoutes } from "./workspace";

/** What a step is given: the state before the intent, the intent, and what the fake transport keeps beside the state. */
export interface Sent {
  readonly state: FakeState;
  readonly command: Command;
  readonly bands: FakeBands;
  readonly nowUs: () => number;
  readonly historyRows: readonly HistoryRow[];
  readonly vocalMemo: FakeVocalMemo;
}

/** The changes of an answer, and the row of the history band when it made a step. */
export interface Answer {
  changes: Change[];
  row: HistoryRow | null;
}

/** `null`: the step does not answer this intent (in this state); the next one is asked. */
export type Step = (sent: Sent) => Answer | null;

export type Routes<C extends { type: string }> = { readonly [T in C["type"]]?: readonly Step[] };

let table: ReadonlyMap<string, readonly Step[]> | null = null;

// Made on the first intent: the tables name steps of modules that import fake.ts, which imports this one.
function routes(): ReadonlyMap<string, readonly Step[]> {
  table ??= new Map(
    [
      aiRoutes,
      arrangeRoutes,
      audioRoutes,
      automationRoutes,
      effectsRoutes,
      exportRoutes,
      keysRoutes,
      mixerRoutes,
      notesRoutes,
      pluginsRoutes,
      shelfRoutes,
      songRoutes,
      timelineRoutes,
      tracksRoutes,
      transportRoutes,
      workspaceRoutes,
    ].flatMap((r) => Object.entries(r) as [string, readonly Step[]][]),
  );
  return table;
}

/** The first answer of the intent's steps; `null` when none answers. */
export function answer(sent: Sent): Answer | null {
  for (const step of routes().get(sent.command.type) ?? []) {
    const answered = step(sent);
    if (answered !== null && answered !== undefined) return answered;
  }
  return null;
}
