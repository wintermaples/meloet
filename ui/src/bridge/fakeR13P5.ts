// The fake's keyboard knobs (round 13 P5): LearnKnob, CancelKnobLearn and RemoveKnobTie as Rust does them. The fake has no
// keyboard, so no knob is ever turned: a scene puts its ties in place itself (fakeKnobTie).

import type { FakeState } from "./fake";
import type { Change, Command, HistoryRow, KnobTarget, KnobTieView, LaneName, StripName } from "./types";

const busy = (s: FakeState) => s.transport.state === "recording" || s.transport.state === "countIn";

/** A tie of the song as Rust names it; `null` when the song does not have the target's strip. */
export function fakeKnobTie(s: FakeState, channel: number, cc: number, target: KnobTarget, what: LaneName): KnobTieView | null {
  const trackName = (id: number): StripName | null => {
    const track = s.song.tracks.find((tr) => tr.id === id);
    return track ? { kind: "track", track: { number: track.number, name: track.name } } : null;
  };
  const strip = "strip" in target ? target.strip : { kind: "track" as const, id: target.track };
  const name: StripName | null =
    strip.kind === "track" ? trackName(strip.id) : strip.kind === "return" ? { kind: "return", bus: strip.bus } : { kind: "master" };
  return name ? { name: { channel, cc, strip: name, what }, target } : null;
}

/** `null`: not one of these commands. `row`: the step made, at `row.index`. */
export function reduceKnobs(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const nothing = { changes: [], row: null };
  switch (command.type) {
    case "learnKnob": {
      if (busy(state)) return nothing;
      return {
        changes: [
          { section: "keyboards", value: { ...state.keyboards, knobLearning: command.target } },
          { section: "status", value: { message: { id: "knobLearning" } } },
        ],
        row: null,
      };
    }
    case "cancelKnobLearn":
      if (state.keyboards.knobLearning === null) return nothing;
      return {
        changes: [
          { section: "keyboards", value: { ...state.keyboards, knobLearning: null } },
          { section: "status", value: { message: null } },
        ],
        row: null,
      };
    case "removeKnobTie": {
      if (busy(state)) return nothing;
      const song = structuredClone(state.song);
      const gone = song.knobTies.find((t) => t.name.channel === command.channel && t.name.cc === command.cc);
      if (!gone) return nothing;
      song.knobTies = song.knobTies.filter((t) => t !== gone);
      Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
      const row: HistoryRow = {
        index: song.undoCount,
        step: song.undoCount,
        name: { kind: "removeKnob" },
        what: { kind: "knob", tie: gone.name },
        place: { kind: "mixer" },
      };
      return { changes: [{ section: "song", value: song }], row };
    }
    default:
      return null;
  }
}
