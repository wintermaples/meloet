// The fake's ear-copy desk: `setEarCopy`, `setEarSource`, `setEarSpeed`, `setEarFocus` and `playEarCopy`. Nothing is
// listened to: the notes "found" are a bass line under the low focus and a melody otherwise, from the head of the loop's range, as Rust
// would show them for the scene's made-up part. Not steps (as in Rust); `addNote` from the desk is the fake's own write.

import type { FakeState } from "./fake";
import type { Change, Command, EarCopyView, EarFocus, EarNoteView, EarSource, EarSourceView } from "../src/bridge/types";
import { EAR_MOST_S, EAR_SPEED_LEAST, EAR_SPEED_MOST, EAR_SPEED_START } from "../src/bridge/types";

const TPQ = 1920;

interface Desk {
  on: boolean;
  source: EarSource | null;
  speed: number;
  focus: EarFocus;
  playing: boolean;
  serial: number;
}

const desk: Desk = { on: false, source: null, speed: EAR_SPEED_START, focus: "all", playing: false, serial: 0 };

/** The desk of a scene. */
export function resetEar(on: boolean, focus: EarFocus = "all", playing = false): void {
  Object.assign(desk, { on, source: null, speed: EAR_SPEED_START, focus, playing, serial: playing ? 1 : 0 });
}

/** [beat, beats, cents] from the head of the part. */
const BASS: readonly (readonly [number, number, number])[] = [
  [0, 1, 4006],
  [1, 1, 3994],
  [2, 1, 4311],
  [3, 1, 4502],
  [4, 2, 3797],
  [6, 1, 4003],
  [7, 0.5, 4298],
];
const MELODY: readonly (readonly [number, number, number])[] = [
  [0, 1.5, 7604],
  [1.5, 0.5, 7395],
  [2, 2, 7203],
  [4, 1, 6992],
  [5, 1, 7206],
  [6, 2, 7419],
];

function sourcesOf(state: FakeState): EarSourceView[] {
  const out: EarSourceView[] = [];
  const reference = state.transport.reference.file;
  if (reference) out.push({ source: { kind: "reference" }, name: reference });
  for (const t of state.song.tracks) if (t.kind.kind === "vocal") out.push({ source: { kind: "track", id: t.id }, name: t.name });
  return out;
}

const same = (a: EarSource, b: EarSource) => a.kind === b.kind && (a.kind === "reference" || (b.kind === "track" && a.id === b.id));

/** `pianoRoll.ear` as Rust would make it of the desk and the scene's song; `null` while the desk is closed. */
export function fakeEarView(state: FakeState): EarCopyView | null {
  if (!desk.on) return null;
  const sources = sourcesOf(state);
  const source = (desk.source && sources.find((s) => same(s.source, desk.source!))?.source) ?? sources[0]?.source ?? null;
  const range = state.song.loopRange;
  const seconds = range ? ((range.end - range.start) / TPQ) * (60 / state.timeline.tempoBpm) : 0;
  const state_ = source === null ? "noSource" : range === null ? "noRange" : seconds > EAR_MOST_S ? "tooLong" : "ready";
  const notes: EarNoteView[] =
    state_ === "ready" && range
      ? (desk.focus === "low" ? BASS : MELODY)
          .map(([beat, beats, cents]) => ({ start: range.start + Math.round(beat * TPQ), end: range.start + Math.round((beat + beats) * TPQ), cents }))
          .filter((n) => n.start < range.end)
          .map((n) => ({ ...n, end: Math.min(n.end, range.end) }))
      : [];
  const playing = desk.playing && state_ === "ready";
  return {
    source,
    sources,
    speed: desk.speed,
    focus: desk.focus,
    state: state_,
    from: range?.start ?? null,
    to: range?.end ?? null,
    playing,
    serial: desk.serial,
    heardMs: playing ? Math.round((seconds * 1000 * 100) / desk.speed) : 0,
    notes,
  };
}

/** `null`: not this command. */
export function reduceEarCopy(state: FakeState, command: Command): Change[] | null {
  // A scene with the desk closed.
  if (state.pianoRoll.ear === null) desk.on = false;
  switch (command.type) {
    case "setEarCopy":
      desk.on = command.on;
      if (!command.on) desk.playing = false;
      break;
    case "setEarSource":
      if (sourcesOf(state).some((s) => same(s.source, command.source))) desk.source = command.source;
      break;
    case "setEarSpeed":
      desk.speed = Math.min(EAR_SPEED_MOST, Math.max(EAR_SPEED_LEAST, command.percent));
      if (desk.playing) desk.serial++;
      break;
    case "setEarFocus":
      desk.focus = command.focus;
      if (desk.playing) desk.serial++;
      break;
    case "playEarCopy":
      desk.playing = command.on && desk.on && state.transport.state === "stopped";
      if (desk.playing) desk.serial++;
      break;
    default:
      return null;
  }
  return [{ section: "pianoRoll", value: { ...state.pianoRoll, ear: fakeEarView(state) } }];
}
