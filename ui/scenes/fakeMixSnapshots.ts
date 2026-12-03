// The fake's part of mix snapshots and hearing an old mix. The fake keeps no mixes: `song.mixSnapshots` holds only
// names and `asNow` (a snapshot just saved or applied is as now; the others keep what they had), and hearing a mix changes
// nothing but `workspace.mixListen` (the counts come from a scene). Saving, deleting, renaming and applying are one step each.
// The loudness of the two mixes is made up and measured at once (+1.8 dB); the range takes the bars of the loop, of the
// section box, or 8 bars from bar 1.

import type { FakeState } from "./fake";
import { MIX_MATCH_HERE_BARS, MIX_SNAPSHOTS_MAX, mixSnapshotName } from "../src/bridge/mixSnapshots";
import type { Change, Command, HistoryRow, MixFrom, MixLevelView, MixListenView, MixMatchOver, SongView, StepName, StepWhat, TimelineView } from "../src/bridge/types";
import { mapOf } from "../src/time/bars";

const busy = (s: FakeState) => s.transport.state === "recording" || s.transport.state === "countIn";

const SNAPSHOT_STEPS: readonly Command["type"][] = ["saveMixSnapshot", "deleteMixSnapshot", "renameMixSnapshot", "applyMix"];

/** What the fake's level match reads of a state. */
type LevelScene = { song: Pick<SongView, "loopRange" | "loopOn">; timeline: TimelineView };

/** The level match as the fake makes it up: measured over `over`, the mix heard 1.8 dB louder. */
export function fakeMixLevel(state: LevelScene, over: MixMatchOver, matched = true): MixLevelView {
  const line = (tick: number) => mapOf(state.timeline).barBeatTick(tick).bar;
  const loop = state.song.loopRange;
  const box = over.kind === "section" ? state.timeline.sections.boxes.find((b) => b.marker === over.marker) : undefined;
  const bars =
    over.kind === "loop"
      ? loop && { from: line(loop.start), to: line(loop.end) }
      : over.kind === "here"
        ? { from: 1, to: 1 + MIX_MATCH_HERE_BARS }
        : over.kind === "section"
          ? box && { from: line(box.from), to: line(box.to) }
          : null;
  const there = bars != null || over.kind === "song";
  return { matched, over, bars: bars ?? null, louderDb: there ? 1.8 : null, state: { kind: there ? "measured" : "idle" } };
}

/** What hearing `from` says, as the fake makes it up: 2 strips differ, nothing passed or lost. */
export function fakeMixListen(state: LevelScene, from: MixFrom): MixListenView {
  const over: MixMatchOver = state.song.loopOn && state.song.loopRange ? { kind: "loop" } : { kind: "here" };
  return { from, then: true, strips: 2, passed: 0, lost: 0, level: fakeMixLevel(state, over) };
}

/** `null`: not one of these commands. `row`: the step made, at `row.index`. */
export function reduceMixSnapshots(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  if (!SNAPSHOT_STEPS.includes(command.type)) return null;
  const nothing = { changes: [], row: null };
  if (busy(state)) return nothing;
  const song = structuredClone(state.song);
  const snapshots = song.mixSnapshots;
  const at = (name: string) => snapshots.findIndex((s) => s.name === name.trim());
  const changes: Change[] = [];
  let name: StepName;
  let what: StepWhat;
  switch (command.type) {
    case "saveMixSnapshot": {
      const kept = mixSnapshotName(command.name);
      if (kept === null) return nothing;
      const i = at(kept);
      if (i >= 0) {
        if (!command.overwrite || snapshots[i]!.asNow) return nothing;
        snapshots[i] = { name: kept, asNow: true };
      } else {
        if (snapshots.length >= MIX_SNAPSHOTS_MAX) return nothing;
        snapshots.push({ name: kept, asNow: true });
      }
      name = { kind: "saveMixSnapshot" };
      what = { kind: "name", name: kept };
      break;
    }
    case "deleteMixSnapshot": {
      const i = at(command.name);
      if (i < 0) return nothing;
      const [gone] = snapshots.splice(i, 1);
      name = { kind: "deleteMixSnapshot" };
      what = { kind: "name", name: gone!.name };
      break;
    }
    case "renameMixSnapshot": {
      const i = at(command.name);
      const to = mixSnapshotName(command.to);
      if (i < 0 || to === null || at(to) >= 0) return nothing;
      what = { kind: "renamed", from: snapshots[i]!.name, to };
      snapshots[i] = { ...snapshots[i]!, name: to };
      name = { kind: "renameMixSnapshot" };
      break;
    }
    case "applyMix": {
      const from = command.from;
      if (from.kind === "snapshot") {
        const i = at(from.name);
        if (i < 0 || snapshots[i]!.asNow) return nothing;
        snapshots[i] = { ...snapshots[i]!, asNow: true };
      }
      const strip = command.strip;
      const track = strip?.kind === "track" ? song.tracks.findIndex((t) => t.id === strip.id) : -1;
      name = { kind: "applyMix" };
      what = track >= 0 ? { kind: "strip", strip: { kind: "track", track: { number: track + 1, name: song.tracks[track]!.name } } } : { kind: "none" };
      // Applying ends the listening.
      if (state.workspace.mixListen) changes.push({ section: "workspace", value: { ...state.workspace, mixListen: null } });
      break;
    }
    default:
      return nothing;
  }
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  const row: HistoryRow = { index: song.undoCount, step: song.undoCount, name, what, place: { kind: "mixer" } };
  return { changes: [{ section: "song", value: song }, ...changes], row };
}

/** `null`: not one of these commands. Nothing here is a step. */
export function reduceMixListen(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  const set = (mixListen: MixListenView | null): Change[] =>
    JSON.stringify(mixListen) === JSON.stringify(ws.mixListen) ? [] : [{ section: "workspace", value: { ...ws, mixListen } }];
  switch (command.type) {
    case "listenMix": {
      const from = command.from;
      if (busy(state) || (from.kind === "snapshot" && !state.song.mixSnapshots.some((s) => s.name === from.name))) return [];
      const asNow = from.kind === "snapshot" && state.song.mixSnapshots.some((s) => s.name === from.name && s.asNow);
      return set({ ...fakeMixListen(state, from), strips: asNow ? 0 : 2 });
    }
    case "setListenMixThen":
      return ws.mixListen ? set({ ...ws.mixListen, then: command.then }) : [];
    case "setListenMixMatch":
      return ws.mixListen ? set({ ...ws.mixListen, level: { ...ws.mixListen.level, matched: command.on } }) : [];
    case "measureListenMix":
      return ws.mixListen ? set({ ...ws.mixListen, level: fakeMixLevel(state, command.over, ws.mixListen.level.matched) }) : [];
    case "endListenMix":
      return set(null);
    case "back":
      return ws.mixListen ? set(null) : null;
    default:
      return null;
  }
}
