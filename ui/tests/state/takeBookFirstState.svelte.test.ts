// The first state reaches the page before connect() has finished (hello → subscribe → snapshot, and the connection is
// handed back only after). What the bands ask of the bridge on that state is answered once the connection is there,
// with no second state.
import { flushSync } from "svelte";
import { expect, it, vi } from "vitest";
import { connect, historyRowBook, installTransport, peekTakeNotes, type ClipView } from "../../src/bridge";
import { createFakeTransport, encodeTake, fakeState } from "../../scenes";
import { TICKS_PER_QUARTER as TPQ } from "../../src/time/ticks";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const { takeNotesBook } = await import("../../src/state/takeBook.svelte");

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

const clip: ClipView = { id: 9, name: "ピアノ", start: 0, end: 4 * TPQ, take: 1, takes: 1, takeId: 3, takeOffset: 0, noteCount: 4, audio: null, comp: [] };

function opened(): ReturnType<typeof fakeState> {
  const s = fakeState();
  s.song = { ...s.song, tracks: [{ ...s.song.tracks[0]!, clips: [clip] }] };
  s.history = { total: 2, redo: 0, current: 2, newest: 2 };
  return s;
}

it("the take of a clip asked for on the first state is fetched and drawn without another state", async () => {
  const state = opened();
  const asked: number[] = [];
  const rowsAsked: [number, number][] = [];
  const fake = createFakeTransport(state);
  installTransport(() => ({
    ...fake,
    takeNotes: async (id) => {
      asked.push(id);
      return encodeTake({ id, length: 4 * TPQ, notes: [0, 1, 2, 3].map((i) => ({ start: i * TPQ, length: TPQ, key: 60 + i, velocity: 80 })) });
    },
    historyRows: async (from, to) => {
      rowsAsked.push([from, to]);
      return [];
    },
  }));

  let notes!: ReturnType<typeof takeNotesBook>;
  const drawn: string[] = [];
  const stop = $effect.root(() => {
    notes = takeNotesBook();
    // As a band draws: again each time the state or the book changes.
    $effect(() => {
      void notes.takeVersion;
      const c = app.current.state?.song.tracks[0]?.clips[0];
      if (!c) return;
      const had = notes.takeFor(c);
      drawn.push(had ? `${had.take.starts.length} notes` : "empty");
    });
  });

  let states = 0;
  await connect({
    onState(next) {
      states += 1;
      app.setState(next);
      // The band draws before connect() has handed back the connection.
      flushSync();
      historyRowBook().want(1, 2);
    },
  });
  await settle();
  flushSync();

  expect(states).toBe(1);
  expect(asked).toEqual([3]);
  expect(peekTakeNotes(3)?.keys.length).toBe(4);
  expect(drawn.at(-1)).toBe("4 notes");
  expect(rowsAsked).toEqual([[1, 2]]);
  stop();
});
