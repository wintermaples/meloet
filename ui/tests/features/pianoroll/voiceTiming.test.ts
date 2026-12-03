// The timing of a sung line (docs/architecture.md 27-15): the screen's arithmetic against Rust's table, the
// voice laid where the warp markers put it, a drag of blobs to the side, the fake, the panel, and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeAudioClip, fakeVocalClip, type FakeAudio } from "../../../scenes/fakeAudio";
import { fakeLeadOffsetMs } from "../../../scenes/fakeR4";
import { fakeSetVoiceLead, fakeVoiceBlobs } from "../../../scenes/fakeR13V5";
import type { ClipView } from "../../../src/bridge/types";
import type { Voice } from "../../../src/bridge/voice";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import type { RollGeom } from "../../../src/features/pianoroll/geom";
import { layoutVoice, noteMidY, partAt, timeMove, VoiceDrag, type VoiceLayout } from "../../../src/features/pianoroll/voice";
import { paintVoice, type VoicePicture } from "../../../src/features/pianoroll/voicePaint";
import { voice as voiceState } from "../../../src/features/pianoroll/voice.svelte";
import VoicePanel from "../../../src/features/pianoroll/VoicePanel.svelte";
import { blobsShifted, warpTidied, type BlobPart, type BlobSpan } from "../../../src/model/voiceTime";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import { TempoMap } from "../../../src/time/tempoMap";
import { atOf, type Marker } from "../../../src/time/warpMap";
// Written by `cargo test -p meloet-protocol` from the model's dragged blobs.
import table from "../../fixtures/voice-time-table.json";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BAR = 7680;
const markersOf = (pairs: number[][]): Marker[] => pairs.map(([src, at]) => ({ src: src!, at: at! }));
const pairsOf = (markers: readonly Marker[]) => markers.map((m) => [m.src, m.at]);

describe("the dragged blobs", () => {
  it("are Rust's for every case of the table", () => {
    const blobs = table.blobs as unknown as BlobSpan[];
    expect(table.cases.length).toBeGreaterThan(1000);
    for (const c of table.cases) {
      const got = blobsShifted(markersOf(c.markers), blobs, c.chosen, c.part as BlobPart, c.d);
      const name = JSON.stringify({ ...c, result: undefined });
      if (c.result === null) expect(got, name).toBeNull();
      else expect(got && { markers: pairsOf(warpTidied(got.markers)), went: got.went }, name).toEqual(c.result);
    }
  });

  it("keep a whole blob's length and hold the heads beside it", () => {
    const blobs: BlobSpan[] = [
      [10_000, 20_000],
      [30_000, 40_000],
      [50_000, 60_000],
    ];
    const { markers, went } = blobsShifted([], blobs, [1], "whole", 1500)!;
    expect(went).toBe(1500);
    expect([30_000, 35_000, 40_000].map((f) => atOf(markers, f))).toEqual([31_500, 36_500, 41_500]);
    expect([10_000, 50_000].map((f) => atOf(markers, f))).toEqual([10_000, 50_000]);
    // No further than twice the speed of what is squeezed.
    expect(blobsShifted([], blobs, [1], "whole", 1e9)!.went).toBe(5000);
  });
});

/** 96 a minute: a bar is 2.5 s, 120000 frames at 48 kHz; a sixteenth is 480 ticks, 7500 frames. */
const song = new TempoMap({ tempoBpm: 96, headRamp: false, tempoPoints: [], meterNum: 4, meterDen: 4, meterChanges: [] });
const FILE: FakeAudio = { id: 60, file: "歌.wav", sampleRate: 48000, bits: 24, channels: 1, frames: 480000 };
const clipOf = (warp: Marker[] = []): ClipView => {
  const clip = fakeVocalClip(30, "歌", 4 * BAR, 8 * BAR, fakeAudioClip(FILE));
  clip.audio!.warp = warp;
  return clip;
};
/** Notes of half a second from 0.5 s, 1.2 s and 1.7 s on (the last two touch); `A`, `B` and `C` are where they start. */
const A = 23_760;
const B = 57_360;
const C = 81_360;
function sung(): Voice {
  const notes = new Float32Array(300).fill(Number.NaN);
  for (let i = 50; i < 100; i++) notes[i] = 60;
  for (let i = 120; i < 220; i++) notes[i] = i < 170 ? 62 : 64;
  return {
    take: 31,
    first: 0,
    hop: 480,
    blobs: [
      { from: A, to: 47_760, note: 60, cents: 0, flatten: 0 },
      { from: B, to: C, note: 62, cents: 0, flatten: 0 },
      { from: C, to: 105_360, note: 64, cents: 0, flatten: 0 },
    ],
    notes,
  };
}
const tickOfFrame = (frame: number) => 4 * BAR + (frame / 120_000) * BAR;
const g: RollGeom = { scrollTick: 4 * BAR, ppt: 0.05, topKey: 72, rowH: 16, width: 800, height: 400 };

describe("the voice where the warp markers put it", () => {
  it("is where it was sung with no markers", () => {
    const layout = layoutVoice(sung(), clipOf(), song);
    expect(layout.blobs.map((b) => [b.start, b.end])).toEqual([
      [tickOfFrame(A), tickOfFrame(47_760)],
      [tickOfFrame(B), tickOfFrame(C)],
      [tickOfFrame(C), tickOfFrame(105_360)],
    ]);
    for (const b of layout.blobs) expect([b.head, b.sungStart, b.sungEnd]).toEqual([b.start, b.start, b.end]);
    expect(layout.spans).toEqual([
      [A, 47_760],
      [B, C],
      [C, 105_360],
    ]);
  });

  it("moves a blob and the line with its markers, and keeps where it was sung", () => {
    const warp = warpTidied(blobsShifted([], sung().blobs.map((b) => [b.from, b.to]), [0], "whole", 2400)!.markers);
    const layout = layoutVoice(sung(), clipOf(warp), song);
    const first = layout.blobs[0]!;
    expect(first.start).toBeCloseTo(tickOfFrame(A + 2400), 6);
    expect(first.end).toBeCloseTo(tickOfFrame(47_760 + 2400), 6);
    expect([first.sungStart, first.sungEnd]).toEqual([tickOfFrame(A), tickOfFrame(47_760)]);
    // The next head holds.
    expect(layout.blobs[1]!.start).toBeCloseTo(tickOfFrame(B), 6);
    // The points of the line inside the blob moved with it.
    const at = layout.lineBlobs.indexOf(0);
    expect(layout.lineTicks[at]).toBeCloseTo(tickOfFrame(50 * 480 + 2400), 6);
    expect(layout.placed([]).blobs[0]!.start).toBe(tickOfFrame(A));
  });
});

describe("a drag of blobs to the side", () => {
  const layout = layoutVoice(sung(), clipOf(), song);
  const x = (frame: number) => (tickOfFrame(frame) - g.scrollTick) * g.ppt;
  const none = { shift: false, alt: false, mod: false };
  const shift = { ...none, shift: true };
  const mid = { x: x(36_000), y: noteMidY(g, 60) };

  function rig(with_: Partial<{ busy: boolean; layout: VoiceLayout }> = {}) {
    let selected: number[] = [];
    const sent: { command: Command; markers?: readonly Marker[] }[] = [];
    const drag = new VoiceDrag({
      layout: () => with_.layout ?? layout,
      geom: () => g,
      selected: () => selected,
      select: (froms) => (selected = froms),
      busy: () => with_.busy ?? false,
      slopPx: () => 2,
      edgePx: () => 4,
      snap: (tick) => Math.round(tick / 480) * 480,
      send: (command, markers) => void sent.push({ command, markers }),
    });
    return { drag, sent, selected: () => selected };
  }

  it("the part under the press: the ends within the edge, else the whole", () => {
    const first = layout.blobs[0]!;
    expect(partAt(first, g, x(A) + 1, 4)).toBe("head");
    expect(partAt(first, g, x(47_760) - 1, 4)).toBe("end");
    expect(partAt(first, g, x(36_000), 4)).toBe("whole");
    expect(partAt(first, g, x(36_000), 0)).toBe("whole");
    const { drag } = rig();
    expect(drag.partOver(mid.x, mid.y)).toBe("whole");
    expect(drag.partOver(x(A) + 1, mid.y)).toBe("head");
    expect(drag.partOver(mid.x, mid.y + 100)).toBeNull();
  });

  it("with Shift goes anywhere, draws the voice with the drag's markers, and sends one intent on release", () => {
    const { drag, sent } = rig();
    drag.down(mid.x, mid.y, none);
    // 10 px to the right at 0.05 px a tick: 200 ticks, 3125 frames.
    expect(drag.move(mid.x + 10, mid.y + 1, shift)).toBe(true);
    const time = drag.timing()!;
    expect(time.went).toBe(3125);
    expect(time.ms).toBeCloseTo(3125 / 48, 6);
    expect(drag.moving()).toBeNull();
    expect(layout.placed(time.markers).blobs[0]!.start).toBeCloseTo(tickOfFrame(A + 3125), 6);
    expect(sent).toEqual([]);
    drag.up();
    expect(sent).toHaveLength(1);
    expect(sent[0]!.command).toEqual({ type: "moveVoiceBlobs", clip: 30, take: 31, blobs: [A], part: "whole", anchor: A, tick: tickOfFrame(A) + 200 });
    expect(sent[0]!.markers).toBe(time.markers);
    expect(drag.timing()).toBeNull();
  });

  it("without Shift the held head goes to the lines of the grid", () => {
    const { drag, sent } = rig();
    drag.down(mid.x, mid.y, none);
    drag.move(mid.x + 3, mid.y, none);
    // The head was at tick 1520.6 of the bar; the nearest line is 1440: 80.6 ticks, 1260 frames, earlier.
    expect(drag.timing()!.went).toBe(-1260);
    drag.up();
    expect(sent[0]!.command).toMatchObject({ type: "moveVoiceBlobs", part: "whole", tick: 4 * BAR + 1440 });
  });

  it("a drag that goes up or down is still the pitch, and stays so", () => {
    const { drag, sent } = rig();
    drag.down(mid.x, mid.y, none);
    drag.move(mid.x + 1, mid.y - 16, none);
    expect(drag.timing()).toBeNull();
    expect(drag.moving()?.change).toEqual({ kind: "toKey", semitones: 1 });
    drag.move(mid.x + 60, mid.y - 16, none);
    expect(drag.timing()).toBeNull();
    drag.up();
    expect(sent[0]!.command).toMatchObject({ type: "fixPitch" });
  });

  it("an end of a blob goes only to the side, and stops where the stretch would be past twice", () => {
    const { drag, sent } = rig();
    drag.down(x(47_760) - 1, mid.y, none);
    drag.move(x(47_760) - 1, mid.y - 40, shift);
    expect(drag.moving()).toBeNull();
    // The silence up to the next head is 9600 frames: 4800 are left at twice the speed.
    drag.move(x(47_760) + 400, mid.y, shift);
    expect(drag.timing()).toMatchObject({ part: "end", went: 4800 });
    drag.up();
    expect(sent[0]!.command).toMatchObject({ type: "moveVoiceBlobs", part: "end", anchor: A });
  });

  it("Esc goes back, a drag back to the start sends nothing, and nothing moves while recording", () => {
    const { drag, sent } = rig();
    drag.down(mid.x, mid.y, none);
    drag.move(mid.x + 10, mid.y, shift);
    expect(drag.cancel()).toBe(true);
    expect(drag.timing()).toBeNull();
    drag.up();
    drag.down(mid.x, mid.y, none);
    drag.move(mid.x + 10, mid.y, shift);
    drag.move(mid.x, mid.y, shift);
    expect(drag.timing()).toBeNull();
    drag.up();
    expect(sent).toEqual([]);
    const busy = rig({ busy: true });
    busy.drag.down(mid.x, mid.y, none);
    expect(busy.drag.drag).toBeNull();
    expect(busy.selected()).toEqual([A]);
  });

  it("the chosen blobs move together", () => {
    const { drag, sent } = rig();
    drag.down(mid.x, mid.y, none);
    drag.up();
    drag.down(x(70_000), noteMidY(g, 62), shift);
    drag.up();
    drag.down(mid.x, mid.y, none);
    drag.move(mid.x - 10, mid.y, shift);
    expect([...drag.timing()!.froms]).toEqual([A, B]);
    drag.up();
    expect(sent[0]!.command).toMatchObject({ blobs: [A, B], anchor: A });
  });

  it("timeMove is nothing for a blob that is not there", () => {
    expect(timeMove(layout, [A], "whole", B, 0)).toBeNull();
    expect(timeMove(layout, [5], "whole", 5, 0)).toBeNull();
    expect(timeMove(layout, [A], "whole", A, Number.NaN)).toBeNull();
  });
});

describe("the frames of a drag to the side", () => {
  const BOX = { x0: 0, y0: 0, x1: 800, y1: 400 };
  const SIZES = { noteH: 11, edge: 2, velBar: 3, velCap: 7, velFull: 64, velMid: 36, endMark: 16, drumGap: 8 };
  const colorOf = (r: number[]) => [r[4], r[5], r[6]].join(",");
  const is = (name: Parameters<typeof rgb>[0]) => Array.from(Float32Array.from(rgb(name))).join(",");
  const x = (frame: number) => Math.round((tickOfFrame(frame) - g.scrollTick) * g.ppt);
  /** The four sides of `frame` in voicePaint.ts from x0 to x1, on the row of key 60. */
  const sides = (x0: number, x1: number) => {
    const y0 = Math.round(noteMidY(g, 60) - 11 / 2);
    return [
      [x0 + 1, y0, x1 - 1, y0 + 1],
      [x0 + 1, y0 + 10, x1 - 1, y0 + 11],
      [x0 + 1, y0, x0 + 2, y0 + 11],
      [x1 - 2, y0, x1 - 1, y0 + 11],
    ];
  };
  const moved = (warp: Marker[], d: number) => warpTidied(blobsShifted(warp, sung().blobs.map((b) => [b.from, b.to]), [0], "whole", d)!.markers);
  /** The rectangles of one colour, drawn with the first blob dragged `d` frames on from `warp` (none: not dragged). */
  function framesOf(color: Parameters<typeof rgb>[0], warp: Marker[], d: number | null): number[][] {
    const layout = layoutVoice(sung(), clipOf(warp), song);
    const out = new Batch();
    out.clip(BOX.x0, BOX.y0, BOX.x1, BOX.y1);
    const picture: VoicePicture = {
      g,
      sizes: SIZES,
      layout: d === null ? layout : layout.placed(moved(warp, d)),
      selected: new Set([A]),
      moving: null,
      dragging: false,
      before: d === null ? null : { layout, froms: new Set([A]) },
    };
    paintVoice(out, BOX, picture, 1);
    return out.rects().filter((r) => colorOf(r) === is(color)).map((r) => r.slice(0, 4));
  }

  it("where the blob was before the drag is the gray.7 frame, none of accent.ink", () => {
    expect(framesOf("color.gray.7", [], 2400)).toEqual(sides(x(A), x(47_760)));
    // The accent.ink of the blob's own face is where it is dragged to, not where it was.
    const ink = framesOf("color.accent.ink", [], 2400);
    expect(ink.some((r) => r[0] === x(A) + 1)).toBe(false);
    expect(ink.some((r) => r[0] === x(A + 2400) + 1)).toBe(true);
  });

  it("a blob moved before: during the drag only where it was before the drag, once let go where it was sung", () => {
    const warp = moved([], 2400);
    expect(framesOf("color.gray.7", warp, 2400)).toEqual(sides(x(A + 2400), x(47_760 + 2400)));
    expect(framesOf("color.gray.7", warp, null)).toEqual(sides(x(A), x(47_760)));
  });
});

/** The clip of the scene r14R4 (bars 5–8 of 「6 歌」), its take, and the lead 「7 歌 2」. */
const CLIP = 96;
const TAKE = 97;

describe("the fake", () => {
  async function opened() {
    const scene = fakeScene("r14R4")!.state;
    const transport = createFakeTransport(scene);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    const vocal = s.song.tracks.find((t) => t.kind.kind === "vocal")!;
    await run({ type: "selectTrack", track: vocal.id, fromArm: false });
    await run({ type: "toggleBand", band: "pianoRoll" });
    return { run, state: () => s, clip: () => s.song.tracks.flatMap((t) => t.clips).find((c) => c.id === CLIP)! };
  }

  it("the scene: a blob moved in time, and a lead whose voice is found", async () => {
    const f = await opened();
    const lead = f.state().song.tracks.find((t) => t.name === "歌 2")!;
    expect(f.state().pianoRoll.voice).toMatchObject({ clip: CLIP, take: TAKE, state: "ready", lead: { track: lead.id, state: "ready" } });
    const blobs = fakeVoiceBlobs(TAKE)!;
    expect(atOf(f.clip().audio!.warp, blobs[3]!.from)).toBe(blobs[3]!.from + 2400);
  });

  it("a drag is one step with a new take; an old take does nothing", async () => {
    const f = await opened();
    const blobs = fakeVoiceBlobs(TAKE)!;
    const from = blobs[0]!.from;
    const undo = f.state().song.undoCount;
    const map = new TempoMap(f.state().timeline);
    const tick = map.tickAt(map.secondsAt(f.clip().start) + (from + 960) / 48000);
    await f.run({ type: "moveVoiceBlobs", clip: CLIP, take: TAKE, blobs: [from], part: "whole", anchor: from, tick });
    expect(f.state().song.undoCount).toBe(undo + 1);
    const take = f.clip().takeId;
    expect(take).not.toBe(TAKE);
    expect(f.state().pianoRoll.voice?.take).toBe(take);
    expect(atOf(f.clip().audio!.warp, from)).toBe(from + 960);
    expect(fakeVoiceBlobs(take)!.map((b) => b.from)).toEqual(blobs.map((b) => b.from));
    await f.run({ type: "moveVoiceBlobs", clip: CLIP, take: TAKE, blobs: [from], part: "whole", anchor: from, tick: tick + 100 });
    expect(f.state().song.undoCount).toBe(undo + 1);
  });

  it("「頭を拍に寄せる」 and 「主旋律にそろえる」 are one step each", async () => {
    const f = await opened();
    const blobs = fakeVoiceBlobs(TAKE)!;
    const undo = f.state().song.undoCount;
    const map = new TempoMap(f.state().timeline);
    const headTick = (from: number) => map.tickAt(map.secondsAt(f.clip().start) + atOf(f.clip().audio!.warp, from) / 48000);
    await f.run({ type: "snapVoiceBlobs", clip: CLIP, take: TAKE, blobs: [blobs[0]!.from, blobs[3]!.from], grid: 480 });
    expect(f.state().song.undoCount).toBe(undo + 1);
    for (const i of [0, 3]) expect(headTick(blobs[i]!.from) % 480).toBeCloseTo(0, 0);

    const from = blobs[5]!.from;
    const before = atOf(f.clip().audio!.warp, from);
    await f.run({ type: "alignVoiceBlobs", clip: CLIP, take: f.clip().takeId, blobs: [from] });
    expect(f.state().song.undoCount).toBe(undo + 2);
    expect(atOf(f.clip().audio!.warp, from) - before).toBe((fakeLeadOffsetMs(from) / 1000) * 48000);
    expect(fakeLeadOffsetMs(from)).not.toBe(0);
    // With no lead nothing is aligned.
    await f.run({ type: "setVoiceLead", track: null });
    expect(f.state().pianoRoll.voice?.lead).toBeNull();
    await f.run({ type: "alignVoiceBlobs", clip: CLIP, take: f.clip().takeId, blobs: [blobs[0]!.from] });
    expect(f.state().song.undoCount).toBe(undo + 2);
    // A keys track is no lead.
    await f.run({ type: "setVoiceLead", track: f.state().song.tracks[0]!.id });
    expect(f.state().pianoRoll.voice?.lead).toBeNull();
  });
});

describe("the panel", () => {
  let host: HTMLElement;
  let view: ReturnType<typeof mount> | null = null;
  const q = (test: string) => host.querySelector<HTMLElement>(`[data-test="${test}"]`)!;

  function panel(lead: "ready" | "listening" | null, chosen: number[]): { blobs: NonNullable<ReturnType<typeof fakeVoiceBlobs>> } {
    const s = fakeScene("r14R4")!.state;
    const other = s.song.tracks.find((t) => t.name === "歌 2")!;
    if (lead === null) fakeSetVoiceLead(null);
    s.arrange = { ...s.arrange, selectedClips: [CLIP], selectedClip: CLIP, pianoRollClip: CLIP };
    s.pianoRoll = { ...s.pianoRoll, voice: { clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: lead && { track: other.id, state: lead } } };
    app.setState(s);
    const clip = s.song.tracks.flatMap((t) => t.clips).find((c) => c.id === CLIP)!;
    shown.setShown({ clip, track: s.song.tracks.find((t) => t.clips.includes(clip))!, take: null });
    view = mount(VoicePanel, { target: host });
    flushSync();
    voiceState.selected = chosen;
    flushSync();
    return { blobs: fakeVoiceBlobs(TAKE)! };
  }

  beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    app.reset();
  });
  afterEach(() => {
    if (view) void unmount(view);
    view = null;
    host.remove();
    voiceState.selected = [];
  });

  it("with nothing chosen its timing rows cannot be used; 「主旋律」 can be chosen", () => {
    panel("ready", []);
    expect(q("voice-snap-heads").getAttribute("aria-disabled")).toBe("true");
    expect(q("voice-align").getAttribute("aria-disabled")).toBe("true");
    expect(q("voice-head").getAttribute("aria-disabled")).toBe("true");
    expect(q("voice-lead").textContent).toBe("7 歌 2");
    q("voice-lead").click();
    flushSync();
    const rows = [...document.querySelectorAll('[data-test="voice-lead-menu"] button')].map((b) => b.textContent?.trim());
    expect(rows).toEqual(["なし", "7 歌 2"]);
    (document.querySelector('[data-test="voice-lead-menu"] button') as HTMLElement).click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setVoiceLead", track: null });
  });

  it("the words of the lead that is not ready, and of none", () => {
    panel("listening", []);
    expect(q("voice-lead-state").textContent).toBe("主旋律の声の高さを調べています");
    void unmount(view!);
    panel(null, []);
    expect(q("voice-lead").textContent).toBe("なし");
    expect(host.querySelector('[data-test="voice-lead-state"]')).toBeNull();
  });
});

describe("the wording", () => {
  it("is in both languages, the card's words as they are", () => {
    const keys = [
      "voice.snapHeads",
      "voice.align",
      "voice.headLate",
      "voice.headEarly",
      "voice.headOn",
      "voice.head",
      "voice.lead",
      "voice.leadNone",
      "voice.leadListening",
      "voice.leadUnreadable",
      "voice.timeReading",
      "voice.hintTime",
    ] as const;
    for (const k of keys) {
      expect(texts[k].text.length, k).toBeGreaterThan(0);
      expect(enTexts[k], k).toBeTruthy();
    }
    expect([texts["voice.snapHeads"], texts["voice.align"], texts["voice.headLate"]].map((e) => [e.text, e.source])).toEqual([
      ["頭を拍に寄せる", "user"],
      ["主旋律にそろえる", "user"],
      ["{ms} ms おそい", "user"],
    ]);
    for (const k of ["moveVoiceTime", "snapVoice", "alignVoice"] as const) {
      expect(stepNames[k].text.length).toBeGreaterThan(0);
      expect(enStepNames[k].length).toBeGreaterThan(0);
    }
  });
});
