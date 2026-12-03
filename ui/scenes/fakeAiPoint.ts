// For the fake: 「AI に見せる」 keeps only the note (what core keeps beside it is read by the AI link, which the
// fake has not), by Rust's rules (`state/ai_point.rs`): not while the AI link is off, the spaces at the ends taken off. No step.

import type { FakeState } from "./fake";
import type { Change, Command } from "../src/bridge/types";
import { AI_NOTE_MAX } from "../src/bridge/types";

export function reduceAiPoint(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  switch (command.type) {
    case "pointForAi": {
      if (!state.aiLink.on) return [];
      const note = [...command.note.trim()].slice(0, AI_NOTE_MAX).join("").trimEnd();
      return [
        { section: "workspace", value: { ...ws, aiPoint: { note } } },
        { section: "status", value: { message: { id: "pointedForAi" } } },
      ];
    }
    case "clearAiPoint":
      return ws.aiPoint ? [{ section: "workspace", value: { ...ws, aiPoint: null } }] : [];
    default:
      return null;
  }
}
