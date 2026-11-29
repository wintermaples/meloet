// The fake's part of round 14 R1, several tracks recorded at once: the ● of the keys tracks set by hand and the keyboard each takes,
// as Rust keeps them (neither is a step; refused while counting in or recording). The fake records nothing to the other tracks.
import type { FakeState } from "./fake";
import type { Change, Command, KeyboardView, KeysInView } from "./types";

const MAX_ARMED_KEYS = 8;

type Song = FakeState["song"];

/** What Rust says of a keys track's keyboard: its name while it is plugged in, else its id. */
function taken(from: string | null, keyboards: readonly KeyboardView[]): Pick<KeysInView, "from" | "fromName" | "fromReady"> {
  const plugged = keyboards.find((k) => k.id === from && k.address !== "");
  return { from, fromName: from === null ? null : (plugged?.name ?? from), fromReady: from === null || plugged !== undefined };
}

/**
 * Puts `keysIn` on every keys track: the ● of `byHand` set by hand (none: the ● is the keys target's), and the keyboards of `from`
 * by track id.
 */
export function fakeKeysIn(song: Song, keyboards: readonly KeyboardView[], byHand: readonly number[], from: Readonly<Record<number, string>> = {}): void {
  for (const track of song.tracks) {
    if (track.kind.kind !== "keys") continue;
    const hand = byHand.includes(track.id);
    const armed = byHand.length > 0 ? hand : song.keysTarget === track.id;
    track.keysIn = { armed, byHand: hand, ...taken(from[track.id] ?? track.keysIn?.from ?? null, keyboards) };
  }
}

/** `null`: not one of these commands. */
export function reduceKeysIn(state: FakeState, command: Command): Change[] | null {
  if (command.type !== "toggleKeysArm" && command.type !== "setKeysFrom") return null;
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const song = structuredClone(state.song);
  const track = song.tracks.find((x) => x.id === command.track);
  if (busy || !track || track.kind.kind !== "keys") return [];
  const keyboards = state.keyboards.list;
  const hand = song.tracks.filter((x) => x.keysIn?.byHand).map((x) => x.id);
  if (command.type === "setKeysFrom") {
    if ((track.keysIn?.from ?? null) === command.keyboard) return [];
    track.keysIn = { armed: false, byHand: false, ...track.keysIn, ...taken(command.keyboard, keyboards) };
    fakeKeysIn(song, keyboards, hand);
    song.file = "changed";
    return [{ section: "song", value: song }];
  }
  let next: number[];
  if (hand.length === 0) next = [...new Set([...(song.keysTarget === null ? [] : [song.keysTarget]), track.id])];
  else if (hand.includes(track.id)) next = hand.filter((id) => id !== track.id);
  else if (hand.length >= MAX_ARMED_KEYS) return [{ section: "status", value: { message: { id: "tooManyArmedKeys", max: MAX_ARMED_KEYS } } }];
  else next = [...hand, track.id];
  fakeKeysIn(song, keyboards, next);
  return [{ section: "song", value: song }];
}
