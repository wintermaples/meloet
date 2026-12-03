// What the arrange's clips are drawn from, fetched and kept (no drawing): the waveform peaks and the notes being recorded
// (the take notes are state/takeBook.svelte.ts). Each is made once by the arrange, at the place it held this code, and
// lives as long as the arrange.

import { onDestroy } from "svelte";
import { liveNotes, type LiveNotesBook, type SongView } from "../../bridge";
import { current } from "../../state/app.svelte";
import { WaveBook } from "./wavePeaks.svelte";

/** The waveform peaks the arrange draws; it drops those of a song that went. */
export function songWaveBook(ctx: { readonly song: SongView }): WaveBook {
  const waveBook = new WaveBook();
  onDestroy(() => waveBook.stop());
  // Every time the song changes, also drop from the book the peaks the bridge let go of.
  $effect(() => {
    void ctx.song;
    waveBook.trim(ctx.song.serial);
  });
  return waveBook;
}

/** The book of the notes being recorded (asked of the bridge until it is there); `liveVersion` goes up when they change. */
export function liveNotesBook() {
  let book = $state.raw<LiveNotesBook | null>(null);
  let stopBook: (() => void) | null = null;
  let liveVersion = $state(0);
  function ensureBook(): LiveNotesBook | null {
    if (book) return book;
    try {
      const found = liveNotes();
      stopBook = found.listen(() => (liveVersion += 1));
      book = found;
    } catch {
      // Not connected yet. Try again with the next state.
    }
    return book;
  }
  $effect(() => {
    void current.state;
    ensureBook();
  });
  onDestroy(() => stopBook?.());
  return {
    get book() {
      return book;
    },
    get liveVersion() {
      return liveVersion;
    },
    ensureBook,
  };
}
