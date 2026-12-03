// The fake's part of 「お手本」 and 「歌い直しリスト」. The fake measures nothing: a list comes from a scene
// (`fakeRetakeLists`, by track) and stays as it was set; 「自動」 picks the first keys track that is not drums or bass.
// A line pressed sets the punch range to the line, turns 「パンチ」 on, selects the list's track and puts the play line at
// the head of the bar before; the fake does not start playing or recording. None of it is a step.

import type { FakeState, FakeTake } from "./fake";
import { BREATH, LINE } from "./fakeVoice";
import type { Change, Command, GuideChoice, RetakeView, SingGuideView } from "../src/bridge/types";
import { TempoMap } from "../src/time/tempoMap";

/** The lists a scene measured, by vocal track. */
export const fakeRetakeLists = new Map<number, RetakeView>();

const busy = (s: FakeState) => s.transport.state === "recording" || s.transport.state === "countIn";

/** Rust's `guide_track`, roughly: the keys track chosen, or for 「自動」 the first keys track that is not drums or bass. */
export function fakeGuideView(state: FakeState, choice: GuideChoice): SingGuideView {
  const keys = state.song.tracks.filter((t) => t.kind.kind === "keys");
  if (choice.kind === "off") return { choice, track: null };
  if (choice.kind === "track") return { choice, track: keys.some((t) => t.id === choice.track) ? choice.track : null };
  const notDrumsOrBass = (t: (typeof keys)[number]) => !["studioKit", "electroKit", "brushKit", "fingerBass", "pickBass", "woodBass", "synthBass"].includes(t.instrument);
  return { choice, track: keys.find(notDrumsOrBass)?.id ?? null };
}

/** `null`: not one of these commands. */
export function reduceRetake(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  switch (command.type) {
    case "setSingGuide": {
      if (command.guide.kind === "track" && !state.song.tracks.some((t) => t.id === (command.guide as { track: number }).track && t.kind.kind === "keys")) return [];
      return [{ section: "workspace", value: { ...ws, singGuide: fakeGuideView(state, command.guide) } }];
    }
    case "openRetakeList": {
      const track = state.song.tracks.find((t) => t.id === command.track);
      if (track?.kind.kind !== "vocal") return [];
      const list = fakeRetakeLists.get(track.id) ?? { track: track.id, state: "listening", sung: 0, rows: [] };
      return [{ section: "workspace", value: { ...ws, retake: list } }];
    }
    case "closeRetakeList":
      return ws.retake ? [{ section: "workspace", value: { ...ws, retake: null } }] : [];
    case "retakeLine": {
      const row = ws.retake?.rows.find((r) => r.line === command.line);
      if (busy(state) || !row || !ws.retake) return [];
      const map = new TempoMap(state.timeline);
      const bar = map.meterAt(row.start).bar;
      const song = { ...state.song, punchRange: { start: row.start, end: row.end }, punchOn: true, playTarget: ws.retake.track };
      return [
        { section: "song", value: song },
        { section: "transport", value: { ...state.transport, position: map.tickOfBar(Math.max(0, bar - 1)) } },
      ];
    }
    default:
      return null;
  }
}

/**
 * The melody the fake's voice sings (LINE of fakeVoice.ts, from 0.3 s, a breath after every third note), in tune, as a take of
 * `seconds` seconds at `ticksPerSecond`: the guide of the scenes.
 */
export function fakeGuideTake(id: number, seconds: number, ticksPerSecond: number): FakeTake {
  const notes: FakeTake["notes"] = [];
  let at = 0.3;
  for (let k = 0; at < seconds; k++) {
    const [length, key] = LINE[k % LINE.length]!;
    const end = Math.min(seconds, at + length);
    notes.push({ start: Math.round(at * ticksPerSecond), length: Math.round((end - at) * ticksPerSecond), key, velocity: 90 });
    at = end + (k % 3 === 2 ? BREATH : 0);
  }
  return { id, length: Math.round(seconds * ticksPerSecond), notes };
}
