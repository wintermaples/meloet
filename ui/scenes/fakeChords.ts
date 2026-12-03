// The fake's side of the chord lane: chords and key changes as Rust keeps them (each change one step with its history row,
// refused while counting in or recording), 「表示 ▸ コードの帯」, and what the layout says of the lane. The fake has no undo, does not read
// chords from notes, and does not move the notes of the tracks that follow the chords.

import type { FakeState } from "./fake";
import type { ChordLaneView, ChordName, ChordView, Change, Command, HistoryRow, KeyChangeView, StepPlace, StepWhat, TimelineView } from "../src/bridge/types";
import { TempoMap } from "../src/time/tempoMap";
import { TICKS_PER_QUARTER } from "../src/time/ticks";

const ARRANGE: StepPlace = { kind: "arrange" };

/** The lane is shown (Rust's `layout_for` extras). */
export function fakeChordsExtras(state: FakeState): { chordsLane: boolean } {
  const lane = state.timeline.chords;
  return { chordsLane: lane.chords.length > 0 || lane.keys.length > 0 || state.workspace.chordsLane };
}

/** The ends of the chords, as Rust gives them: the next chord, or for the last the song's end, at least the end of its own bar. */
export function fakeChordEnds(
  state: { timeline: TimelineView; song: { tracks: readonly { clips: readonly { end: number }[] }[] } },
  chords: readonly Omit<ChordView, "end">[],
): ChordView[] {
  const map = new TempoMap(state.timeline);
  const lastClip = Math.max(0, ...state.song.tracks.flatMap((t) => t.clips.map((c) => c.end)));
  const barAtOrAfter = (tick: number) => {
    const at = map.meterAt(tick);
    return at.barTick === tick ? tick : map.tickOfBar(at.bar + 1);
  };
  return chords.map((c, i) => {
    const next = chords[i + 1];
    const end = next ? next.tick : Math.max(barAtOrAfter(lastClip), barAtOrAfter(c.tick + 1));
    return { ...c, end };
  });
}

/** `null`: not one of these commands. `row`: the step made. */
export function reduceChords(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const ws = state.workspace;
  if (command.type === "setChordsLane") return { changes: ws.chordsLane === command.on ? [] : [{ section: "workspace", value: { ...ws, chordsLane: command.on } }], row: null };
  const tl = state.timeline;
  const lane = tl.chords;
  if (command.type === "selectTimeline" && (command.target?.kind === "chord" || command.target?.kind === "keyChange")) {
    const target = command.target;
    const there = target.kind === "chord" ? lane.chords.some((c) => c.id === target.id) : lane.keys.some((k) => k.id === target.id);
    return { changes: there ? [{ section: "timeline", value: { ...tl, selected: target } }] : [], row: null };
  }
  const deleting = command.type === "deleteTimeline" && (command.target.kind === "chord" || command.target.kind === "keyChange");
  const kinds = ["addChord", "setChord", "moveChord", "addKeyChange", "setKeyChange", "moveKeyChange", "setFollowChords"];
  if (!deleting && !kinds.includes(command.type)) return null;

  const nothing = { changes: [], row: null };
  if (state.transport.state === "recording" || state.transport.state === "countIn") return nothing;
  const map = new TempoMap(tl);
  let next = Math.max(0, ...lane.chords.map((c) => c.id), ...lane.keys.map((k) => k.id), ...tl.markers.map((m) => m.id)) + 2000;
  let chords: Omit<ChordView, "end">[] = lane.chords.map(({ id, tick, chord }) => ({ id, tick, chord }));
  let keys: KeyChangeView[] = [...lane.keys];
  let followers = [...lane.followers];
  let selected = tl.selected;
  let name: HistoryRow["name"];
  let what: StepWhat;
  const chordOf = (id: number): ChordName | null => chords.find((c) => c.id === id)?.chord ?? null;
  const byTick = <T extends { tick: number }>(xs: T[]) => xs.sort((a, b) => a.tick - b.tick);
  switch (command.type) {
    case "addChord": {
      const at = map.meterAt(command.tick);
      const perBeat = (TICKS_PER_QUARTER * 4) / at.den;
      const tick = at.barTick + Math.floor((command.tick - at.barTick) / perBeat) * perBeat;
      if (command.chord.root > 11 || chords.some((c) => c.tick === tick)) return nothing;
      const id = next++;
      chords = byTick([...chords, { id, tick, chord: command.chord }]);
      selected = { kind: "chord", id };
      name = { kind: "writeChord" };
      what = { kind: "chord", chord: command.chord };
      break;
    }
    case "setChord": {
      const from = chordOf(command.id);
      if (!from || (from.root === command.chord.root && from.quality === command.chord.quality)) return nothing;
      chords = chords.map((c) => (c.id === command.id ? { ...c, chord: command.chord } : c));
      selected = { kind: "chord", id: command.id };
      name = { kind: "changeChord" };
      what = { kind: "chordChange", from, to: command.chord };
      break;
    }
    case "moveChord": {
      const c = chords.find((x) => x.id === command.id);
      if (!c || c.tick === command.tick) return nothing;
      chords = byTick(chords.filter((x) => x.id === command.id || x.tick !== command.tick).map((x) => (x.id === command.id ? { ...x, tick: command.tick } : x)));
      selected = { kind: "chord", id: command.id };
      name = { kind: "moveChord" };
      what = { kind: "chord", chord: c.chord };
      break;
    }
    case "addKeyChange": {
      const tick = map.meterAt(command.tick).barTick;
      if (keys.some((k) => k.tick === tick)) return nothing;
      const id = next++;
      keys = byTick([...keys, { id, tick, key: command.key }]);
      selected = { kind: "keyChange", id };
      name = { kind: "writeKeyChange" };
      what = { kind: "key", key: command.key };
      break;
    }
    case "setKeyChange": {
      const k = keys.find((x) => x.id === command.id);
      if (!k || (k.key.root === command.key.root && k.key.mode === command.key.mode)) return nothing;
      keys = keys.map((x) => (x.id === command.id ? { ...x, key: command.key } : x));
      selected = { kind: "keyChange", id: command.id };
      name = { kind: "changeKeyChange" };
      what = { kind: "keyChange", from: k.key, to: command.key };
      break;
    }
    case "moveKeyChange": {
      const k = keys.find((x) => x.id === command.id);
      if (!k || k.tick === command.tick) return nothing;
      keys = byTick(keys.filter((x) => x.id === command.id || x.tick !== command.tick).map((x) => (x.id === command.id ? { ...x, tick: command.tick } : x)));
      selected = { kind: "keyChange", id: command.id };
      name = { kind: "moveKeyChange" };
      what = { kind: "key", key: k.key };
      break;
    }
    case "setFollowChords": {
      if (followers.includes(command.track) === command.on) return nothing;
      followers = command.on ? [...followers, command.track].sort((a, b) => a - b) : followers.filter((t) => t !== command.track);
      const at = state.song.tracks.findIndex((t) => t.id === command.track);
      if (at < 0) return nothing;
      name = { kind: command.on ? "followChords" : "unfollowChords" };
      what = { kind: "track", track: { number: at + 1, name: state.song.tracks[at]!.name } };
      break;
    }
    default: {
      if (command.type !== "deleteTimeline") return null;
      const target = command.target;
      if (target.kind === "chord") {
        const chord = chordOf(target.id);
        if (!chord) return nothing;
        chords = chords.filter((c) => c.id !== target.id);
        name = { kind: "deleteChord" };
        what = { kind: "chord", chord };
      } else if (target.kind === "keyChange") {
        const k = keys.find((x) => x.id === target.id);
        if (!k) return nothing;
        keys = keys.filter((x) => x.id !== target.id);
        name = { kind: "deleteKeyChange" };
        what = { kind: "key", key: k.key };
      } else return null;
      break;
    }
  }
  const has = (s: NonNullable<typeof selected>) =>
    s.kind === "chord" ? chords.some((c) => c.id === s.id) : s.kind === "keyChange" ? keys.some((k) => k.id === s.id) : true;
  if (selected && !has(selected)) selected = null;
  const newLane: ChordLaneView = { chords: fakeChordEnds(state, chords), keys, followers };
  const timeline: TimelineView = { ...tl, chords: newLane, selected };
  const song = { ...state.song, undoCount: state.song.undoCount + 1, redoCount: 0, file: "changed" as const };
  const row: HistoryRow = { index: song.undoCount, step: song.undoCount, name, what, place: ARRANGE };
  return {
    changes: [
      { section: "timeline", value: timeline },
      { section: "song", value: song },
    ],
    row,
  };
}
