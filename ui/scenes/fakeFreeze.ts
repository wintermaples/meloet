// The fake's part of 「フリーズ」: the ❄ of the keys tracks as Rust shows it. The fake bakes nothing: a track frozen here is
// frozen at once, and nothing stands in by itself.
import type { FakeState } from "./fake";
import type { Change, Command, FreezeView } from "../src/bridge/types";

type Song = FakeState["song"];

const OFF: FreezeView = { state: "off", percent: null, standIn: null, blocked: null, packed: false };

/** Puts `freeze` on every keys track: off (a track with no clip cannot be frozen), or what `shown` says by track id. */
export function fakeFreeze(song: Song, shown: Readonly<Record<number, Partial<FreezeView>>> = {}): void {
  for (const track of song.tracks) {
    if (track.kind.kind !== "keys") continue;
    const blocked = track.clips.length === 0 ? ("nothing" as const) : null;
    track.freeze = { ...OFF, blocked, ...shown[track.id] };
  }
}

/** `null`: not one of these commands. */
export function reduceFreeze(state: FakeState, command: Command): Change[] | null {
  if (command.type !== "setFrozen" && command.type !== "endStandIn") return null;
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const song = structuredClone(state.song);
  const track = song.tracks.find((x) => x.id === command.track);
  const freeze = track?.freeze;
  if (!track || !freeze) return [];
  if (command.type === "endStandIn") {
    if (freeze.state !== "standIn") return [];
    track.freeze = { ...OFF };
    return [{ section: "song", value: song }];
  }
  if (busy) return [];
  if (command.on) {
    if (freeze.state === "frozen" || freeze.state === "preparing") return [];
    if (freeze.blocked) return [{ section: "status", value: { message: { id: "freezeBlocked", why: freeze.blocked } } }];
    track.freeze = { ...OFF, state: "frozen" };
  } else {
    if (freeze.state !== "frozen" && freeze.state !== "preparing") return [];
    track.freeze = { ...OFF };
  }
  song.file = "changed";
  return [{ section: "song", value: song }];
}
