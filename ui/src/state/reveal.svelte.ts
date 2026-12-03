// A track the arrange should scroll into view (the command palette jumps to a track). Only the screen holds it;
// Arrange.svelte scrolls its rows and clears it.

export const reveal = $state({ track: null as number | null });

export function revealTrack(track: number): void {
  reveal.track = track;
}
