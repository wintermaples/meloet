// A MIDI file a plugin dragged out and let go of over the window (src/features/arrange/pluginDrop.ts, audioClipGeom.ts notesTarget):
// the place is a pointer event just before the event or the next one soon after; with none, nothing is sent.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TrackView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { notesTarget } from "../../../src/features/arrange/audioClipGeom";
import { RECENT_MS, WAIT_MS, heardPluginDrop, heardPointer, notesPlaceAt, pointerLeft, setNotesResolver } from "../../../src/features/arrange/pluginDrop";
import type { LaneDims, View } from "../../../src/geom/lanes";
import { mapOf } from "../../../src/time/bars";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const drop = (n: number) => ({ type: "pluginDrop", drop: n }) as const;
let stop: () => void = () => {};

beforeEach(() => {
  vi.useFakeTimers();
  app.sent.length = 0;
  // Over the clip area x > 100: the keys track 7 at x > 400, tick y × 10; elsewhere outside it.
  stop = setNotesResolver((x, y) => (x > 100 ? { track: x > 400 ? 7 : null, tick: y * 10 } : null));
});

afterEach(() => {
  stop();
  pointerLeft();
  vi.runOnlyPendingTimers();
  vi.useRealTimers();
});

describe("where a MIDI file a plugin dragged out was let go of", () => {
  it("a pointer event at most 400 ms before the event says the place: one placePluginDrop", () => {
    heardPointer(500, 30, 1_000);
    heardPluginDrop(drop(3), 1_000 + RECENT_MS);
    heardPointer(600, 40, 1_500);
    vi.advanceTimersByTime(WAIT_MS);
    expect(app.sent).toEqual([{ type: "placePluginDrop", drop: 3, track: 7, tick: 300 }]);
  });

  it("an older one does not: the next pointer event within 1500 ms does, once", () => {
    heardPointer(500, 30, 1_000);
    heardPluginDrop(drop(4), 1_000 + RECENT_MS + 1);
    expect(app.sent).toEqual([]);
    vi.advanceTimersByTime(WAIT_MS - 1);
    heardPointer(200, 50, 2_900);
    heardPointer(500, 60, 2_910);
    expect(app.sent).toEqual([{ type: "placePluginDrop", drop: 4, track: null, tick: 500 }]);
  });

  it("with no pointer event within 1500 ms it was let go of elsewhere: nothing is sent", () => {
    heardPluginDrop(drop(5), 1_000);
    vi.advanceTimersByTime(WAIT_MS);
    heardPointer(500, 30, 2_600);
    expect(app.sent).toEqual([]);
  });

  it("a pointer that left the page says no place; a drop told later takes the place of the one that waits", () => {
    heardPointer(500, 30, 1_000);
    pointerLeft();
    heardPluginDrop(drop(6), 1_100);
    heardPluginDrop(drop(7), 1_200);
    heardPointer(500, 20, 1_300);
    expect(app.sent).toEqual([{ type: "placePluginDrop", drop: 7, track: 7, tick: 200 }]);
  });

  it("outside the arrange's clip area, or with no arrange: new tracks from bar 1", () => {
    heardPointer(50, 30, 1_000);
    heardPluginDrop(drop(8), 1_000);
    stop();
    expect(notesPlaceAt(500, 30)).toEqual({ track: null, tick: 0 });
    expect(app.sent).toEqual([{ type: "placePluginDrop", drop: 8, track: null, tick: 0 }]);
  });

  it("the page's pointer events: a move inside counts, a move outside the page and leaving it do not", () => {
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 500, clientY: 30 }));
    app.emit(drop(9));
    expect(app.sent).toEqual([{ type: "placePluginDrop", drop: 9, track: 7, tick: 300 }]);
    window.dispatchEvent(new MouseEvent("pointerover", { clientX: 500, clientY: 30 }));
    window.dispatchEvent(new MouseEvent("mousemove", { clientX: 500, clientY: -1 }));
    app.emit(drop(10));
    window.dispatchEvent(new MouseEvent("mouseover", { clientX: 600, clientY: 40 }));
    window.dispatchEvent(new MouseEvent("mouseout", { clientX: 600, clientY: 40, relatedTarget: null }));
    app.emit(drop(11));
    vi.advanceTimersByTime(WAIT_MS);
    expect(app.sent).toEqual([
      { type: "placePluginDrop", drop: 9, track: 7, tick: 300 },
      { type: "placePluginDrop", drop: 10, track: 7, tick: 400 },
    ]);
  });

  it("the place in the arrange: the keys track of the row under the pointer and the head of its bar", () => {
    const scene = fakeScene("audioEdit")!.state;
    const tracks = scene.song.tracks as unknown as TrackView[];
    const map = mapOf(scene.timeline);
    const barTick = (tick: number) => map.meterAt(tick).barTick;
    const D: LaneDims = { trackH: 64, inset: 3, hair: 1, mark: 2, nameH: 16, pad: 4, noteH: 2 };
    const V: View = { pxPerTick: 64 / BAR, scrollX: 0, width: 1060 };
    const keys = tracks.findIndex((t) => t.kind.kind === "keys");
    const vocal = tracks.findIndex((t) => t.kind.kind === "vocal");
    // A little right of beat 3 of bar 6.
    expect(notesTarget(V, D, tracks, 5 * 64 + 40, keys * 64 + 20, barTick)).toEqual({ track: tracks[keys]!.id, tick: 5 * BAR });
    expect(notesTarget(V, D, tracks, 5 * 64 + 40, vocal * 64 + 20, barTick)).toEqual({ track: null, tick: 5 * BAR });
    expect(notesTarget(V, D, tracks, -40, tracks.length * 64 + 5, barTick)).toEqual({ track: null, tick: 0 });
  });
});
