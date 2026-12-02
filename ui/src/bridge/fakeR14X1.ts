// The fake's part of round 14 X1, MIDI files brought in. The fake reads no file: 「MIDI を読みこむ…」 puts up the question of a
// sample file, and its answer only says on the status line what Rust would have brought in (no tracks are made here).
import type { FakeState } from "./fake";
import type { Change, Command, FileDropView, MidiAskView } from "./types";

/** A file at 100 in 3/4 with two changes, over the new song's 96 in 4/4. */
export const FAKE_MIDI_ASK: MidiAskView = {
  id: 1,
  file: "ドラム.mid",
  bpm: 100,
  num: 3,
  den: 4,
  changes: 2,
  songBpm: 96,
  songNum: 4,
  songDen: 4,
};

/** One MIDI file held over the window. */
export const FAKE_MIDI_DROP: FileDropView = { name: "ドラム.mid", addable: true, files: 1, sf2: 0, audio: 0, midi: 1, sfz: 0 };

/** `null`: not this command. */
export function reduceMidiImport(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  const closed: Change = { section: "workspace", value: { ...ws, midiAsk: null } };
  switch (command.type) {
    case "importMidi":
      return ws.midiAsk ? [] : [{ section: "workspace", value: { ...ws, midiAsk: FAKE_MIDI_ASK } }];
    case "answerMidiImport":
      if (ws.midiAsk?.id !== command.ask) return [];
      return [closed, { section: "status", value: { message: { id: "midiImported", file: ws.midiAsk.file, tracks: 3, notes: 812 } } }];
    case "cancelMidiImport":
      return ws.midiAsk ? [closed] : [];
    case "back":
      return ws.midiAsk ? [closed] : null;
    default:
      return null;
  }
}
