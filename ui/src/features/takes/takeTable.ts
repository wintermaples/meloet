// The take table (docs/architecture.md 27-33): the words of its cells, where the arrow keys go, and the pieces a
// choice makes. Pure functions; Rust cuts the rows and measures the cells (`WorkspaceView.takeTable`). A choice is `setComp`
// with the pieces the clip plays and the row laid over them (`chooseTake`, the rule of the band 「いいとこ取り」).

import type { ClipView, CompPiece, TakeCell, TakeRow, TakeTableView, TrackView } from "../../bridge";
import { STATUS_JOIN, t } from "../../text";
import { rowProblems } from "../../model/retake";
import { chooseTake, piecesOf, samePieces } from "./comp";

/** 「テイク表 ・ 2 歌 ・ サビ」. */
export function tableTitle(view: TakeTableView, tracks: readonly TrackView[]): string {
  const track = tracks.find((tr) => tr.id === view.track);
  const clip = track?.clips.find((c) => c.id === view.clip);
  return t("takeTable.title", { track: track ? t("track.label", { number: track.number, name: track.name }) : "", clip: clip?.name ?? "" });
}

/** The clip the table is about. */
export function tableClip(view: TakeTableView, tracks: readonly TrackView[]): ClipView | null {
  return tracks.find((tr) => tr.id === view.track)?.clips.find((c) => c.id === view.clip) ?? null;
}

/** The line under the title, when there is something to say. */
export function tableNote(view: TakeTableView): string | null {
  if (view.state === "listening") return t("retake.listening");
  if (view.frozen) return t("takeTable.frozen");
  const notes = [view.lines ? null : t("takeTable.noLines"), view.guide ? null : t("retake.noGuide")];
  return notes.filter((n) => n !== null).join(STATUS_JOIN) || null;
}

/** 「きみのこえが」, or 「フレーズ 2」 for a row that is no lyric line. */
export function rowLabel(row: TakeRow, index: number): string {
  return row.line === null ? t("takeTable.phrase", { number: index + 1 }) : row.text;
}

/**
 * How a cell is graded: not sung there; a clipped place (×); a note off or an entry late (△); nothing found (○), and of
 * those the one 「おすすめで埋める」 takes when its pitch was measured (◎).
 */
export type CellGrade = "none" | "clipped" | "marked" | "good" | "best";

export function cellGrade(cell: TakeCell): CellGrade {
  if (!cell.sung) return "none";
  if (cell.clipped > 0) return "clipped";
  if (cell.off || cell.late) return "marked";
  return cell.best && cell.measured ? "best" : "good";
}

const GRADE_TEXT = {
  none: "takeTable.none",
  clipped: "takeTable.bad",
  marked: "takeTable.marked",
  good: "takeTable.good",
  best: "takeTable.best",
} as const;

/** The small mark of a cell: 「× 割れ」, 「△ 低い ・ 遅い」, 「◎」, 「—」. */
export function cellMark(cell: TakeCell): string {
  const words: string[] = [];
  if (cell.sung && cell.clipped > 0) words.push(t("takeTable.clipped"));
  if (cell.sung && cell.off) words.push(t(cell.off.cents < 0 ? "takeTable.low" : "takeTable.high"));
  if (cell.sung && cell.late) words.push(t("takeTable.late"));
  return [t(GRADE_TEXT[cellGrade(cell)]), words.join(STATUS_JOIN)].filter((s) => s !== "").join(" ");
}

/** What was found in a cell in full, as a row of 「歌い直しリスト」 says it; empty when nothing was. */
export function cellDetail(cell: TakeCell): string {
  return cell.sung ? rowProblems(cell).join(STATUS_JOIN) : "";
}

export interface Cursor {
  row: number;
  column: number;
}

/** Where the cursor is when the table opens: the first row, on the take it plays. */
export function firstCursor(view: TakeTableView): Cursor {
  const column = view.takes.findIndex((take) => take.takeId === view.rows[0]?.chosen);
  return { row: 0, column: Math.max(0, column) };
}

/** `cursor` put inside the table (rows or takes may have gone). */
export function cursorIn(view: TakeTableView, cursor: Cursor): Cursor {
  const inside = (n: number, count: number) => Math.max(0, Math.min(count - 1, n));
  return { row: inside(cursor.row, view.rows.length), column: inside(cursor.column, view.takes.length) };
}

/** Where an arrow key takes the cursor; `null` for another key, and at an edge. */
export function movedCursor(view: TakeTableView, cursor: Cursor, key: string): Cursor | null {
  const by: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
  const step = by[key];
  if (!step) return null;
  const to = cursorIn(view, { row: cursor.row + step[0], column: cursor.column + step[1] });
  return to.row === cursor.row && to.column === cursor.column ? null : to;
}

/** The cell under the cursor, when it is one that can be heard and chosen. */
export function cellAt(view: TakeTableView, cursor: Cursor): { row: TakeRow; take: number } | null {
  const row = view.rows[cursor.row];
  const take = view.takes[cursor.column];
  return row && take && row.cells[cursor.column]?.sung && !view.frozen ? { row, take: take.takeId } : null;
}

/** The pieces `clip` plays (`plays`, else its own) with `take` over `row`; `null` when it plays that already. */
export function chosenPieces(clip: ClipView, row: TakeRow, take: number, plays: readonly CompPiece[] = piecesOf(clip)): CompPiece[] | null {
  const pieces = chooseTake(plays, clip.end - clip.start, row.from, row.to, take);
  return samePieces(pieces, plays) ? null : pieces;
}

/**
 * 「おすすめで埋める」: the pieces `clip` plays (`plays`, else its own) with every row that has a best take filled with it; a
 * row without one keeps what it plays. `null` when the clip plays that already.
 */
export function filledPieces(clip: ClipView, view: TakeTableView, plays: readonly CompPiece[] = piecesOf(clip)): CompPiece[] | null {
  let pieces = [...plays];
  for (const row of view.rows) {
    const best = row.cells.findIndex((c) => c.best);
    const take = view.takes[best];
    if (take) pieces = chooseTake(pieces, clip.end - clip.start, row.from, row.to, take.takeId);
  }
  return samePieces(pieces, plays) ? null : pieces;
}
