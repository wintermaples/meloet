// For the fake: folders, by Rust's rules (`crates/meloet-model/src/folders.rs`, `crates/meloet-core/src/play/folders.rs`).
// Each change of the song is one step and none happens while counting in or recording, but for the M of a folder (as a return's);
// folding and solo are no steps. The fake has no undo, does not check that a drop lands next to the folder, and does not mute its tracks.

import type { FakeState } from "./fake";
import type { Change, Command, FolderView, HistoryRow, SongView } from "../src/bridge/types";

/** A new folder's place in the fake: no effects, unity, the middle. */
export function fakeFolder(id: number, name: string, tracks: number[], more: Partial<FolderView> = {}): FolderView {
  return { id, name, tracks, folded: false, muted: false, soloed: false, gainDb: 0, pan: 0, slots: [null, null, null, null], output: { kind: "master" }, outputBlocked: [id], ...more };
}

/** The folders' tracks in the order of the song, and none left empty. */
function tidy(song: SongView): void {
  const order = song.tracks.map((t) => t.id);
  for (const f of song.folders) f.tracks = order.filter((id) => f.tracks.includes(id));
  song.folders = song.folders.filter((f) => f.tracks.length > 0);
  song.folders.sort((a, b) => order.indexOf(a.tracks[0]!) - order.indexOf(b.tracks[0]!));
  song.tracks.forEach((t, i) => (t.number = i + 1));
}

export function reduceFolders(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const song = structuredClone(state.song);
  const folder = (id: number) => song.folders.find((f) => f.id === id);
  const step = (name: HistoryRow["name"]): { changes: Change[]; row: HistoryRow | null } => {
    Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
    const row: HistoryRow = { index: song.undoCount, step: song.undoCount, name, what: { kind: "none" }, place: { kind: "arrange" } };
    return { changes: [{ section: "song", value: song }], row };
  };
  const quiet = { changes: [{ section: "song", value: song } as Change], row: null };
  const nothing = { changes: [], row: null };
  switch (command.type) {
    case "foldFolder": {
      const f = folder(command.folder);
      if (!f) return nothing;
      f.folded = command.folded;
      return quiet;
    }
    case "toggleFolderMute": {
      const f = folder(command.folder);
      if (!f) return nothing;
      f.muted = !f.muted;
      return step({ kind: f.muted ? "mute" : "unmute" });
    }
    case "toggleFolderSolo": {
      const f = folder(command.folder);
      if (!f) return nothing;
      const members = song.tracks.filter((t) => f.tracks.includes(t.id));
      const all = members.every((t) => t.soloed);
      for (const t of members) t.soloed = !all;
      f.soloed = !all;
      return quiet;
    }
    case "renameFolder": {
      const f = folder(command.folder);
      const name = command.name.trim();
      if (busy || !f || name === "" || name === f.name) return nothing;
      f.name = name;
      return step({ kind: "renameFolder" });
    }
    case "ungroupFolder": {
      if (busy || !folder(command.folder)) return nothing;
      song.folders = song.folders.filter((f) => f.id !== command.folder);
      return step({ kind: "ungroupFolder" });
    }
    case "groupTracks": {
      const chosen = song.tracks.filter((t) => command.tracks.includes(t.id));
      if (busy || chosen.length === 0 || song.folders.length >= 16 || chosen.some((t) => song.folders.some((f) => f.tracks.includes(t.id)))) return nothing;
      const first = song.tracks.indexOf(chosen[0]!);
      const rest = song.tracks.filter((t) => !chosen.includes(t));
      rest.splice(first, 0, ...chosen);
      song.tracks = rest;
      const id = Math.max(900, ...song.folders.map((f) => f.id)) + 1;
      const taken = (n: string) => song.folders.some((f) => f.name === n);
      let name = "フォルダ";
      for (let n = 2; taken(name); n++) name = `フォルダ ${n}`;
      song.folders.push(fakeFolder(id, name, chosen.map((t) => t.id)));
      tidy(song);
      return step({ kind: "groupTracks" });
    }
    case "placeTrack": {
      const from = song.tracks.findIndex((t) => t.id === command.track);
      if (busy || from < 0) return nothing;
      const was = song.folders.find((f) => f.tracks.includes(command.track));
      const [t] = song.tracks.splice(from, 1);
      song.tracks.splice(Math.min(command.to, song.tracks.length), 0, t!);
      if (was) was.tracks = was.tracks.filter((id) => id !== command.track);
      const into = command.folder === null ? undefined : folder(command.folder);
      into?.tracks.push(command.track);
      tidy(song);
      const name = (was?.id ?? null) === command.folder ? "moveTrack" : into ? "intoFolder" : "outOfFolder";
      return step({ kind: name });
    }
    default:
      return null;
  }
}
