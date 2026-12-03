// The lines in time (features/timeline/lyrics.ts).
import { describe, expect, it } from "vitest";
import type { LyricView } from "../../../src/bridge";
import { characters, lineEnd, lyricsAt } from "../../../src/features/timeline/lyrics";
import { TempoMap } from "../../../src/time/tempoMap";

const BAR = 4 * 1920;
// 120 per minute in 4/4: a bar is 2 seconds.
const map = new TempoMap({ tempoBpm: 120, meterNum: 4, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
const lyrics: LyricView[] = [
  { id: 1, tick: BAR, text: "あいうえ" },
  { id: 2, tick: 3 * BAR, text: "かき" },
];
const count = lyrics.map((l) => characters(l.text).length);

describe("lyrics in time", () => {
  it("counts a character with its marks as one", () => {
    expect(characters("ほら いま")).toEqual(["ほ", "ら", " ", "い", "ま"]);
    expect(characters("éa")).toHaveLength(2);
  });

  it("ends a line at the next one, the last one 4 bars on", () => {
    expect(lineEnd(lyrics, 0, map)).toBe(3 * BAR);
    expect(lineEnd(lyrics, 1, map)).toBe(7 * BAR);
    const off = [{ id: 1, tick: BAR + 960, text: "x" }];
    expect(lineEnd(off, 0, map)).toBe(5 * BAR + 960);
  });

  it("shows the first line before it starts, nothing lit", () => {
    expect(lyricsAt(lyrics, count, 0, map)).toEqual({ line: 0, next: 1, lit: 0 });
    expect(lyricsAt([], [], 0, map)).toEqual({ line: null, next: null, lit: 0 });
  });

  it("lights one character at a time, linearly from the line's start to the next", () => {
    // Line 1 lasts 2 bars (4 s): a character a second.
    expect(lyricsAt(lyrics, count, BAR, map)).toEqual({ line: 0, next: 1, lit: 1 });
    expect(lyricsAt(lyrics, count, BAR + BAR / 2 - 1, map).lit).toBe(1);
    expect(lyricsAt(lyrics, count, BAR + BAR / 2, map).lit).toBe(2);
    expect(lyricsAt(lyrics, count, 3 * BAR - 1, map).lit).toBe(4);
    expect(lyricsAt(lyrics, count, 3 * BAR, map)).toEqual({ line: 1, next: null, lit: 1 });
    expect(lyricsAt(lyrics, count, 5 * BAR, map)).toEqual({ line: 1, next: null, lit: 2 });
  });

  it("is linear in time, not in ticks, when the tempo moves", () => {
    // 60 for the first bar of the line, then 120: the first bar takes 4 s, the second 2 s.
    const slow = new TempoMap({
      tempoBpm: 60,
      meterNum: 4,
      meterDen: 4,
      headRamp: false,
      tempoPoints: [{ tick: 2 * BAR, tempoBpm: 120, ramp: false }],
      meterChanges: [],
    });
    const two = [{ id: 1, tick: BAR, text: "あいう" }, { id: 2, tick: 3 * BAR, text: "x" }];
    // 6 s for 3 characters: the second lights at 2 s (half a bar), the third at 4 s (the second bar's head).
    expect(lyricsAt(two, [3, 1], BAR + BAR / 2, slow).lit).toBe(2);
    expect(lyricsAt(two, [3, 1], 2 * BAR - 1, slow).lit).toBe(2);
    expect(lyricsAt(two, [3, 1], 2 * BAR, slow).lit).toBe(3);
  });

  it("shows nothing once the last line is over", () => {
    expect(lyricsAt(lyrics, count, 7 * BAR, map)).toEqual({ line: null, next: null, lit: 0 });
  });
});
