// Takes whose notes come when the test says so: the gap between the state that names a new take and its notes.
// Use: mock `takeNotes` and `peekTakeNotes` of src/bridge with `get` and `peek` of one SlowTakes, and call `follow`
// with each state as the bridge does.
import { encodeTake } from "../../scenes";
import type { AppState } from "../../src/bridge";
import { songTakeIds, TakeStore, type TakeNotes } from "../../src/bridge/take";
import { TICKS_PER_QUARTER as TPQ } from "../../src/time/ticks";

/** [start, length, key, velocity] */
export type FakeNote = [number, number, number, number?];

interface Waiting {
  answer(bytes: ArrayBuffer): void;
  refuse(error: Error): void;
}

export class SlowTakes {
  /** Every id asked of Rust, in order. */
  readonly asked: number[] = [];
  private readonly waiting = new Map<number, Waiting[]>();
  private readonly notes = new Map<number, FakeNote[]>();
  private readonly bytes = new Map<number, ArrayBuffer>();
  private serial: number | null = null;
  readonly store = new TakeStore(
    (id) =>
      new Promise<ArrayBuffer>((answer, refuse) => {
        this.asked.push(id);
        const list = this.waiting.get(id) ?? [];
        list.push({ answer, refuse });
        this.waiting.set(id, list);
      }),
  );

  readonly get = (id: number): Promise<TakeNotes> => this.store.get(id);
  readonly peek = (id: number): TakeNotes | undefined => this.store.peek(id);

  /** The notes Rust has for take `id`. */
  put(id: number, notes: FakeNote[]): void {
    this.notes.set(id, notes);
  }

  /** The take binary Rust answers with for take `id` (a take of a fake scene, or one made from it). */
  putBytes(id: number, bytes: ArrayBuffer): void {
    this.bytes.set(id, bytes);
  }

  /** What the bridge does with every state before the screen gets it. */
  follow(state: AppState): void {
    if (state.song.serial !== this.serial) {
      this.serial = state.song.serial;
      this.store.clear();
    }
    const compared = state.pianoRoll.compare?.other;
    this.store.keepOnly(compared === undefined ? songTakeIds(state.song) : [...songTakeIds(state.song), compared]);
  }

  /** Whether an ask for take `id` waits for its answer. */
  waits(id: number): boolean {
    return (this.waiting.get(id)?.length ?? 0) > 0;
  }

  /** The answer for take `id` is handed over; what follows from it has not run yet. */
  answer(id: number): void {
    const list = this.waiting.get(id) ?? [];
    this.waiting.delete(id);
    const notes = this.notes.get(id) ?? [];
    const bytes =
      this.bytes.get(id) ??
      encodeTake({ id, length: 16 * TPQ, notes: notes.map(([start, length, key, velocity]) => ({ start, length, key, velocity: velocity ?? 80 })) });
    for (const w of list) w.answer(bytes);
  }

  /** The notes of take `id` arrive: every ask for it is answered, and what follows from the answer has run. */
  async arrive(id: number): Promise<void> {
    this.answer(id);
    await settle();
  }

  /** Every ask is answered, also those the answers lead to (the origin of a quantized take). */
  async arriveAll(): Promise<void> {
    while (this.waiting.size > 0) await this.arrive([...this.waiting.keys()][0]!);
  }

  /** Rust has no take `id`. */
  async refuse(id: number): Promise<void> {
    const list = this.waiting.get(id) ?? [];
    this.waiting.delete(id);
    for (const w of list) w.refuse(new Error(`no take ${id}`));
    await settle();
  }
}

/** Lets promise chains run to their end (no timer of the code under test is that short). */
export const settle = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));
