// The fake's side of the lyrics lane: the lines as Rust keeps them (each change one step with its history row, refused while
// counting in or recording), the two settings of 「表示」, and what the layout says of the lane and the strip. The fake has no undo.

import type { FakeState } from "./fake";
import { LYRIC_CHARS_MAX } from "../src/bridge/types";
import type { Change, Command, HistoryRow, LyricView, StepPlace, StepWhat, TimelineView } from "../src/bridge/types";
import { TempoMap } from "../src/time/tempoMap";

const ARRANGE: StepPlace = { kind: "arrange" };

/** As Rust keeps a text: control characters as spaces, trimmed, at most LYRIC_CHARS_MAX characters. Null when nothing is left. */
export function fakeLyricText(text: string): string | null {
  // eslint-disable-next-line no-control-regex
  const kept = Array.from(text.replace(/[\u0000-\u001f\u007f-\u009f]/g, " ").trim())
    .slice(0, LYRIC_CHARS_MAX)
    .join("")
    .trimEnd();
  return kept === "" ? null : kept;
}

/** The lane is shown, and the strip is wanted (Rust's `layout_for` extras). */
export function fakeLyricsExtras(state: FakeState): { lyricsLane: boolean; lyricsStrip: boolean } {
  const has = state.timeline.lyrics.length > 0;
  return {
    lyricsLane: has || state.workspace.lyricsLane,
    lyricsStrip: has && state.workspace.lyricsBig && state.transport.state !== "stopped",
  };
}

/** `null`: not one of these commands. `row`: the step made. */
export function reduceLyrics(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const ws = state.workspace;
  if (command.type === "setLyricsLane") return { changes: ws.lyricsLane === command.on ? [] : [{ section: "workspace", value: { ...ws, lyricsLane: command.on } }], row: null };
  if (command.type === "setLyricsBig") return { changes: ws.lyricsBig === command.on ? [] : [{ section: "workspace", value: { ...ws, lyricsBig: command.on } }], row: null };
  const tl = state.timeline;
  if (command.type === "selectTimeline" && command.target?.kind === "lyric") {
    const id = command.target.id;
    return { changes: tl.lyrics.some((l) => l.id === id) ? [{ section: "timeline", value: { ...tl, selected: command.target } }] : [], row: null };
  }
  if (command.type === "selectTimeline" && command.target === null) return { changes: [{ section: "timeline", value: { ...tl, selected: null } }], row: null };
  const lyric = command.type === "deleteTimeline" && command.target.kind === "lyric";
  if (!lyric && !["addLyric", "setLyric", "moveLyric", "pasteLyrics"].includes(command.type)) return null;

  const nothing = { changes: [], row: null };
  if (state.transport.state === "recording" || state.transport.state === "countIn") return nothing;
  const map = new TempoMap(tl);
  const sorted = (lines: LyricView[]) => lines.sort((a, b) => a.tick - b.tick);
  let next = Math.max(0, ...tl.lyrics.map((l) => l.id), ...tl.markers.map((m) => m.id)) + 1000;
  let lyrics = [...tl.lyrics];
  let selected = tl.selected;
  let name: HistoryRow["name"];
  let what: StepWhat;
  const textOf = (id: number) => lyrics.find((l) => l.id === id)?.text ?? "";
  switch (command.type) {
    case "addLyric": {
      const text = fakeLyricText(command.text);
      const tick = map.meterAt(command.tick).barTick;
      if (text === null || lyrics.some((l) => l.tick === tick)) return nothing;
      const id = next++;
      lyrics = sorted([...lyrics, { id, tick, text }]);
      selected = { kind: "lyric", id };
      name = { kind: "writeLyric" };
      what = { kind: "name", name: text };
      break;
    }
    case "setLyric": {
      const text = fakeLyricText(command.text);
      const from = textOf(command.id);
      if (text === null || from === "" || from === text) return nothing;
      lyrics = lyrics.map((l) => (l.id === command.id ? { ...l, text } : l));
      selected = { kind: "lyric", id: command.id };
      name = { kind: "editLyric" };
      what = { kind: "renamed", from, to: text };
      break;
    }
    case "moveLyric": {
      const line = lyrics.find((l) => l.id === command.id);
      if (!line || line.tick === command.tick) return nothing;
      lyrics = sorted(lyrics.filter((l) => l.id === command.id || l.tick !== command.tick).map((l) => (l.id === command.id ? { ...l, tick: command.tick } : l)));
      selected = { kind: "lyric", id: command.id };
      name = { kind: "moveLyric" };
      what = { kind: "name", name: line.text };
      break;
    }
    case "pasteLyrics": {
      const texts = command.text.split(/\r\n|\n|\r/).map(fakeLyricText).filter((t): t is string => t !== null);
      if (texts.length === 0) return nothing;
      const first = map.meterAt(command.tick).bar;
      const added = texts.map((text, k) => ({ id: next++, tick: map.tickOfBar(first + k), text }));
      lyrics = sorted([...lyrics.filter((l) => !added.some((a) => a.tick === l.tick)), ...added]);
      name = { kind: "pasteLyrics" };
      what = { kind: "lines", count: added.length };
      break;
    }
    default: {
      if (command.type !== "deleteTimeline" || command.target.kind !== "lyric") return null;
      const id = command.target.id;
      if (!lyrics.some((l) => l.id === id)) return nothing;
      what = { kind: "name", name: textOf(id) };
      lyrics = lyrics.filter((l) => l.id !== id);
      name = { kind: "deleteLyric" };
      break;
    }
  }
  if (selected?.kind === "lyric" && !lyrics.some((l) => l.id === (selected as { id: number }).id)) selected = null;
  const timeline: TimelineView = { ...tl, lyrics, selected };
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
