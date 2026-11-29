// The fake's part of round 14 F2, the keys set in 「キーの一覧」: kept as Rust keeps them (one key to one id, a key another id has
// is not taken), in the fake's workspace only.
import type { FakeState } from "./fake";
import type { Change, Command, Shortcut } from "./types";

/** `null`: not this command. */
export function reduceShortcuts(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  const put = (shortcuts: Shortcut[]): Change[] => [{ section: "workspace", value: { ...ws, shortcuts } }];
  switch (command.type) {
    case "setShortcut": {
      const others = ws.shortcuts.filter((s) => s.id !== command.id);
      if (command.key === null) return others.length === ws.shortcuts.length ? [] : put(others);
      if (others.some((s) => s.key === command.key)) return [];
      if (ws.shortcuts.some((s) => s.id === command.id && s.key === command.key)) return [];
      return put([...others, { id: command.id, key: command.key }].sort((a, b) => (a.id < b.id ? -1 : 1)));
    }
    case "resetShortcuts":
      return ws.shortcuts.length === 0 ? [] : put([]);
    default:
      return null;
  }
}
