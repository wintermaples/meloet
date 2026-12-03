// For the fake: returns added and taken away, sends before or after the fader, and the outputs of tracks and folders,
// by Rust's rules (`crates/meloet-model/src/mixer/routing.rs`). Each change is one step. The fake has no undo and nothing sounds.

import type { FakeState } from "./fake";
import { busIndex, freeBus, returnOf } from "../src/bridge/sends";
import type { AppState, Change, Command, HistoryRow, OutputRef, SendBus, SongView } from "../src/bridge/types";

type FakeReturn = FakeState["song"]["returns"][number];

const sameOutput = (a: OutputRef, b: OutputRef) => (a.kind === "master" ? b.kind === "master" : b.kind === "folder" && a.id === b.id);

/** Whether the sound of the bus of folder `from` comes to the bus of `target`, itself counted. */
function reaches(song: SongView, from: number, target: number): boolean {
  let at: number | null = from;
  for (let n = 0; n <= song.folders.length && at !== null; n++) {
    if (at === target) return true;
    const id: number = at;
    const out: OutputRef | undefined = song.folders.find((f) => f.id === id)?.output;
    at = out?.kind === "folder" ? out.id : null;
  }
  return false;
}

/** `outputBlocked` of every folder, and the outputs that name a folder that is gone back where the strip sits. */
function settle(song: SongView): void {
  const there = (to: OutputRef) => to.kind === "master" || song.folders.some((f) => f.id === to.id);
  for (const t of song.tracks) {
    if (!there(t.output)) {
      const sits = song.folders.find((f) => f.tracks.includes(t.id));
      t.output = sits ? { kind: "folder", id: sits.id } : { kind: "master" };
    }
  }
  for (const f of song.folders) if (!there(f.output)) f.output = { kind: "master" };
  for (const f of song.folders) f.outputBlocked = song.folders.filter((g) => reaches(song, g.id, f.id)).map((g) => g.id);
}

const newReturn = (bus: SendBus, gainDb: number): FakeReturn => ({ bus, gainDb, pan: 0, muted: false, slots: [null, null, null, null], inserts: [null, null, null, null] });

export function reduceRouting(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const song = structuredClone(state.song);
  const step = (name: HistoryRow["name"]): { changes: Change[]; row: HistoryRow | null } => {
    settle(song);
    Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
    const row: HistoryRow = { index: song.undoCount, step: song.undoCount, name, what: { kind: "none" }, place: { kind: "mixer" } };
    return { changes: [{ section: "song", value: song }], row };
  };
  const nothing = { changes: [], row: null };
  switch (command.type) {
    case "addReturn": {
      const bus = freeBus(song);
      if (busy || bus === null) return nothing;
      song.returns.push(newReturn(bus, 0));
      song.returns.sort((a, b) => busIndex(a.bus) - busIndex(b.bus));
      return step({ kind: "addReturn" });
    }
    case "removeReturn": {
      if (busy || command.bus === "a" || command.bus === "b" || !returnOf(song, command.bus)) return nothing;
      song.returns = song.returns.filter((r) => r.bus !== command.bus);
      for (const t of song.tracks) {
        t.sends[busIndex(command.bus)] = null;
        t.sendsPre[busIndex(command.bus)] = false;
      }
      return step({ kind: "removeReturn" });
    }
    case "setSendPre": {
      const track = song.tracks.find((t) => t.id === command.track);
      const at = busIndex(command.bus);
      if (!track || !returnOf(song, command.bus) || track.sendsPre[at] === command.pre) return nothing;
      track.sendsPre[at] = command.pre;
      return step({ kind: command.pre ? "sendBeforeFader" : "sendAfterFader" });
    }
    case "setTrackOutput": {
      const track = song.tracks.find((t) => t.id === command.track);
      const to = command.to;
      if (busy || !track || sameOutput(track.output, to)) return nothing;
      if (to.kind === "folder" && !song.folders.some((f) => f.id === to.id)) return nothing;
      track.output = to;
      return step({ kind: "setOutput" });
    }
    case "setFolderOutput": {
      const folder = song.folders.find((f) => f.id === command.folder);
      const to = command.to;
      if (busy || !folder || sameOutput(folder.output, to)) return nothing;
      if (to.kind === "folder" && (folder.outputBlocked.includes(to.id) || !song.folders.some((f) => f.id === to.id))) return nothing;
      folder.output = to;
      return step({ kind: "setOutput" });
    }
    default:
      return null;
  }
}

/** The scene's song on top of the folders' scene: returns C and D, sends to them, and outputs chosen by hand. */
export function r14M1Song(s: AppState): void {
  const song = s.song as FakeState["song"];
  song.returns.push(newReturn("c", -6), newReturn("d", 0));
  const [piano, bass, drums] = song.tracks;
  if (piano && bass && drums) {
    piano.sends[2] = -9;
    piano.sends[3] = -12;
    piano.sendsPre[3] = true;
    drums.sends[2] = -3;
    drums.sendsPre[2] = true;
    bass.sends[3] = -20;
  }
  for (const t of song.tracks) {
    const sits = song.folders.find((f) => f.tracks.includes(t.id));
    if (sits) t.output = { kind: "folder", id: sits.id };
  }
  const [rhythm, upper] = song.folders;
  if (rhythm && upper) {
    rhythm.output = { kind: "folder", id: upper.id };
    if (piano) piano.output = { kind: "folder", id: rhythm.id };
  }
  settle(song);
}
