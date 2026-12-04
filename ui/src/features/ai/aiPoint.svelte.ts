// 「AI に見せる…」 opens a one-field box for a short note; Enter sends `pointForAi`, and core keeps
// what is selected then for the AI link (`get_pointed`). The screen keeps only whether the box is open. No step.

import { AI_NOTE_MAX, type AppState, type Command } from "../../bridge";
import { t } from "../../text";
import type { MenuRow } from "../../parts/menu/contextMenuState.svelte";
import type { BoxAt } from "../../parts/place";

export const aiPointBox = $state({ open: null as { start: string; at: BoxAt } | null });

/** Both rows work only while the AI link is on: nothing else could read the point. */
export function aiPointUsable(state: AppState): boolean {
  return state.aiLink.on;
}

/** The field starts with the note of the point kept now, so pointing again keeps it. */
export function openAiPointBox(state: AppState, at: BoxAt): void {
  aiPointBox.open = { start: [...(state.workspace.aiPoint?.note ?? "")].slice(0, AI_NOTE_MAX).join(""), at };
}

/** true if it closed (it was open). */
export function closeAiPointBox(): boolean {
  if (!aiPointBox.open) return false;
  aiPointBox.open = null;
  return true;
}

/** The intent of Enter in the box. Core takes the spaces at the ends off. */
export function pointCommand(draft: string): Command {
  return { type: "pointForAi", note: [...draft].slice(0, AI_NOTE_MAX).join("") };
}

/**
 * 「AI に見せる…」 of a right-click menu, opening the box where the menu was opened. `first` is sent before (a track's menu
 * selects that track), so core reads the selection after it.
 */
export function aiPointMenuRow(state: AppState, at: BoxAt, send: (c: Command) => void, first: Command | null = null): MenuRow {
  const usable = aiPointUsable(state);
  return {
    kind: "row",
    label: "menu.pointForAi",
    op: "menu.pointForAi",
    usable,
    hint: usable ? undefined : t("aiPoint.needsLink"),
    run: () => {
      if (first) send(first);
      openAiPointBox(state, at);
    },
  };
}
