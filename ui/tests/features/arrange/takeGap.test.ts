// The arrange between the state that names a clip's new take (an edit of notes) and that take's notes: the clip is drawn
// from the take before, where it lay, and not empty (docs/architecture.md 16; `takeFor` of state/takeBook.svelte.ts).
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, LiveNote } from "../../../src/bridge";
import { arrangeOf } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { watchSlots, type GlSlot } from "../../../src/gl/slot";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import { settle, SlowTakes } from "../../support/slow-takes";

const book = vi.hoisted(() => ({
  takes: null as unknown as import("../../support/slow-takes").SlowTakes,
  /** The notes of the recording that just ended (lap 0). */
  live: [] as unknown[],
}));

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  takeNotes: (id: number) => book.takes.get(id),
  peekTakeNotes: (id: number) => book.takes.peek(id),
  liveNotes: () => ({ listen: () => () => {}, notesOf: (_recording: number, lap: number) => (lap === 0 ? book.live : []) }),
}));

const BAR = 4 * TPQ;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const slots = new Map<HTMLElement, GlSlot>();
let stopWatch: () => void = () => {};
let serial = 100;

beforeEach(() => {
  app.reset();
  book.takes = new SlowTakes();
  book.live = [];
  serial += 1;
  // Three notes in each take, the second at another place in each (a clip draws its notes within their own range of keys).
  for (const id of [3, 4, 5, 8]) book.takes.put(id, [[0, TPQ, 48 + id], [TPQ + id * 120, TPQ / 2, 50 + id], [3 * TPQ, TPQ, 52 + id]]);
  slots.clear();
  stopWatch = watchSlots({
    attach: (node, slot) => slots.set(node, slot),
    update: (node, slot) => slots.set(node, slot),
    detach: (node) => slots.delete(node),
  });
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  stopWatch();
});

const clip = (id: number, takeId: number, fromBar = 1, takeOffset = 0): ClipView => ({
  id,
  name: "イントロ",
  start: (fromBar - 1) * BAR,
  end: (fromBar + 3) * BAR,
  take: 1,
  takes: 1,
  takeId,
  takeOffset,
  noteCount: 3,
  audio: null,
  comp: [],
});

function song(clips: ClipView[], edit?: (s: AppState) => void): AppState {
  return app.stateWith((s) => {
    s.song.serial = serial;
    s.song.tracks[0]!.clips = clips;
    s.arrange = arrangeOf(null);
    edit?.(s);
  });
}

function patch(s: AppState): AppState {
  book.takes.follow(s);
  app.setState(s);
  flushSync();
  return s;
}

/** Every rectangle the arrange's WebGL slots draw (the lanes, the clips and their notes). */
const drawn = () =>
  [...slots]
    .filter(([node]) => target.contains(node))
    .map(([, slot]) => JSON.stringify(slot))
    .join("\n");

async function shown(clips: ClipView[]): Promise<string> {
  patch(song(clips));
  mounted = mount(Arrange, { target });
  flushSync();
  await book.takes.arriveAll();
  flushSync();
  return drawn();
}

describe("a clip of the arrange through the gap", () => {
  it("is drawn exactly as before for every frame until the notes arrive, then from the new take", async () => {
    const before = await shown([clip(9, 3)]);
    const empty = await (async () => {
      // What the gap looked like without this rule: the clip with no notes.
      const s = song([{ ...clip(9, 3), id: 77, takeId: 5000 }]);
      unmount(mounted!);
      slots.clear();
      patch(s);
      mounted = mount(Arrange, { target });
      flushSync();
      const drew = drawn();
      unmount(mounted!);
      slots.clear();
      mounted = null;
      return drew;
    })();
    expect(await shown([clip(9, 3)])).toBe(before);
    expect(before).not.toBe(empty);

    const b = patch(song([clip(9, 4)]));
    expect(drawn()).toBe(before);
    for (let frame = 0; frame < 3; frame++) {
      patch({ ...b, transport: { ...b.transport } });
      await settle();
      flushSync();
      expect(drawn()).toBe(before);
    }
    await book.takes.arrive(4);
    flushSync();
    const after = drawn();
    expect(after).not.toBe(before);
    await settle();
    flushSync();
    expect(drawn()).toBe(after);
  });

  it("an edit that moved the take's 0 and the clip's start: the notes stay where they were in the song, the clip's box is the new one", async () => {
    await shown([clip(9, 3, 2)]);
    // What it would be with the take before read at the new place: every note one bar early.
    const early = await (async () => {
      unmount(mounted!);
      slots.clear();
      mounted = null;
      return shown([{ ...clip(9, 3, 2), start: 0, takeOffset: 0 }]);
    })();
    unmount(mounted!);
    slots.clear();
    mounted = null;
    const widened = await shown([{ ...clip(9, 3, 2), start: 0, takeOffset: BAR }]);
    expect(widened).not.toBe(early);
    unmount(mounted!);
    slots.clear();
    mounted = null;

    await shown([clip(9, 3, 2)]);
    // The clip now starts a bar earlier and the new take's 0 is at the clip's start.
    patch(song([{ ...clip(9, 4, 2), start: 0, takeOffset: 0 }]));
    expect(drawn()).toBe(widened);
  });

  it("a recording ended in the clip: what was just played is drawn until its take arrives, not the take before", async () => {
    await shown([clip(9, 3)]);
    const recording = { id: 1, track: 1, from: 0, clip: 9, lap: 0, take: 2, overdub: false, firstFrame: 0, sampleRate: 48_000 };
    const live: LiveNote[] = [{ lap: 0, index: 0, start: 0, length: TPQ, key: 72, velocity: 90 } as LiveNote];
    book.live = live;
    patch(
      song([clip(9, 3)], (s) => {
        s.transport = { ...s.transport, state: "recording", recording: recording as never };
      }),
    );
    // The recording ends in two states, as core sends them: "stopped" with the clip still naming the take before, then
    // the clip names the new take, whose notes are not here yet.
    patch(song([clip(9, 3)]));
    patch(song([clip(9, 8)]));
    const gap = drawn();
    await book.takes.arrive(8);
    flushSync();
    const arrived = drawn();
    // A later edit of the same clip is held as any other: what was recorded then is not drawn again.
    patch(song([clip(9, 4)]));
    expect(drawn()).toBe(arrived);

    // The same end without a take drawn before the recording: what this gap always looked like.
    unmount(mounted!);
    slots.clear();
    mounted = null;
    serial += 1;
    book.takes = new SlowTakes();
    patch(
      song([clip(9, 3)], (s) => {
        s.transport = { ...s.transport, state: "recording", recording: recording as never };
      }),
    );
    mounted = mount(Arrange, { target });
    flushSync();
    patch(song([clip(9, 3)]));
    patch(song([clip(9, 8)]));
    expect(gap).toBe(drawn());
    expect(gap).not.toBe(arrived);
  });
});
