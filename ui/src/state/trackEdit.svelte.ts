// The track whose name box is open, and the tracks chosen with Shift (F2 from the keys, the menus and the palette open the box).

/** The id of the track whose name is being typed (`TrackView::id`), and the tracks chosen with Shift + a press on their heads (empty: only the selected one). */
export const trackEdit = $state({ renaming: null as number | null, chosen: [] as number[] });

export function startRename(track: number): void {
  trackEdit.renaming = track;
}
