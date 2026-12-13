// For the fake: the startup commands of the settings (crates/meloet-protocol/src/startup_commands.rs). The fake starts
// nothing: a command it is asked to run shows as running at once. None of the intents is a step.

import type { FakeState } from "./fake";
import type { Change, Command, StartupCommandView } from "../src/bridge/types";

/** A Windows app under Wine that is still running, and a Linux command that ended with code 1. */
export const FAKE_STARTUP_COMMANDS: readonly StartupCommandView[] = [
  { id: 1, line: '"C:\\Program Files\\UJAM\\UJAM\\UJAM.exe" --disable-gpu', wine: true, waitS: 10, state: { kind: "running" } },
  { id: 2, line: "license-helper --check", wine: false, waitS: 5, state: { kind: "ended", code: 1 } },
];

/** The intents of the startup commands as Rust takes them. `null`: not one of these intents. */
export function reduceStartupCommands(state: FakeState, command: Command): Change[] | null {
  const plugins = structuredClone(state.plugins);
  const of = (id: number) => plugins.startupCommands.find((c) => c.id === id);
  switch (command.type) {
    case "addStartupCommand": {
      const id = Math.max(0, ...plugins.startupCommands.map((c) => c.id)) + 1;
      plugins.startupCommands.push({ id, line: command.line, wine: command.wine, waitS: command.waitS, state: { kind: "notStarted" } });
      break;
    }
    case "setStartupCommand": {
      const found = of(command.id);
      if (!found) return [];
      Object.assign(found, { line: command.line, wine: command.wine, waitS: command.waitS });
      break;
    }
    case "removeStartupCommand":
      if (!of(command.id)) return [];
      plugins.startupCommands = plugins.startupCommands.filter((c) => c.id !== command.id);
      break;
    case "runStartupCommand": {
      const found = of(command.id);
      if (!found || found.state.kind === "running") return [];
      found.state = found.wine && !plugins.wineUsable ? { kind: "unsupported" } : { kind: "running" };
      break;
    }
    default:
      return null;
  }
  return [{ section: "plugins", value: plugins }];
}
