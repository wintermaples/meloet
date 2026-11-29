// Whether the 「キーの一覧」 dialog (round 12 G1) is open, and what is typed and folded in it. Only the screen holds it,
// like 「meloet について」: it touches neither the song nor the sound. keys/attach.ts calls keyListBack() in the Esc order.

import type { ShownGroupId } from "../../keys/keyList";

export const keyList = $state({
  open: false,
  query: "",
  folded: [] as ShownGroupId[],
  /** Round 14 F2: the id of the operation waiting for its new key. */
  editing: null as string | null,
  /** Why the last key could not be set, on the row of that operation. */
  notice: null as { id: string; text: string } | null,
});

export function openKeyList(): void {
  keyList.query = "";
  keyList.folded = [];
  keyList.editing = null;
  keyList.notice = null;
  keyList.open = true;
}

export function closeKeyList(): void {
  keyList.open = false;
  keyList.editing = null;
  keyList.notice = null;
}

/** Esc: close. false if not open (next turn). */
export function keyListBack(): boolean {
  if (!keyList.open) return false;
  closeKeyList();
  return true;
}

export function toggleKeyGroup(group: ShownGroupId): void {
  keyList.folded = keyList.folded.includes(group) ? keyList.folded.filter((g) => g !== group) : [...keyList.folded, group];
}
