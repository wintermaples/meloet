// A clip whose take was replaced is drawn from the take it drew last, where that take lay, until the new one's notes are
// here (`takeFor` of state/takeBook.svelte.ts: the arrange's clips and the other tracks' clips in the piano roll).
import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView } from "../../src/bridge";
import { fakeState } from "../../scenes";
import { TICKS_PER_QUARTER as TPQ } from "../../src/time/ticks";
import * as app from "../support/fake-app.svelte";
import { SlowTakes } from "../support/slow-takes";

const book = vi.hoisted(() => ({ takes: null as unknown as import("../support/slow-takes").SlowTakes }));

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));
vi.mock("../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../src/bridge")>()),
  takeNotes: (id: number) => book.takes.get(id),
  peekTakeNotes: (id: number) => book.takes.peek(id),
}));

const { HOLD_MS, takeNotesBook } = await import("../../src/state/takeBook.svelte");

const clip = (id: number, takeId: number, start = 0, takeOffset = 0): ClipView => ({ id, name: "ピアノ", start, end: 16 * TPQ, take: 1, takes: 1, takeId, takeOffset, noteCount: 1, audio: null, comp: [] });

function song(clips: ClipView[], serial = 1): AppState {
  const s = fakeState();
  s.song = { ...s.song, serial, tracks: [{ ...s.song.tracks[0]!, clips }] };
  return s;
}

function patch(s: AppState): AppState {
  book.takes.follow(s);
  app.setState(s);
  flushSync();
  return s;
}

let stop: () => void = () => {};
let notes: ReturnType<typeof takeNotesBook>;
/** The clips a band draws (those in sight), by id. */
let inSight: number[] = [9];
/** Every different picture an effect drew, in order: per clip in sight, the take and where its tick 0 is. */
let seen: string[] = [];
let lastLine = "";

const line = () => {
  void notes.takeVersion;
  const clips = app.current.state?.song.tracks[0]?.clips ?? [];
  return clips
    .filter((c) => inSight.includes(c.id))
    .map((c) => {
      const had = notes.takeFor(c);
      return `clip ${c.id}: ${had ? `take ${had.take.id} at ${had.start + had.takeOffset}` : "empty"}`;
    })
    .join(", ");
};

beforeEach(() => {
  app.reset();
  book.takes = new SlowTakes();
  inSight = [9];
  seen = [];
  lastLine = "";
  stop = $effect.root(() => {
    notes = takeNotesBook();
    $effect(() => {
      const now = line();
      if (now !== lastLine) seen.push((lastLine = now));
    });
  });
});
afterEach(() => {
  stop();
  vi.useRealTimers();
});

/** Clip 9 is drawn from take 3. */
async function drawnThree(): Promise<void> {
  patch(song([clip(9, 3)]));
  await book.takes.arrive(3);
  flushSync();
  expect(seen).toEqual(["clip 9: empty", "clip 9: take 3 at 0"]);
  seen = [];
}

describe("a clip between the state that names its new take and that take's notes", () => {
  it("is drawn from the take before, where it lay, for every frame of the gap; then from the new one", async () => {
    await drawnThree();
    const before = notes.takeFor(clip(9, 3));
    const b = patch(song([clip(9, 4, 480, -240)]));
    for (let frame = 0; frame < 3; frame++) {
      // The very same thing as before the edit: what is made from it is not made again.
      expect(notes.takeFor(b.song.tracks[0]!.clips[0]!)).toBe(before);
      patch({ ...b, transport: { ...b.transport } });
    }
    expect(notes.held()).toBe(1);
    expect(seen).toEqual([]);
    await book.takes.arrive(4);
    flushSync();
    expect(seen).toEqual(["clip 9: take 4 at 240"]);
    expect(notes.held()).toBe(0);
  });

  it("two edits before the first notes arrive: the last drawn take stays, then the newest comes", async () => {
    await drawnThree();
    patch(song([clip(9, 4)]));
    patch(song([clip(9, 5)]));
    await book.takes.arrive(4);
    flushSync();
    expect(seen).toEqual([]);
    await book.takes.arrive(5);
    flushSync();
    expect(seen).toEqual(["clip 9: take 5 at 0"]);
    expect(notes.held()).toBe(0);
  });

  it("undo in the gap: the clip's own take again, and nothing waits", async () => {
    await drawnThree();
    patch(song([clip(9, 4)]));
    expect(notes.held()).toBe(1);
    patch(song([clip(9, 3)]));
    expect(notes.held()).toBe(0);
    await book.takes.arrive(4);
    flushSync();
    expect(seen).toEqual([]);
  });

  it("the held take is drawn even after the bridge let go of it, and is let go of when the new one comes", async () => {
    await drawnThree();
    patch(song([clip(9, 4)]));
    for (let id = 100; id < 120; id++) {
      void book.takes.get(id);
      await book.takes.arrive(id);
      patch(song([clip(9, 4), clip(30, id)]));
    }
    expect(book.takes.peek(3)).toBeUndefined();
    expect(seen).toEqual([]);
    await book.takes.arrive(4);
    flushSync();
    expect(seen).toEqual(["clip 9: take 4 at 0"]);
    expect(notes.held()).toBe(0);
  });

  it("a clip that was never drawn has nothing to hold", async () => {
    patch(song([clip(9, 4)]));
    expect(seen).toEqual(["clip 9: empty"]);
    expect(notes.held()).toBe(0);
  });
});

describe("what is held ends", () => {
  it("another song: clip and take ids start again, so nothing of the song before is drawn", async () => {
    await drawnThree();
    patch(song([clip(9, 4)], 2));
    expect(seen).toEqual(["clip 9: empty"]);
    expect(notes.held()).toBe(0);
  });

  it("the clip went: it is forgotten, and a later clip with its id starts empty", async () => {
    await drawnThree();
    patch(song([]));
    patch(song([clip(9, 4)]));
    expect(seen).toEqual(["", "clip 9: empty"]);
    expect(notes.held()).toBe(0);
  });

  it("the song is closed", async () => {
    await drawnThree();
    app.setState(null);
    flushSync();
    expect(notes.held()).toBe(0);
    patch(song([clip(9, 4)]));
    expect(seen.at(-1)).toBe("clip 9: empty");
  });

  it("Rust has no such take: the clip is empty, and it is not asked for again and again", async () => {
    await drawnThree();
    patch(song([clip(9, 4)]));
    await book.takes.refuse(4);
    flushSync();
    expect(seen).toEqual(["clip 9: empty"]);
    expect(notes.held()).toBe(0);
    // Every drawing while the song is the same asks nothing: Rust's answer is made from the song.
    expect(notes.takeOf(4)).toBeUndefined();
    expect(notes.takeOf(4)).toBeUndefined();
    expect(book.takes.waits(4)).toBe(false);
    expect(book.takes.asked).toEqual([3, 4]);
    // The song changed (an undo can bring the take back): asked again, and drawn once here.
    book.takes.put(4, [[0, TPQ, 60]]);
    patch(song([clip(9, 4)]));
    expect(book.takes.asked).toEqual([3, 4, 4]);
    await book.takes.arrive(4);
    flushSync();
    expect(seen.at(-1)).toBe("clip 9: take 4 at 0");
  });

  it("a refusal of a take asked for the song before does not keep it from the song now", async () => {
    await drawnThree();
    patch(song([clip(9, 4)]));
    patch(song([clip(9, 4)]));
    await book.takes.refuse(4);
    flushSync();
    expect(notes.takeOf(4)).toBeUndefined();
    expect(book.takes.asked).toEqual([3, 4, 4]);
  });

  it("the notes do not come: after HOLD_MS the clip is empty, as before this rule; a second edit does not start the time again", async () => {
    await drawnThree();
    vi.useFakeTimers();
    patch(song([clip(9, 4)]));
    await vi.advanceTimersByTimeAsync(HOLD_MS - 1);
    patch(song([clip(9, 5)]));
    flushSync();
    expect(seen).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    flushSync();
    expect(seen).toEqual(["clip 9: empty"]);
    expect(notes.held()).toBe(0);
    void book.takes.arrive(5);
    await vi.advanceTimersByTimeAsync(1);
    flushSync();
    expect(seen).toEqual(["clip 9: empty", "clip 9: take 5 at 0"]);
  });

  it("a clip out of sight, whose new take nobody asks for, is let go of after HOLD_MS", async () => {
    await drawnThree();
    vi.useFakeTimers();
    inSight = [];
    patch(song([clip(9, 4)]));
    expect(notes.held()).toBe(1);
    expect(book.takes.asked).toEqual([3]);
    await vi.advanceTimersByTimeAsync(HOLD_MS);
    expect(notes.held()).toBe(0);
  });
});
