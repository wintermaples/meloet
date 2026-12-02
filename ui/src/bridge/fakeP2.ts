// Round 13 P2 for the fake: 「何の音で下げるか」 of a compressor, a gate, a multiband compressor or a dynamic EQ (round 14 M3) on a track, by Rust's rules
// (`crates/meloet-model/src/mixer/keys.rs`, `crates/meloet-core/src/play/sidechain.rs`). One step; nothing while counting
// in or recording. The fake has no undo and does not take the key back when a track is deleted.

import type { FakeState } from "./fake";
import type { Change, Command, EffectKind, HistoryRow, InsertRef, KeyChoice, SongView } from "./types";

type Tracks = SongView["tracks"];

/** Whether the sound of track `from` depends on the sound of `of` (as `mixer::depends_on`). */
function dependsOn(tracks: Tracks, from: number, of: number): boolean {
  const seen = new Set<number>();
  const next = [from];
  while (next.length > 0) {
    const at = next.pop()!;
    if (at === of) return true;
    if (seen.has(at)) continue;
    seen.add(at);
    for (const slot of tracks.find((t) => t.id === at)?.slots ?? []) if (slot?.key != null) next.push(slot.key);
  }
  return false;
}

/** The effects that can hear another track (`EffectKind::takes_key`). */
const TAKES_KEY: readonly EffectKind[] = ["compressor", "gate", "multiband", "dynamicEq"];

/** `SelectedInsert.keyChoices`: every other track for an effect on a track that can hear one, else null. */
export function fakeKeyChoices(tracks: Tracks, insert: InsertRef, effect: EffectKind): KeyChoice[] | null {
  const strip = insert.strip;
  if (strip.kind !== "track" || !TAKES_KEY.includes(effect)) return null;
  return tracks.filter((t) => t.id !== strip.id).map((t) => ({ track: t.id, usable: !dependsOn(tracks, t.id, strip.id) }));
}

export function reduceKey(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  if (command.type !== "setKey") return null;
  const nothing = { changes: [], row: null };
  if (state.transport.state === "recording" || state.transport.state === "countIn") return nothing;
  const strip = command.insert.strip;
  if (strip.kind !== "track") return nothing;
  const song = structuredClone(state.song);
  const slot = song.tracks.find((t) => t.id === strip.id)?.slots[command.insert.slot];
  if (!slot || slot.effect.kind !== "builtin" || slot.key === command.source) return nothing;
  const choices = fakeKeyChoices(song.tracks, command.insert, slot.effect.effect);
  if (choices === null || (command.source !== null && !choices.some((c) => c.track === command.source && c.usable))) return nothing;
  slot.key = command.source;
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  const changes: Change[] = [{ section: "song", value: song }];
  const params = structuredClone(state.params);
  const sel = params.selected;
  if (sel?.kind === "builtin") {
    sel.keyChoices = fakeKeyChoices(song.tracks, sel.insert, sel.effect);
    changes.push({ section: "params", value: params });
  }
  const track = song.tracks.find((t) => t.id === strip.id)!;
  const row: HistoryRow = {
    index: song.undoCount,
    step: song.undoCount,
    name: { kind: "setKey" },
    what: { kind: "effect", effect: { kind: "builtin", effect: slot.effect.effect } },
    place: { kind: "track", track: { number: track.number, name: track.name } },
  };
  return { changes, row };
}
