// Round 14 N7 (no mock; the proposal card): the AI help record of the fake. The fake keeps no marks of who made what: the record is
// made up from the tracks, with the numbers of the card's picture on the first and the third track.

import type { AiCounts, AiRecordView, Change, Command } from "./types";
import type { FakeState } from "./fake";

const NONE: AiCounts = { person: 0, ai: 0, aiEdited: 0, personAiEdited: 0 };

function sum(all: readonly AiCounts[]): AiCounts {
  return all.reduce(
    (a, c) => ({
      person: a.person + c.person,
      ai: a.ai + c.ai,
      aiEdited: a.aiEdited + c.aiEdited,
      personAiEdited: a.personAiEdited + c.personAiEdited,
    }),
    NONE,
  );
}

const NOTE = [
  "AI の使い方（「{name}」）",
  "meloet が、曲の中の記録から書きました。",
  "",
  "作詞：歌詞はありません。",
  "歌：AI は使っていません。",
  "演奏：AI の助けを使いました（ノート {notes} 個のうち、AI が書いた音 24、AI が書いて人が直した音 12）。",
  "制作：AI の助けを使いました（AI が決めた値 6、AI が入れたエフェクト 1）。",
  "",
  "「AI」は AI リンクから入った変更、「人」は画面と鍵盤からの変更です。",
  "",
].join("\n");

export function fakeAiRecord(state: FakeState): AiRecordView {
  const tracks = state.song.tracks.map((t, i) => {
    const vocal = t.kind.kind !== "keys";
    const notes: AiCounts = vocal
      ? NONE
      : i === 0
        ? { ...NONE, person: 412 }
        : i === 2
          ? { person: 60, ai: 24, aiEdited: 12, personAiEdited: 0 }
          : { ...NONE, person: 64 * (i + 1) };
    return { track: t.id, vocal, notes, clips: { ...NONE, person: t.clips.length }, lanes: NONE };
  });
  const notes = sum(tracks.map((t) => t.notes));
  return {
    tracks,
    notes,
    vocalClips: sum(tracks.filter((t) => t.vocal).map((t) => t.clips)),
    lyrics: NONE,
    lanes: NONE,
    effects: { ...NONE, person: 3, ai: 1 },
    values: [
      { kind: { kind: "send" }, ai: 1, aiEdited: 0 },
      { kind: { kind: "effect", effect: "eq4" }, ai: 3, aiEdited: 0 },
      { kind: { kind: "effect", effect: "compressor" }, ai: 2, aiEdited: 0 },
    ],
    text: NOTE.replace("{name}", state.song.name).replace("{notes}", String(notes.person + notes.ai + notes.aiEdited + notes.personAiEdited)),
  };
}

export function reduceAiHelp(state: FakeState, command: Command): Change[] | null {
  switch (command.type) {
    case "openAiRecord":
      return [{ section: "aiHelp", value: { ...state.aiHelp, record: fakeAiRecord(state) } }];
    case "closeAiRecord":
      return [{ section: "aiHelp", value: { ...state.aiHelp, record: null } }];
    case "setAiNoteOnExport":
      return [{ section: "aiHelp", value: { ...state.aiHelp, noteOnExport: command.on } }];
    default:
      return null;
  }
}
