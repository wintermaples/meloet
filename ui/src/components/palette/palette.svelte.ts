// The command palette (round 14 F1): whether it is open, what is typed, the row the cursor is on, and the operations used lately.
// Only the screen holds it, like the key list. What was used lately is kept while the page lives (not in the song, not in the
// settings file); it is a list of operation ids (operations.ts), newest first.

export const RECENT_MAX = 8;

export const palette = $state({
  open: false,
  query: "",
  /** The index of the row the cursor is on, in the rows shown. */
  at: 0,
  recent: [] as string[],
});

export function openPalette(): void {
  palette.query = "";
  palette.at = 0;
  palette.open = true;
}

export function closePalette(): boolean {
  if (!palette.open) return false;
  palette.open = false;
  return true;
}

export function togglePalette(): void {
  if (!closePalette()) openPalette();
}

/** Puts `id` at the top of the recent list. */
export function noteUsed(id: string): void {
  palette.recent = [id, ...palette.recent.filter((x) => x !== id)].slice(0, RECENT_MAX);
}
