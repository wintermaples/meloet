// While recording with 「弾き直し」 (round 14 N2): the notes of the shown take that the keys played so far replace. Rust says the whole set
// each time it changes (`ServerMessage::ReplayGoing`); only the last one counts, and it means something only for the recording and the take
// it names.

import type { ReplayGoing } from "./types";

export class ReplayGoingBook {
  private last: ReplayGoing | null = null;
  private readonly listeners = new Set<() => void>();

  receive(message: ReplayGoing): void {
    this.last = message;
    for (const listener of this.listeners) listener();
  }

  /** The indexes that go in `take` during `recording`, or null when the last message is not about them. The same array until the next message. */
  of(recording: number, take: number): readonly number[] | null {
    const g = this.last;
    return g && g.recording === recording && g.take === take && g.notes.length > 0 ? g.notes : null;
  }

  /** Called after every message. Returns the function that stops it. */
  listen(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}
