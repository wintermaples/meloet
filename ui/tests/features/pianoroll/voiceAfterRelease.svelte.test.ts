// After a fix or a move in time of a voice's blobs is let go of, the blobs are drawn as moved until the state of the
// answer's rev is here (and, when that state names a new take, until its voice is here); not only until the answer.
import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command, TrackView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { decodeVoice, type Voice } from "../../../src/bridge/voice";
import { layoutVoice, type VoiceLayout } from "../../../src/features/pianoroll/voice";
import { mapOf } from "../../../src/time/bars";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

const pitch = vi.hoisted(() => ({ asked: [] as { take: number; answer(v: Voice): void }[] }));

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  voicePitch: (take: number) => new Promise<Voice>((answer) => pitch.asked.push({ take, answer })),
}));

const { followVoice, sendFix, voice } = await import("../../../src/features/pianoroll/voice.svelte");

/** The clip of the scene r13V5 and the take of its voice. */
const CLIP = 96;
const TAKE = 97;
const NEW = 300;

let stop: () => void = () => {};
let s: AppState;
let clip: ClipView;
let sung: Voice;

const settle = () => new Promise<void>((r) => setTimeout(r, 0));
const withVoiceTake = (take: number): AppState => ({ ...s, pianoRoll: { ...s.pianoRoll, voice: { ...s.pianoRoll.voice!, take } } });

beforeEach(async () => {
  app.reset();
  pitch.asked = [];
  s = structuredClone(fakeScene("r13V5")!.state);
  const track = s.song.tracks.find((t) => t.kind.kind === "vocal") as TrackView;
  clip = track.clips.find((c) => c.id === CLIP)!;
  s.arrange = { ...s.arrange, pianoRollClip: CLIP };
  s.pianoRoll = { ...s.pianoRoll, voice: { clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: null } };
  sung = decodeVoice(await createFakeTransport(fakeScene("r13V5")!.state).voicePitch(TAKE));
  app.setState(s);
  shown.setShown({ clip, track, take: null });
  stop = $effect.root(() => followVoice());
  flushSync();
  pitch.asked.shift()!.answer(sung);
  await settle();
  flushSync();
  expect(voice.layout?.take).toBe(TAKE);
});
afterEach(() => {
  stop();
  shown.setShown({ clip: null, track: null, take: null });
});

describe("a fix of the pitch", () => {
  const fix = (): Command => ({ type: "fixPitch", clip: CLIP, take: TAKE, blobs: [sung.blobs[0]!.from], change: { kind: "move", cents: 100 } });

  it("stays drawn when the answer comes before its state; goes when that state still names the take (core did nothing)", async () => {
    app.replyWith(1);
    sendFix(fix());
    expect(voice.sent).not.toBeNull();
    await settle();
    flushSync();
    expect(voice.sent).not.toBeNull();
    app.setRev(1);
    flushSync();
    expect(voice.sent).toBeNull();
  });

  it("the state of the answer names the fixed take: stays until that take's voice is here", async () => {
    app.replyWith(1);
    sendFix(fix());
    app.setRev(1);
    app.setState(withVoiceTake(NEW));
    flushSync();
    await settle();
    flushSync();
    expect(voice.sent).not.toBeNull();
    expect(pitch.asked.map((a) => a.take)).toEqual([NEW]);
    pitch.asked.shift()!.answer({ ...sung, take: NEW });
    await settle();
    flushSync();
    expect(voice.layout?.take).toBe(NEW);
    expect(voice.sent).toBeNull();
  });
});

describe("a move in time", () => {
  const markers = [
    { src: 0, at: 0 },
    { src: 4 * 48_000, at: 5 * 48_000 },
  ];
  const move = (): Command => ({ type: "moveVoiceBlobs", clip: CLIP, take: clip.takeId, blobs: [sung.blobs[0]!.from], part: "whole", anchor: 0, tick: 0 });

  it("is drawn with its markers when the answer comes before its state, and as the clip says once that state is here", async () => {
    /** Where each blob is heard. */
    const places = (l: VoiceLayout | null) => l?.blobs.map((b) => [b.from, b.start, b.end, b.head]);
    const moved = places(layoutVoice(sung, clip, mapOf(s.timeline), markers));
    const still = places(layoutVoice(sung, clip, mapOf(s.timeline)));
    expect(moved).not.toEqual(still);
    app.replyWith(1);
    sendFix(move(), markers);
    flushSync();
    expect(places(voice.layout)).toEqual(moved);
    await settle();
    flushSync();
    expect(places(voice.layout)).toEqual(moved);
    app.setRev(1);
    flushSync();
    expect(places(voice.layout)).toEqual(still);
  });
});
