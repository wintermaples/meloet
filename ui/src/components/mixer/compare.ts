// Round 14 M11 「聞きくらべ」 on the screen (spec 3, "Rules added in round 14"): what the box and the compared slot say. Rust keeps the
// whole state (`WorkspaceView.compare`); none of it is a step, and the song never changes.

import type { Command, CompareView, InsertRef, InsertView } from "../../bridge";
import { t, type TextKey } from "../../text";
import type { MenuEntry } from "../menu/contextMenu.svelte";

/** The same slot of the same strip. */
export function sameInsert(a: InsertRef, b: InsertRef): boolean {
  if (a.slot !== b.slot || a.strip.kind !== b.strip.kind) return false;
  const [x, y] = [a.strip, b.strip];
  if (x.kind === "track" && y.kind === "track") return x.id === y.id;
  if (x.kind === "folder" && y.kind === "folder") return x.id === y.id;
  if (x.kind === "return" && y.kind === "return") return x.bus === y.bus;
  return true;
}

/** The box is about this slot. */
export function comparedHere(compare: CompareView | null, insert: InsertRef): boolean {
  return compare !== null && sameInsert(compare.insert, insert);
}

/** What the compared slot says in place of its name, while what is heard is not what the song has; null otherwise. */
export function slotListenText(compare: CompareView | null, insert: InsertRef, view: InsertView | null): TextKey | null {
  if (view === null || !comparedHere(compare, insert)) return null;
  if (!compare!.heardIn) return "compare.heardOut";
  return view.bypassed ? "compare.heardIn" : null;
}

/** A plugin that is stopped or not on this PC cannot be compared. */
export function comparable(view: InsertView | null): boolean {
  if (view === null) return false;
  return view.effect.kind !== "plugin" || (view.effect.state !== "stopped" && view.effect.state !== "missing");
}

/** The row 「聞きくらべる…」 of a slot's right-click menu. */
export function compareRow(insert: InsertRef, view: InsertView | null, send: (c: Command) => void): MenuEntry {
  return { kind: "row", label: "insert.compare", usable: comparable(view), run: () => send({ type: "compareInsert", insert }) };
}

/** Below this the two count as equally loud (the number is to 0.1 dB). */
const SAME_DB = 0.05;

/** `+1.8 dB`, `1.2 dB` for quieter (the words say which way), with the minus sign of the screen's numbers where one is shown. */
export function compareAmount(louderDb: number): string {
  const tenths = Math.abs(louderDb).toFixed(1);
  return t("common.db", { value: louderDb > 0 ? `+${tenths}` : tenths });
}

/** The line of the result: 「入れると」 「+1.8 dB」 「大きくなっていました」, one sentence when they were as loud, null before the first number. */
export type CompareLine = { kind: "differs"; before: string; amount: string; after: string } | { kind: "same"; text: string };

export function compareLine(compare: CompareView): CompareLine | null {
  const db = compare.louderDb;
  if (db === null) return null;
  if (Math.abs(db) < SAME_DB) return { kind: "same", text: t("compare.same") };
  return { kind: "differs", before: t("compare.ifIn"), amount: compareAmount(db), after: t(db > 0 ? "compare.louder" : "compare.quieter") };
}

/** The thin line under the result: measuring (before the first number, or again after a change), else the card's note. */
export function compareNote(compare: CompareView): TextKey {
  if (compare.measuring) return compare.louderDb === null ? "compare.measuring" : "compare.measuringAgain";
  return "compare.note";
}
