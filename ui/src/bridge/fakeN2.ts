// The fake's 「弾き直し」 (round 14 N2): `setReplay` and `replayPlayed` on the clip 「サビ」 of the scene `r14N2` (two hands over two bars;
// the right hand of bar 6 was played again along with the song, as the sample of the proposal card N2). The fake holds no keys and does not
// work out which notes a replay replaces (Rust's rule is `meloet_model::record::replay`): the scene says them, and `replayPlayed` puts in
// what `pianoRoll.replay` says.

import type { FakeState, FakeTake } from "./fake";
import type { Change, Command, HistoryRow, ReplayView } from "./types";

const TPQ = 1920;
const BAR = 4 * TPQ;

export const N2_CLIP = 881;
export const N2_TAKE = 882;
/** The clip starts at bar 5. */
export const N2_START = 4 * BAR;

/** Two bars: the left hand holds two long notes a bar, the right hand plays eighths; in the second bar two of them are wrong. */
export function n2Take(): FakeTake {
  const notes: FakeTake["notes"] = [];
  for (let bar = 0; bar < 2; bar++) {
    notes.push({ start: bar * BAR, length: BAR - 60, key: bar === 0 ? 36 : 38, velocity: 84 });
    notes.push({ start: bar * BAR, length: BAR - 60, key: bar === 0 ? 43 : 45, velocity: 80 });
    const line = bar === 0 ? [60, 62, 64, 65, 67, 65, 64, 62] : [60, 64, 66, 67, 65, 63, 64, 60];
    line.forEach((key, i) => notes.push({ start: bar * BAR + i * (TPQ / 2) + ((i * 37) % 50), length: TPQ / 2 - 80, key, velocity: 88 + ((i * 7) % 20) }));
  }
  notes.sort((a, b) => a.start - b.start || a.key - b.key);
  return { id: N2_TAKE, length: 2 * BAR, notes };
}

/** What was played again: the right hand of the second bar, with the two wrong notes right. Every right-hand note of that bar goes. */
export function fakeReplay(take: FakeTake): ReplayView {
  const goes = take.notes.flatMap((n, i) => (n.start >= BAR && n.key >= 60 ? [i] : []));
  const line = [60, 64, 65, 67, 65, 64, 64, 60];
  const comes = line.map((key, i) => ({ start: N2_START + BAR + i * (TPQ / 2) + ((i * 53) % 60), length: TPQ / 2 - 100, key, velocity: 90 + ((i * 5) % 16) }));
  return { goes, comes };
}

/** The two commands. `null`: not one of them. */
export function reduceN2(state: FakeState, command: Command, takes: Map<number, FakeTake>): { changes: Change[]; row: HistoryRow | null } | null {
  if (command.type !== "setReplay" && command.type !== "replayPlayed") return null;
  const nothing = { changes: [], row: null };
  const transport = structuredClone(state.transport);
  if (command.type === "setReplay") {
    transport.replay = { ...transport.replay, on: command.on };
    if (command.on) transport.overdub = false;
    return { changes: [{ section: "transport", value: transport }], row: null };
  }
  const busy = transport.state === "countIn" || transport.state === "recording";
  const replay = state.pianoRoll.replay;
  const song = structuredClone(state.song);
  const clip = song.tracks.flatMap((t) => t.clips).find((c) => c.id === state.arrange.pianoRollClip);
  const shown = clip ? takes.get(clip.takeId) : undefined;
  if (busy || !transport.replay.canPutPlayed || !replay || !clip || !shown) return nothing;
  const gone = new Set(replay.goes);
  const zero = clip.start + clip.takeOffset;
  const notes = [...shown.notes.filter((_, i) => !gone.has(i)), ...replay.comes.map((n) => ({ ...n, start: n.start - zero }))].sort(
    (a, b) => a.start - b.start || a.key - b.key,
  );
  const id = Math.max(0, ...takes.keys(), ...song.tracks.flatMap((t) => [t.id, ...t.clips.map((c) => c.id)])) + 1;
  takes.set(id, { ...shown, id, notes });
  Object.assign(clip, { takeId: id, noteCount: notes.length });
  Object.assign(song, { noteCount: notes.length, undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  transport.replay = { ...transport.replay, canPutPlayed: false };
  transport.canKeepPlayed = false;
  const pianoRoll = { ...structuredClone(state.pianoRoll), take: id, selectedNotes: [], replay: null };
  const track = song.tracks.find((t) => t.clips.some((c) => c.id === clip.id))!;
  const row: HistoryRow = {
    index: song.undoCount,
    step: song.undoCount,
    name: { kind: "replay" },
    what: { kind: "take", number: clip.take },
    place: { kind: "track", track: { number: track.number, name: track.name } },
  };
  return {
    changes: [
      { section: "song", value: song },
      { section: "transport", value: transport },
      { section: "pianoRoll", value: pianoRoll },
    ],
    row,
  };
}
