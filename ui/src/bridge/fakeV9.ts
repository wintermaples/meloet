// The fake's part of round 13 V9, 「チューナー」: its switch is a setting, not a step, and works while recording too, as Rust
// does it. The fake hears no input: a scene's meters say what the tuner shows (`MicMeter.pitch`).
import type { FakeState } from "./fake";
import type { Change, Command } from "./types";

/** `null`: not this command. */
export function reduceTuner(state: FakeState, command: Command): Change[] | null {
  if (command.type !== "setTuner") return null;
  if (state.workspace.tuner === command.on) return [];
  return [{ section: "workspace", value: { ...state.workspace, tuner: command.on } }];
}
