// Round 14 X2 for the fake: a keys track whose sound is an outside device, its channel and 「早めに出す」 one step, the MIDI
// clock's port (a setting, not a step), and 「外の音を録る準備」 (a vocal track below with its ● on, one step 「トラックを足す」),
// by Rust's rules (`play/outside.rs`, `state/outside.rs`). Nothing is sent anywhere and the fake has no undo.

import type { FakeState, FakeTrack } from "./fake";
import type { AudioView, Change, Command, HistoryRow, OutPortView, OutsideView } from "./types";

/** The ports of the fake's PC MIDI. */
export const FAKE_OUT_PORTS: readonly OutPortView[] = [
  { id: "reface DX:reface DX MIDI 1", name: "reface DX", portName: "reface DX MIDI 1" },
  { id: "TR-8S:TR-8S MIDI 1", name: "TR-8S", portName: "TR-8S MIDI 1" },
];

/** The first keys track's sound made the first port, channel 1, 12 ms early. */
export function fakeOutsideTrack(track: FakeTrack, port: OutPortView, connected = true): void {
  track.sound = { kind: "outside", port: port.id, name: port.name, channel: 0, earlyMs: 12, connected };
  track.instrument = "sine";
  track.drumKeys = null;
  track.keyNames = null;
}

export function reduceOutside(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const nothing = { changes: [], row: null };
  const song = structuredClone(state.song);
  const step = (name: HistoryRow["name"], track: FakeTrack, extra: Change[] = []) => {
    song.tracks.forEach((t, i) => (t.number = i + 1));
    Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
    const row: HistoryRow = {
      index: song.undoCount,
      step: song.undoCount,
      name,
      what: { kind: "track", track: { number: track.number, name: track.name } },
      place: { kind: "arrange" },
    };
    return { changes: [{ section: "song", value: song } as Change, ...extra], row };
  };
  switch (command.type) {
    case "setOutside": {
      const track = song.tracks.find((t) => t.id === command.track);
      if (busy || !track || track.sound.kind !== "outside") return nothing;
      const now: OutsideView = track.sound;
      const channel = Math.min(15, Math.max(0, command.channel));
      const earlyMs = Math.min(500, Math.max(0, command.earlyMs));
      if (channel === now.channel && earlyMs === now.earlyMs) return nothing;
      track.sound = { ...track.sound, channel, earlyMs };
      return step({ kind: "setOutside" }, track);
    }
    case "prepareOutsideRecording": {
      const at = song.tracks.findIndex((t) => t.id === command.track);
      const own = song.tracks[at];
      if (busy || !own || own.sound.kind !== "outside") return nothing;
      const id = Math.max(0, ...song.tracks.map((t) => t.id)) + 1;
      const made: FakeTrack = {
        ...structuredClone(own),
        id,
        name: `${own.sound.name}の音`,
        clips: [],
        lanes: [],
        kind: { kind: "vocal", input: "mono1", inputReady: true, armed: true, monitor: false },
        sound: { kind: "builtin", instrument: "sine" },
        instrument: "sine",
        keysIn: null,
        freeze: null,
      };
      song.tracks.splice(at + 1, 0, made);
      const said: Change = {
        section: "status",
        value: { message: { id: "outsideRecordingReady", track: { number: at + 2, name: made.name } } },
      };
      return step({ kind: "addTrack" }, made, [said]);
    }
    case "setMidiClock": {
      const port = command.port === null ? null : FAKE_OUT_PORTS.find((p) => p.id === command.port);
      if (port === undefined) return nothing;
      const audio: AudioView = {
        ...state.audio,
        midiClock: port === null ? null : { port: port.id, name: port.name, connected: true },
      };
      return { changes: [{ section: "audio", value: audio }], row: null };
    }
    default:
      return null;
  }
}
