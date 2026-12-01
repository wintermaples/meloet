// The fake's part of round 14 N1, the take table. The fake cuts and measures nothing: a table comes from a scene
// (`fakeTakeTables`, by clip) and stays as it was set, but for the take each row plays, which follows the clip's comp as
// Rust's `take_over` does. A cell heard is only marked; the fake does not play. None of it is a step.

import type { FakeState } from "./fake";
import type { Change, ClipView, Command, CompPiece, SongView, TakeCell, TakeTableView } from "./types";

/** The tables a scene made, by vocal clip. */
export const fakeTakeTables = new Map<number, TakeTableView>();

const busy = (s: FakeState) => s.transport.state === "recording" || s.transport.state === "countIn";

const clipOf = (song: SongView, id: number): ClipView | undefined => song.tracks.flatMap((t) => t.clips).find((c) => c.id === id);

/** Rust's `take_over`: the take that sounds all along `from..to` of `clip`, `null` when more than one does. */
export function fakeTakeOver(clip: ClipView, from: number, to: number): number | null {
  const pieces: CompPiece[] = clip.comp.length > 0 ? clip.comp : [{ from: 0, take: clip.takeId }];
  const at = pieces.filter((p) => p.from <= from).length - 1;
  const next = pieces[at + 1];
  return at >= 0 && to > from && (!next || next.from >= to) ? pieces[at]!.take : null;
}

/** `table` with the take each row plays in `song` now; the same object when nothing changed, `null` when its clip is gone. */
export function fakeTableFollows(table: TakeTableView | null, song: SongView): TakeTableView | null {
  if (!table) return null;
  const clip = clipOf(song, table.clip);
  if (!clip || (clip.audio?.takes.length ?? 0) < 2) return null;
  const chosen = table.rows.map((row) => fakeTakeOver(clip, row.from, row.to));
  if (table.rows.every((row, i) => row.chosen === chosen[i])) return table;
  return { ...table, rows: table.rows.map((row, i) => ({ ...row, chosen: chosen[i]! })) };
}

const PLAIN: TakeCell = { sung: true, off: null, offMore: 0, late: null, lateMore: 0, clipped: 0, measured: true, best: false };

/**
 * The table of the scene r14N1 for `clip` (three takes, four bars, lyric lines on its first three bars): the rows cut a
 * little before each line, and the marks of the card's sample.
 */
export function fakeTakeTable(track: number, clip: ClipView, bar: number, tpq: number): TakeTableView {
  const firstBar = Math.round(clip.start / bar) + 1;
  const cuts = [0, bar - 180, 2 * bar - 240, clip.end - clip.start];
  const cells: TakeCell[][] = [
    [{ ...PLAIN, off: { tick: clip.start + 2 * tpq, key: 62, cents: -40 } }, { ...PLAIN, best: true }, PLAIN],
    [PLAIN, { ...PLAIN, late: { tick: clip.start + bar, key: 64, ms: 80 } }, { ...PLAIN, best: true }],
    [{ ...PLAIN, best: true }, { ...PLAIN, clipped: 1 }, { ...PLAIN, sung: false, measured: false }],
  ];
  const lines = [
    { line: 701, text: "きみのこえがとどくまで" },
    { line: 702, text: "あしたのそらへ" },
    { line: 703, text: "ほら いま" },
  ];
  const table: TakeTableView = {
    clip: clip.id,
    track,
    state: "ready",
    lines: true,
    guide: true,
    frozen: false,
    takes: (clip.audio?.takes ?? []).map((take) => ({ takeId: take.takeId, number: take.number })),
    rows: lines.map((l, i) => ({ ...l, bar: firstBar + i, from: cuts[i]!, to: cuts[i + 1]!, chosen: null, cells: cells[i]! })),
    heard: null,
  };
  return { ...table, rows: table.rows.map((row) => ({ ...row, chosen: fakeTakeOver(clip, row.from, row.to) })) };
}

/** `null`: not one of these commands. */
export function reduceTakeTable(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  switch (command.type) {
    case "openTakeTable": {
      const clip = clipOf(state.song, command.clip);
      const track = state.song.tracks.find((t) => t.clips.some((c) => c.id === command.clip));
      if (!clip || !track || (clip.audio?.takes.length ?? 0) < 2) return [];
      const made = fakeTakeTables.get(clip.id);
      const table: TakeTableView = made
        ? (fakeTableFollows(made, state.song) ?? made)
        : { clip: clip.id, track: track.id, state: "listening", lines: false, guide: ws.singGuide.track !== null, frozen: false, takes: [], rows: [], heard: null };
      return [{ section: "workspace", value: { ...ws, takeTable: table } }];
    }
    case "closeTakeTable":
      return ws.takeTable ? [{ section: "workspace", value: { ...ws, takeTable: null } }] : [];
    case "hearTakeLine": {
      const table = ws.takeTable;
      const row = table?.rows.find((r) => r.from === command.from);
      const column = table?.takes.findIndex((take) => take.takeId === command.take) ?? -1;
      if (busy(state) || !table || table.clip !== command.clip || table.frozen || !row || !row.cells[column]?.sung) return [];
      return [{ section: "workspace", value: { ...ws, takeTable: { ...table, heard: { from: command.from, take: command.take } } } }];
    }
    default:
      return null;
  }
}
