// 「音程を直す」: the voice binary, where the voice is laid in the song, and the mouse over its blobs.

import { describe, expect, it } from "vitest";
import { fakeAudioClip, fakeVocalClip, type FakeAudio } from "../../../scenes/fakeAudio";
import { fakeVoicePitch, fakeVoiceTake, reduceVoice } from "../../../scenes/fakeR13V5";
import type { ClipView, Command } from "../../../src/bridge/types";
import { decodeVoice, encodeVoice, KEEP_VOICES, VoiceStore, type Voice } from "../../../src/bridge/voice";
import { clipFrameAt, cachedSourceMap, followClipOf } from "../../../src/model/follow";
import type { RollGeom } from "../../../src/features/pianoroll/geom";
import { blobsInBox, centsToKey, clipTickAt, dragFix, dragFixCents, fixedNote, hitBlob, layoutVoice, movedCents, noteMidY, VoiceDrag, type VoiceLayout } from "../../../src/features/pianoroll/voice";
import { TempoMap } from "../../../src/time/tempoMap";

const BAR = 7680;
/** 96 a minute: a bar is 2.5 s, 120000 frames at 48 kHz. */
const song = new TempoMap({ tempoBpm: 96, headRamp: false, tempoPoints: [], meterNum: 4, meterDen: 4, meterChanges: [] });
const FILE: FakeAudio = { id: 60, file: "歌.wav", sampleRate: 48000, bits: 24, channels: 1, frames: 480000 };

/** A clip over bars 5–8 that plays the file from its first frame. */
const clipOf = (more: Parameters<typeof fakeAudioClip>[1] = {}): ClipView => fakeVocalClip(30, "歌", 4 * BAR, 8 * BAR, fakeAudioClip(FILE, more));

/** Two notes of a second each from 0.5 s on (59.7 and 62.4), the second moved down a semitone and half flattened; then silence. */
function voice(): Voice {
  const notes = new Float32Array(300).fill(Number.NaN);
  for (let i = 50; i < 150; i++) notes[i] = 59.7;
  for (let i = 150; i < 250; i++) notes[i] = 62.4 + (i % 2 === 0 ? 0.2 : -0.2);
  return {
    take: 31,
    first: 0,
    hop: 480,
    blobs: [
      { from: 23760, to: 71760, note: 59.7, cents: 0, flatten: 0 },
      { from: 71760, to: 119760, note: 62.4, cents: -100, flatten: 50 },
    ],
    notes,
  };
}

const g: RollGeom = { scrollTick: 4 * BAR, ppt: 0.05, topKey: 72, rowH: 16, width: 800, height: 400 };

describe("the voice binary", () => {
  it("goes both ways", () => {
    const v = voice();
    const back = decodeVoice(encodeVoice(v));
    expect(back.take).toBe(31);
    expect([back.first, back.hop]).toEqual([0, 480]);
    expect(back.blobs).toEqual([
      { from: 23760, to: 71760, note: Math.fround(59.7), cents: 0, flatten: 0 },
      { from: 71760, to: 119760, note: Math.fround(62.4), cents: -100, flatten: 50 },
    ]);
    expect(back.notes.length).toBe(300);
    expect(Number.isNaN(back.notes[0]!)).toBe(true);
    expect(back.notes[50]).toBe(Math.fround(59.7));
  });

  it("refuses what is not a voice", () => {
    const bytes = encodeVoice(voice());
    expect(() => decodeVoice(bytes.slice(0, 10))).toThrow(/shorter/);
    expect(() => decodeVoice(bytes.slice(0, bytes.byteLength - 1))).toThrow(/header says/);
    const wrong = new Uint8Array(bytes.slice(0));
    wrong[0] = 2;
    expect(() => decodeVoice(wrong)).toThrow(/kind 2/);
    wrong[0] = 5;
    wrong[1] = 9;
    expect(() => decodeVoice(wrong)).toThrow(/version 9/);
  });

  it("is fetched once a take and kept, the newest ones", async () => {
    const asked: number[] = [];
    const store = new VoiceStore(async (take) => {
      asked.push(take);
      if (take === 99) throw new Error("not found yet");
      return encodeVoice({ ...voice(), take });
    });
    const [a, b] = await Promise.all([store.get(1), store.get(1)]);
    expect(a).toBe(b);
    expect((await store.get(1)).take).toBe(1);
    expect(asked).toEqual([1]);
    await expect(store.get(99)).rejects.toThrow();
    await expect(store.get(99)).rejects.toThrow();
    expect(asked).toEqual([1, 99, 99]);
    for (let take = 2; take <= KEEP_VOICES + 1; take++) await store.get(take);
    // Take 1 was let go of; take 2 is still here.
    expect(store.peek(2)?.take).toBe(2);
    expect(store.peek(1)).toBeUndefined();
    store.clear();
    expect(store.peek(2)).toBeUndefined();
  });
});

describe("the voice laid in the song", () => {
  it("frames of the file are song ticks, the other way round of the waveform's rule", () => {
    for (const clip of [clipOf(), clipOf({ sourceTempo: null }), fakeVocalClip(30, "歌", 6 * BAR, 8 * BAR, fakeAudioClip(FILE), -2 * BAR)]) {
      const source = cachedSourceMap(clip.audio!.sourceTempo);
      for (const frame of [0, 23760, 100000.5, 479999]) {
        const tick = clipTickAt(song, source, clip, frame);
        expect(clipFrameAt(song, source, followClipOf(clip)!, tick)).toBeCloseTo(frame, 3);
      }
    }
    // The clip follows the song's tempo, which is the one it was sung at: a bar is 120000 frames.
    expect(clipTickAt(song, cachedSourceMap(clipOf().audio!.sourceTempo), clipOf(), 120000)).toBeCloseTo(5 * BAR, 6);
  });

  it("blobs and the line are where they are heard, with the clip's semitones", () => {
    const l = layoutVoice(voice(), clipOf(), song);
    expect([l.clip, l.take]).toEqual([30, 31]);
    expect(l.blobs.map((b) => b.from)).toEqual([23760, 71760]);
    expect(l.blobs[0]!.start).toBeCloseTo(4 * BAR + (23760 / 120000) * BAR, 6);
    expect(l.blobs[1]!.end).toBeCloseTo(4 * BAR + (119760 / 120000) * BAR, 6);
    expect(l.blobs[0]!.sung).toBeCloseTo(59.7, 5);
    expect([l.blobs[1]!.cents, l.blobs[1]!.flatten]).toEqual([-100, 50]);
    expect(l.lineTicks.length).toBe(300);
    expect(l.lineTicks[100]).toBeCloseTo(4 * BAR + (48000 / 120000) * BAR, 6);
    // Point 49 is the first blob's (it starts half a point before point 50), point 150 the second's, point 260 nobody's.
    expect([l.lineBlobs[10], l.lineBlobs[50], l.lineBlobs[149], l.lineBlobs[150], l.lineBlobs[260]]).toEqual([-1, 0, 0, 1, -1]);

    const up = layoutVoice(voice(), clipOf({ stretch: { ...clipOf().audio!.stretch, semitones: 2, cents: -50 } }), song);
    expect(up.blobs[0]!.sung).toBeCloseTo(61.2, 5);
    expect(up.lineNotes[60]).toBeCloseTo(61.2, 5);
  });

  it("what the clip does not play is not shown", () => {
    // The clip starts two bars into the take: the first 240000 frames are before it.
    const late = fakeVocalClip(30, "歌", 6 * BAR, 8 * BAR, fakeAudioClip(FILE), -2 * BAR);
    const l = layoutVoice(voice(), late, song);
    expect(l.blobs).toEqual([]);
    expect(l.lineTicks.length).toBe(0);
    // A clip that ends in the middle of the second blob shows it up to its end.
    const short = fakeVocalClip(30, "歌", 4 * BAR, 4 * BAR + BAR * 0.8, fakeAudioClip(FILE));
    const cut = layoutVoice(voice(), short, song);
    expect(cut.blobs.length).toBe(2);
    expect(cut.blobs[1]!.end).toBe(4 * BAR + BAR * 0.8);
    // A fixed range with no pitch in it has no row to be on.
    const v = voice();
    v.blobs[0]!.note = Number.NaN;
    expect(layoutVoice(v, clipOf(), song).blobs.map((b) => b.from)).toEqual([71760]);
  });

  it("the line sounds with its blob's fix", () => {
    const l = layoutVoice(voice(), clipOf(), song);
    const [first, second] = l.blobs as [VoiceLayout["blobs"][0], VoiceLayout["blobs"][0]];
    expect(fixedNote(59.9, first, null)).toBeCloseTo(59.9, 5);
    // Half of the wobble of 0.2 stays, and the note is a semitone down.
    expect(fixedNote(62.6, second, null)).toBeCloseTo(62.4 + 0.1 - 1, 5);
    expect(fixedNote(61, null, null)).toBe(61);
    const moving = { froms: new Set([23760]), change: { kind: "move", cents: 250 } } as const;
    expect(movedCents(first, moving)).toBe(250);
    expect(movedCents(second, moving)).toBe(-100);
    expect(movedCents(second, { froms: new Set([71760]), change: { kind: "move", cents: -5000 } })).toBe(-1200);
    expect(movedCents(first, { froms: new Set([23760]), change: null })).toBe(0);
    expect(fixedNote(59.7, first, moving)).toBeCloseTo(62.2, 5);
  });

  it("a drag without Shift puts each blob on its nearest key, then moves it by the rows", () => {
    const l = layoutVoice(voice(), clipOf(), song);
    const [first, second] = l.blobs as [VoiceLayout["blobs"][0], VoiceLayout["blobs"][0]];
    const both = new Set([23760, 71760]);
    // 59.7 is 30 cents under C; the second sounds at 61.4, 40 over C♯. A row up: C♯ and D.
    const up = { froms: both, change: { kind: "toKey", semitones: 1 } } as const;
    expect([movedCents(first, up), movedCents(second, up)]).toEqual([130, -40]);
    expect(fixedNote(59.7, first, up)).toBeCloseTo(61, 5);
    // Each blob's line moves with it; the wobble that is left stays around the key.
    expect(fixedNote(62.6, second, up)).toBeCloseTo(62 + 0.1, 5);
    expect(movedCents(first, { froms: both, change: { kind: "toKey", semitones: 20 } })).toBe(1200);
    expect(movedCents(second, { froms: both, change: { kind: "toKey", semitones: -20 } })).toBe(-1200);

    // As Rust counts it: the f32 59.7 moved 80 cents is a hair over halfway, so C♯; exactly halfway, the lower key.
    expect(centsToKey(Math.fround(59.7) + 0.8)).toBe(50);
    expect(centsToKey(59.5)).toBe(-50);
    expect(centsToKey(-0.5)).toBe(-50);
    expect(Object.is(centsToKey(61), 0)).toBe(true);
    const half = layoutVoice({ ...voice(), blobs: [{ from: 23760, to: 71760, note: 59.5, cents: 0, flatten: 0 }] }, clipOf(), song).blobs[0]!;
    const at = (semitones: number) => movedCents(half, { froms: both, change: { kind: "toKey", semitones } });
    expect([at(0), at(2)]).toEqual([-50, 150]);
  });
});

describe("the mouse over the blobs", () => {
  const layout = layoutVoice(voice(), clipOf(), song);
  const x = (frame: number) => ((frame / 120000) * BAR) * g.ppt;
  /** The middle of the first blob (at 59.7) and of the second (at 62.4 − 1). */
  const first = { x: x(48000), y: noteMidY(g, 59.7) };
  const second = { x: x(96000), y: noteMidY(g, 61.4) };
  const none = { shift: false, alt: false, mod: false };
  const shift = { ...none, shift: true };

  function rig(busy = false) {
    let selected: number[] = [];
    const sent: Command[] = [];
    const drag = new VoiceDrag({
      layout: () => layout,
      geom: () => g,
      selected: () => selected,
      select: (froms) => (selected = froms),
      busy: () => busy,
      slopPx: () => 2,
      send: (c) => sent.push(c),
    });
    return { drag, sent, selected: () => selected, choose: (froms: number[]) => (selected = froms) };
  }

  it("a pitch is in the middle of its row, and between rows when it is off the note", () => {
    expect(noteMidY(g, 72)).toBe(8);
    expect(noteMidY(g, 60)).toBe(12 * 16 + 8);
    expect(noteMidY(g, 59.5)).toBe(12 * 16 + 16);
  });

  it("finds the blob under the pointer where it is drawn", () => {
    expect(hitBlob(layout, g, first.x, first.y)?.from).toBe(23760);
    expect(hitBlob(layout, g, second.x, second.y)?.from).toBe(71760);
    // Where the second was sung (a semitone above where it is now) there is nothing to press.
    expect(hitBlob(layout, g, second.x, noteMidY(g, 62.4))).toBeNull();
    expect(hitBlob(layout, g, first.x, first.y + 9)).toBeNull();
    expect(hitBlob(layout, g, x(10000), first.y)).toBeNull();
    expect(hitBlob(null, g, first.x, first.y)).toBeNull();
    expect(blobsInBox(layout, g, 0, 0, 800, 400)).toEqual([23760, 71760]);
    expect(blobsInBox(layout, g, first.x - 1, first.y - 1, first.x + 1, first.y + 1)).toEqual([23760]);
    expect(blobsInBox(layout, g, 0, 0, 800, 100)).toEqual([]);
  });

  it("a drag moves by rows of a semitone onto the keys, with Shift by 1 cent, an octave at most", () => {
    expect(dragFix(-16, 16, false)).toEqual({ kind: "toKey", semitones: 1 });
    expect(dragFix(-7, 16, false)).toBeNull();
    expect(dragFix(41, 16, false)).toEqual({ kind: "toKey", semitones: -3 });
    expect(dragFix(-7, 16, true)).toEqual({ kind: "move", cents: 44 });
    expect(dragFix(1.7, 16, true)).toEqual({ kind: "move", cents: -11 });
    expect(dragFix(0.07, 16, true)).toBeNull();
    expect(dragFix(-1000, 16, false)).toEqual({ kind: "toKey", semitones: 12 });
    expect(dragFix(1000, 16, true)).toEqual({ kind: "move", cents: -1200 });
    expect(dragFix(0.1, 16, false)).toBeNull();
    expect([dragFixCents(dragFix(41, 16, false)), dragFixCents(dragFix(-7, 16, true)), dragFixCents(null)]).toEqual([-300, 44, 0]);
  });

  it("a click chooses one blob, Shift adds and takes away, a click on nothing lets go", () => {
    const r = rig();
    r.drag.down(first.x, first.y, none);
    expect(r.selected()).toEqual([23760]);
    expect(r.drag.up()).toBeNull();
    r.drag.down(second.x, second.y, shift);
    r.drag.up();
    expect(r.selected()).toEqual([23760, 71760]);
    // A click on one of several chosen: only it stays, once the press ends without a move.
    r.drag.down(first.x, first.y, none);
    expect(r.selected()).toEqual([23760, 71760]);
    r.drag.up();
    expect(r.selected()).toEqual([23760]);
    r.drag.down(first.x, first.y, shift);
    expect(r.drag.drag).toBeNull();
    expect(r.selected()).toEqual([]);
    r.choose([71760]);
    r.drag.down(x(10000), 5, none);
    r.drag.up();
    expect(r.selected()).toEqual([]);
    expect(r.sent).toEqual([]);
  });

  it("a box chooses what it touches, with Shift on top of what was chosen", () => {
    const r = rig();
    r.drag.down(first.x - 5, first.y - 20, none);
    expect(r.drag.move(first.x + 5, first.y + 20, none)).toBe(true);
    expect(r.drag.box()).toEqual({ x: first.x - 5, y: first.y - 20, w: 10, h: 40 });
    expect(r.drag.shownSelected()).toEqual([23760]);
    expect(r.selected()).toEqual([]);
    r.drag.up();
    expect(r.selected()).toEqual([23760]);
    r.drag.down(second.x - 5, second.y - 20, shift);
    r.drag.move(second.x + 5, second.y + 20, shift);
    expect(r.drag.shownSelected()).toEqual([23760, 71760]);
    // Esc: the box goes and what was chosen stays.
    expect(r.drag.cancel()).toBe(true);
    expect(r.selected()).toEqual([23760]);
    expect(r.drag.cancel()).toBe(false);
  });

  it("dragging the chosen blobs sends one intent on release, and Esc sends none", () => {
    const r = rig();
    r.choose([23760, 71760]);
    r.drag.down(first.x, first.y, none);
    // Still a press.
    expect(r.drag.move(first.x + 1, first.y - 1, none)).toBe(false);
    expect(r.drag.moving()).toBeNull();
    expect(r.drag.move(first.x, first.y - 30, none)).toBe(true);
    expect(r.drag.moving()).toEqual({ froms: new Set([23760, 71760]), change: { kind: "toKey", semitones: 2 } });
    // The same row again: nothing to draw.
    expect(r.drag.move(first.x + 3, first.y - 31, none)).toBe(false);
    expect(r.drag.move(first.x, first.y - 30, shift)).toBe(true);
    expect(r.drag.moving()?.change).toEqual({ kind: "move", cents: 188 });
    expect(r.drag.move(first.x + 3, first.y - 30, shift)).toBe(false);
    expect(r.sent).toEqual([]);
    expect(r.drag.up()).toEqual({ type: "fixPitch", clip: 30, take: 31, blobs: [23760, 71760], change: { kind: "move", cents: 188 } });
    expect(r.sent.length).toBe(1);
    expect(r.selected()).toEqual([23760, 71760]);
    // Without Shift on release: each onto its key, and the rows.
    r.drag.down(first.x, first.y, none);
    r.drag.move(first.x, first.y + 20, none);
    expect(r.drag.up()).toEqual({ type: "fixPitch", clip: 30, take: 31, blobs: [23760, 71760], change: { kind: "toKey", semitones: -1 } });
    expect(r.sent.length).toBe(2);

    r.drag.down(first.x, first.y, none);
    r.drag.move(first.x, first.y + 40, none);
    expect(r.drag.cancel()).toBe(true);
    expect(r.drag.up()).toBeNull();
    // Moved and brought back to where it was: nothing to send.
    r.drag.down(first.x, first.y, none);
    r.drag.move(first.x, first.y + 40, none);
    r.drag.move(first.x, first.y + 3, none);
    expect(r.drag.moving()).toEqual({ froms: new Set([23760, 71760]), change: null });
    expect(r.drag.up()).toBeNull();
    expect(r.sent.length).toBe(2);
    expect(r.selected()).toEqual([23760, 71760]);
  });

  it("while recording a blob is chosen but not moved", () => {
    const r = rig(true);
    r.drag.down(first.x, first.y, none);
    expect(r.selected()).toEqual([23760]);
    expect(r.drag.drag).toBeNull();
  });
});

describe("the fake's fixPitch", () => {
  it("answers a voice and gives a fixed take a new id, one step each", async () => {
    const { createFakeTransport, fakeScene } = await import("../../../scenes/fake");
    const transport = createFakeTransport(fakeScene("r13V5")!.state);
    let state = (await transport.snapshot()).state;
    await transport.subscribe(
      (m) => {
        if (m.kind === "patch") for (const c of m.changes) state = { ...state, [c.section]: c.value };
      },
      () => {},
    );
    // The scene's clip is not shown yet: it is chosen, then the piano roll opens on it.
    expect(state.pianoRoll.voice).toBeNull();
    await transport.send({ type: "selectClip", clip: 96 });
    await transport.send({ type: "toggleBand", band: "pianoRoll" });
    expect(state.workspace.layout.lower.map((b) => b.band)).toEqual(["pianoRoll"]);
    const view = state.pianoRoll.voice!;
    expect(view).toEqual({ clip: 96, take: 97, state: "ready", method: "psola", psola: true, lead: null });
    const got = decodeVoice(await transport.voicePitch(view.take));
    expect(got.blobs.length).toBeGreaterThan(8);
    const moved = got.blobs.filter((b) => b.cents !== 0);
    const flat = got.blobs.filter((b) => b.flatten !== 0);
    expect([moved.length, moved[0]?.cents, flat.length, flat[0]?.flatten]).toEqual([1, -100, 1, 60]);
    await expect(transport.voicePitch(5)).rejects.toThrow();

    const undo = state.song.undoCount;
    const first = got.blobs[0]!;
    const fix = (take: number, change: Extract<Command, { type: "fixPitch" }>["change"]) =>
      transport.send({ type: "fixPitch", clip: view.clip, take, blobs: [first.from], change });
    await fix(view.take, { kind: "move", cents: 200 });
    const take = state.pianoRoll.voice!.take;
    expect(take).not.toBe(view.take);
    expect(state.song.undoCount).toBe(undo + 1);
    expect(state.song.tracks.flatMap((t) => t.clips).find((c) => c.id === view.clip)!.takeId).toBe(take);
    expect(decodeVoice(await transport.voicePitch(take)).blobs[0]!.cents).toBe(200);
    // The take that was there keeps what it had.
    expect(decodeVoice(await transport.voicePitch(view.take)).blobs[0]!.cents).toBe(0);
    // An intent for the old take does nothing; neither does one that changes nothing.
    await fix(view.take, { kind: "move", cents: 100 });
    await fix(take, { kind: "flatten", percent: 0 });
    expect([state.pianoRoll.voice!.take, state.song.undoCount]).toEqual([take, undo + 1]);
    // To the scale (C major): the first note was sung 18 cents under A and is two semitones up, at B less 18 cents.
    await fix(take, { kind: "toScale" });
    expect(decodeVoice(await transport.voicePitch(state.pianoRoll.voice!.take)).blobs[0]!.cents).toBe(200 + Math.round((59 - first.note - 2) * 100));
    // A drag a row up: from B onto C, whatever cents it was off by; the third blob, moved down, comes up onto its key too.
    const third = got.blobs[2]!;
    await transport.send({ type: "fixPitch", clip: view.clip, take: state.pianoRoll.voice!.take, blobs: [first.from, third.from], change: { kind: "toKey", semitones: 1 } });
    const onKeys = decodeVoice(await transport.voicePitch(state.pianoRoll.voice!.take)).blobs;
    expect(state.song.undoCount).toBe(undo + 3);
    expect(Math.abs(first.note + onKeys[0]!.cents / 100 - 60)).toBeLessThanOrEqual(0.005);
    const heard = third.note + third.cents / 100;
    expect(Math.abs(third.note + onKeys[2]!.cents / 100 - (Math.round(heard) + 1))).toBeLessThanOrEqual(0.005);

    fakeVoiceTake(500, 96000);
    expect(decodeVoice(fakeVoicePitch(500)).blobs.every((b) => b.cents === 0 && b.flatten === 0)).toBe(true);
    expect(reduceVoice(state as never, { type: "undo" })).toBeNull();
  });
});
