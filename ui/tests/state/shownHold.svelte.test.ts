// An edit of notes puts a new take in the clip, and its notes come a frame or more after the state that names it.
// Until then what is drawn of the take before stays (state/shown.svelte.ts: `take`, `takeClip`, `marks`), and all of it
// changes in the one frame the notes arrive (docs/architecture.md 16).
import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../src/bridge";
import { encodeTake, fakeState } from "../../scenes";
import { HOLD_MS } from "../../src/state/takeBook.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../src/time/ticks";
import * as app from "../support/fake-app.svelte";
import { SlowTakes, settle } from "../support/slow-takes";

const book = vi.hoisted(() => ({ takes: null as unknown as import("../support/slow-takes").SlowTakes }));

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));
vi.mock("../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../src/bridge")>()),
  takeNotes: (id: number) => book.takes.get(id),
  peekTakeNotes: (id: number) => book.takes.peek(id),
}));

const { followShownTake, shown } = await import("../../src/state/shown.svelte");

interface Song {
  serial?: number;
  clip?: number;
  take: number;
  /** `pianoRoll.take` when it is not the clip's take. */
  prTake?: number | null;
  selected?: [number, number][];
  start?: number;
  takeOffset?: number;
  /** Another clip beside the shown one. */
  other?: { id: number; take: number };
}

function song(o: Song): AppState {
  const s = fakeState();
  const clip = (id: number, takeId: number, start: number, takeOffset: number) => ({ id, name: "ピアノ", start, end: 16 * TPQ, take: 1, takes: 1, takeId, takeOffset, noteCount: 3, audio: null, comp: [] });
  const clips = [clip(o.clip ?? 9, o.take, o.start ?? 0, o.takeOffset ?? 0)];
  if (o.other) clips.push(clip(o.other.id, o.other.take, 0, 0));
  s.song = { ...s.song, serial: o.serial ?? 1, tracks: [{ ...s.song.tracks[0]!, clips }] };
  s.arrange = { ...s.arrange, pianoRollClip: o.clip ?? 9 };
  s.pianoRoll = { ...s.pianoRoll, take: o.prTake === undefined ? o.take : o.prTake, selectedNotes: (o.selected ?? []).map(([start, end]) => ({ start, end })) };
  return s;
}

/** One frame: the state arrives (after the bridge let go of the takes it no longer names) and the screen draws. */
function patch(s: AppState): AppState {
  book.takes.follow(s);
  app.setState(s);
  flushSync();
  return s;
}

/** What every drawing reader gets, as one line. */
const drawn = () => `take ${shown.take?.id ?? "-"} at ${shown.takeClip ? shown.takeClip.start + shown.takeClip.takeOffset : "-"} selected ${JSON.stringify(shown.marks?.selectedNotes.map((r) => [r.start, r.end]) ?? null)}`;

let stop: () => void = () => {};
/** Every different view an effect saw, in order (an effect runs once per flush, as a part's drawing does). */
let seen: string[] = [];
let lastLine = "";

beforeEach(() => {
  app.reset();
  book.takes = new SlowTakes();
  for (const id of [3, 4, 5, 7]) book.takes.put(id, [[0, TPQ, 60 + id], [TPQ, TPQ, 62 + id], [2 * TPQ, TPQ, 64 + id]]);
  seen = [];
  lastLine = "";
  stop = $effect.root(() => {
    followShownTake();
    $effect(() => {
      const line = drawn();
      if (line !== lastLine) seen.push((lastLine = line));
    });
  });
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** Take 3 is shown with its first note selected. */
async function shownThree(): Promise<AppState> {
  const a = patch(song({ take: 3, selected: [[0, 1]] }));
  await book.takes.arrive(3);
  flushSync();
  expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
  return a;
}

describe("the gap between the state that names a new take and its notes", () => {
  it("holds the take, its place and what was selected in it for every frame of the gap, then changes all three in one frame", async () => {
    const a = await shownThree();
    const marks = shown.marks;
    const clip = shown.takeClip;
    expect(marks).toBe(a.pianoRoll);
    seen = [];

    // The edit moved the clip's start and the take's 0, and selects another note.
    const b = patch(song({ take: 4, selected: [[1, 2]], start: 480, takeOffset: -240 }));
    for (let frame = 0; frame < 3; frame++) {
      expect(shown.take?.id).toBe(3);
      expect(shown.marks).toBe(marks);
      expect(shown.takeClip).toBe(clip);
      // The clip of the state is the new one at once: only where the take is drawn is held.
      expect(shown.clip?.takeId).toBe(4);
      patch({ ...b, transport: { ...b.transport } });
    }
    expect(seen).toEqual([]);

    await book.takes.arrive(4);
    flushSync();
    expect(shown.marks).toBe(app.current.state!.pianoRoll);
    expect(seen).toEqual(["take 4 at 240 selected [[1,2]]"]);
  });

  it("two edits before the first notes arrive: the last drawn take stays, then the newest comes", async () => {
    await shownThree();
    seen = [];
    patch(song({ take: 4, selected: [[1, 2]] }));
    patch(song({ take: 5, selected: [[2, 3]] }));
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    await book.takes.arrive(4);
    flushSync();
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    await book.takes.arrive(5);
    flushSync();
    expect(seen).toEqual(["take 5 at 0 selected [[2,3]]"]);
  });

  it("undo in the gap: the take before is Rust's again, with the selection undo brought back", async () => {
    await shownThree();
    seen = [];
    patch(song({ take: 4, selected: [[1, 2]] }));
    const back = patch(song({ take: 3, selected: [[0, 2]] }));
    expect(shown.marks).toBe(back.pianoRoll);
    expect(drawn()).toBe("take 3 at 0 selected [[0,2]]");
    // The answer for the take that was undone changes nothing.
    await book.takes.arrive(4);
    flushSync();
    expect(seen).toEqual(["take 3 at 0 selected [[0,2]]"]);
  });

  it("undo to a take the screen still has: no frame draws anything between", async () => {
    await shownThree();
    patch(song({ take: 4, selected: [[1, 2]] }));
    await book.takes.arrive(4);
    flushSync();
    seen = [];
    // Take 3 was put aside by the bridge, not dropped: the answer comes without asking Rust.
    patch(song({ take: 3, selected: [[0, 1]] }));
    expect(drawn()).toBe("take 4 at 0 selected [[1,2]]");
    await settle();
    flushSync();
    expect(seen).toEqual(["take 3 at 0 selected [[0,1]]"]);
    expect(book.takes.asked).toEqual([3, 4]);
  });

  it("the held take is drawn even after the bridge let go of it (the 16 newest are kept, undo may pass many)", async () => {
    await shownThree();
    const held = shown.take;
    patch(song({ take: 4, selected: [[1, 2]] }));
    // Twenty more takes come and go in another clip while take 4 is on its way.
    for (let id = 100; id < 120; id++) {
      book.takes.put(id, [[0, TPQ, 60]]);
      void book.takes.get(id);
      await book.takes.arrive(id);
      patch(song({ take: 4, selected: [[1, 2]], other: { id: 30, take: id } }));
    }
    expect(book.takes.peek(3)).toBeUndefined();
    expect(shown.take).toBe(held);
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    await book.takes.arrive(4);
    flushSync();
    expect(drawn()).toBe("take 4 at 0 selected [[1,2]]");
  });
});

describe("whether an intent may be made from what is drawn (`live`)", () => {
  it("only while the state's piano roll points into the take drawn: not through the gap, again once the notes arrive", async () => {
    await shownThree();
    expect(shown.live).toBe(true);
    patch(song({ take: 4, selected: [[1, 2]] }));
    expect(shown.live).toBe(false);
    await book.takes.arrive(4);
    flushSync();
    expect(shown.live).toBe(true);
  });

  it("not while the take of the clip shown before stays", async () => {
    await shownThree();
    patch(song({ clip: 10, take: 7, selected: [[1, 2]] }));
    expect(drawn()).toBe("take 3 at 0 selected null");
    expect(shown.live).toBe(false);
  });

  it("not once holding ended and the notes are still not here", async () => {
    await shownThree();
    vi.useFakeTimers();
    patch(song({ take: 4, selected: [[1, 2]] }));
    await vi.advanceTimersByTimeAsync(HOLD_MS);
    flushSync();
    expect(drawn()).toBe("take 3 at 0 selected null");
    expect(shown.live).toBe(false);
  });

  it("not when nothing is drawn", async () => {
    patch(song({ take: 3 }));
    expect(drawn()).toBe("take - at 0 selected null");
    expect(shown.live).toBe(false);
  });
});

describe("what is held ends", () => {
  it("another song: nothing of the song before is drawn, also when its ids are the same", async () => {
    await shownThree();
    patch(song({ serial: 2, take: 4, selected: [[1, 2]] }));
    expect(drawn()).toBe("take - at 0 selected null");
    await book.takes.arrive(4);
    flushSync();
    expect(drawn()).toBe("take 4 at 0 selected [[1,2]]");
  });

  it("the song is closed, or the clip went", async () => {
    await shownThree();
    const s = song({ take: 4, selected: [[1, 2]] });
    s.song = { ...s.song, tracks: [{ ...s.song.tracks[0]!, clips: [] }] };
    s.arrange = { ...s.arrange, pianoRollClip: null };
    s.pianoRoll = { ...s.pianoRoll, take: null, selectedNotes: [] };
    patch(s);
    expect(drawn()).toBe("take - at - selected null");
  });

  it("the band shows another clip: the take before stays as it did, where the new clip lies, with nothing selected", async () => {
    await shownThree();
    patch(song({ clip: 10, take: 7, selected: [[1, 2]], start: 960 }));
    expect(drawn()).toBe("take 3 at 960 selected null");
    await book.takes.arrive(7);
    flushSync();
    expect(drawn()).toBe("take 7 at 960 selected [[1,2]]");
  });

  it("the piano roll's take is not the clip's (not an edit of the shown clip)", async () => {
    await shownThree();
    patch(song({ take: 4, prTake: null, selected: [] }));
    expect(drawn()).toBe("take 3 at 0 selected null");
  });

  it("Rust has the new take but not the take it was quantized from: the new take is drawn, with no origin", async () => {
    await shownThree();
    book.takes.putBytes(4, encodeTake({ id: 4, length: 16 * TPQ, origin: 8, notes: [{ start: 0, length: TPQ, key: 61, velocity: 80, from: 0 }] }));
    patch(song({ take: 4, selected: [[0, 1]] }));
    await book.takes.arrive(4);
    expect(book.takes.waits(8)).toBe(true);
    await book.takes.refuse(8);
    flushSync();
    expect(drawn()).toBe("take 4 at 0 selected [[0,1]]");
    expect(shown.origin).toBeNull();
    expect(shown.live).toBe(true);
  });

  it("Rust has no such take: nothing is drawn", async () => {
    await shownThree();
    patch(song({ take: 4, selected: [[1, 2]] }));
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    await book.takes.refuse(4);
    flushSync();
    expect(drawn()).toBe("take - at 0 selected null");
  });

  it("the notes do not come: after HOLD_MS the take before is drawn as it was before this rule (nothing selected, where the clip is now)", async () => {
    await shownThree();
    vi.useFakeTimers();
    patch(song({ take: 4, selected: [[1, 2]], start: 480 }));
    await vi.advanceTimersByTimeAsync(HOLD_MS - 1);
    flushSync();
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    // A second edit does not start the time again.
    patch(song({ take: 5, selected: [[2, 3]], start: 480 }));
    await vi.advanceTimersByTimeAsync(1);
    flushSync();
    expect(drawn()).toBe("take 3 at 480 selected null");
    void book.takes.arrive(5);
    await vi.advanceTimersByTimeAsync(1);
    flushSync();
    expect(drawn()).toBe("take 5 at 480 selected [[2,3]]");
    // The next gap is held again.
    patch(song({ take: 4, selected: [[1, 2]], start: 480 }));
    expect(drawn()).toBe("take 5 at 480 selected [[2,3]]");
  });

  it("no part follows the shown take (the band is closed): nothing is held, and nothing of before is held when it opens again", async () => {
    await shownThree();
    stop();
    app.setState(song({ take: 4, selected: [[1, 2]] }));
    expect(drawn()).toBe("take 3 at 0 selected null");
    stop = $effect.root(() => followShownTake());
    flushSync();
    expect(drawn()).toBe("take 3 at 0 selected null");
    await book.takes.arrive(4);
    flushSync();
    expect(drawn()).toBe("take 4 at 0 selected [[1,2]]");
  });

  it("a recording ended in the shown clip: the recorded take is not an edit of what is drawn, so nothing is held", async () => {
    const a = await shownThree();
    const recording = { id: 1, track: 1, from: 0, clip: 9, lap: 0, take: 2, overdub: true };
    patch({ ...a, transport: { ...a.transport, state: "recording", recording } });
    // Core says "stopped" first, with the clip still naming the take before; the recorded take comes with the next state.
    patch(a);
    expect(drawn()).toBe("take 3 at 0 selected [[0,1]]");
    patch(song({ take: 4, selected: [] }));
    expect(drawn()).toBe("take 3 at 0 selected null");
    await book.takes.arrive(4);
    flushSync();
    // An edit of the recorded take is held as any other.
    patch(song({ take: 5, selected: [[2, 3]] }));
    expect(drawn()).toBe("take 4 at 0 selected []");
  });

  it("not connected: nothing is held", async () => {
    await shownThree();
    vi.spyOn(app.current, "connected", "get").mockReturnValue(false);
    patch(song({ take: 4, selected: [[1, 2]] }));
    expect(drawn()).toBe("take 3 at 0 selected null");
  });
});
