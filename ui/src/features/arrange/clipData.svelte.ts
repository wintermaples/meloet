// What the arrange's clips are drawn from, fetched and kept (no drawing): the take notes, the waveform peaks and the notes
// being recorded. Each is made once by the arrange, at the place it held this code, and lives as long as the arrange.

import { onDestroy } from "svelte";
import { liveNotes, peekTakeNotes, takeNotes, type LiveNotesBook, type SongView, type TakeNotes } from "../../bridge";
import { current } from "../../state/app.svelte";
import { WaveBook } from "./wavePeaks.svelte";

/** The notes of takes, fetched once and then kept by id (`takeOf`); `takeVersion` goes up when one arrives. */
export function takeNotesBook() {
  let takeVersion = $state(0);
  const asked = new Set<number>();
  function takeOf(id: number): TakeNotes | undefined {
    const had = peekTakeNotes(id);
    if (had || asked.has(id)) return had;
    asked.add(id);
    try {
      // Remove from asked when it arrives (so it can be fetched again if it is cleaned up later and needed).
      takeNotes(id).then(
        () => {
          asked.delete(id);
          takeVersion += 1;
        },
        () => asked.delete(id),
      );
    } catch {
      asked.delete(id);
    }
    return undefined;
  }
  return {
    get takeVersion() {
      return takeVersion;
    },
    takeOf,
  };
}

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
