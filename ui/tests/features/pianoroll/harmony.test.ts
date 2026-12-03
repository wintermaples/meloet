// 「ハモリを作る」 (docs/architecture.md 27-20): the fake's step, the panel's button and list, and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeThird } from "../../../scenes/fakeR2";
import { fakeVoiceBlobs } from "../../../scenes/fakeR13V5";
import type { MusicalScale } from "../../../src/bridge/types";
import { voice as voiceState } from "../../../src/features/pianoroll/voice.svelte";
import VoicePanel from "../../../src/features/pianoroll/VoicePanel.svelte";
import { stepNameText } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

/** The clip of the scene r13V5 (bars 5–8 of 「6 歌」) and its take. */
const CLIP = 96;
const TAKE = 97;

describe("the fake", () => {
  async function opened() {
    const scene = fakeScene("r13V5")!.state;
    const transport = createFakeTransport(scene);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    const vocal = s.song.tracks.find((t) => t.kind.kind === "vocal")!;
    await run({ type: "selectTrack", track: vocal.id, fromArm: false });
    await run({ type: "toggleBand", band: "pianoRoll" });
    return { run, state: () => s, names: () => s.song.tracks.map((t) => t.name) };
  }

  it("a harmony is one step: a track 「ハモリ」 right below with the clip in the same place and a take of its own", async () => {
    const f = await opened();
    const undo = f.state().song.undoCount;
    const at = f.names().indexOf("歌");
    const lead = f.state().song.tracks[at]!.clips.find((c) => c.id === CLIP)!;
    await f.run({ type: "makeHarmony", clip: CLIP, take: TAKE, kind: "thirdAbove" });
    expect(f.state().song.undoCount).toBe(undo + 1);
    expect(f.names()[at + 1]).toBe("ハモリ");
    const track = f.state().song.tracks[at + 1]!;
    expect(track.number).toBe(at + 2);
    expect(track.kind.kind).toBe("vocal");
    const [clip] = track.clips;
    expect(track.clips).toHaveLength(1);
    expect([clip!.start, clip!.end, clip!.name]).toEqual([lead.start, lead.end, lead.name]);
    expect(clip!.audio!.audio).toBe(lead.audio!.audio);
    expect(clip!.audio!.warp).toEqual(lead.audio!.warp);
    const ids = f.state().song.tracks.flatMap((t) => [t.id, ...t.clips.flatMap((c) => [c.id, c.takeId])]);
    expect(new Set(ids).size).toBe(ids.length);
    // The same blobs, each moved up by a third or a fourth onto a key; the lead's own are as they were.
    const sung = fakeVoiceBlobs(TAKE)!;
    const made = fakeVoiceBlobs(clip!.takeId)!;
    expect(made.map((b) => [b.from, b.to])).toEqual(sung.map((b) => [b.from, b.to]));
    for (const [i, b] of made.entries()) {
      const heard = b.note + b.cents / 100;
      const was = sung[i]!.note + sung[i]!.cents / 100;
      expect(Math.abs(heard - Math.round(heard))).toBeLessThan(0.006);
      expect(Math.round(heard) - Math.round(was)).toBeGreaterThanOrEqual(3);
      expect(Math.round(heard) - Math.round(was)).toBeLessThanOrEqual(5);
    }
    // The piano roll still shows the lead.
    expect(f.state().pianoRoll.voice).toMatchObject({ clip: CLIP, take: TAKE });

    // Another one: 「ハモリ 2」, right below the lead again; an octave moves the clip.
    await f.run({ type: "makeHarmony", clip: CLIP, take: TAKE, kind: "octaveBelow" });
    expect(f.state().song.undoCount).toBe(undo + 2);
    expect(f.names().slice(at, at + 3)).toEqual(["歌", "ハモリ 2", "ハモリ"]);
    const low = f.state().song.tracks[at + 1]!.clips[0]!;
    expect(low.audio!.stretch.semitones).toBe(lead.audio!.stretch.semitones - 12);
    expect(low.audio!.stretch.keepFormant).toBe(true);
    expect(fakeVoiceBlobs(low.takeId)!.map((b) => b.cents)).toEqual(sung.map((b) => b.cents));
  });

  it("an old take, a clip that is none and a recording make none", async () => {
    const f = await opened();
    const undo = f.state().song.undoCount;
    const tracks = f.names().length;
    await f.run({ type: "makeHarmony", clip: CLIP, take: TAKE + 500, kind: "thirdAbove" });
    await f.run({ type: "makeHarmony", clip: 9999, take: TAKE, kind: "thirdAbove" });
    expect([f.state().song.undoCount, f.names().length]).toEqual([undo, tracks]);
  });

  it("the fake's third is a note of the scale a third or a fourth away", () => {
    const c: MusicalScale = { root: 0, mode: "major", lock: false, highlight: true };
    expect([60, 62, 64, 65, 67, 69, 71].map((k) => fakeThird(k, true, c) - k)).toEqual([4, 3, 3, 4, 4, 3, 3]);
    expect([60, 62, 64, 65, 67, 69, 71].map((k) => k - fakeThird(k, false, c))).toEqual([3, 3, 4, 3, 3, 4, 4]);
    expect(fakeThird(62, true, { ...c, mode: "majorPentatonic" })).toBe(67);
  });
});

describe("the panel", () => {
  let host: HTMLElement;
  let view: ReturnType<typeof mount> | null = null;
  const q = (test: string) => host.querySelector<HTMLElement>(`[data-test="${test}"]`)!;

  function panel(change: (s: AppState) => void = () => {}): void {
    const s = fakeScene("r13V5")!.state;
    s.arrange = { ...s.arrange, selectedClips: [CLIP], selectedClip: CLIP, pianoRollClip: CLIP };
    s.pianoRoll = { ...s.pianoRoll, voice: { clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: null } };
    change(s);
    app.setState(s);
    const clip = s.song.tracks.flatMap((t) => t.clips).find((c) => c.id === CLIP)!;
    shown.setShown({ clip, track: s.song.tracks.find((t) => t.clips.includes(clip))!, take: null });
    view = mount(VoicePanel, { target: host });
    flushSync();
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

  const rows = () => [...document.querySelectorAll<HTMLElement>('[data-test="voice-harmony-menu"] button')];

  it("「ハモリを作る…」 opens four choices with no blob chosen; a pick sends one makeHarmony", () => {
    panel();
    const button = q("voice-harmony");
    expect(button.textContent).toBe("ハモリを作る…");
    expect(button.getAttribute("aria-disabled")).toBe("false");
    button.click();
    flushSync();
    expect(rows().map((b) => b.textContent?.trim())).toEqual(["3 度上", "3 度下", "オクターブ上", "オクターブ下"]);
    rows()[1]!.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "makeHarmony", clip: CLIP, take: TAKE, kind: "thirdBelow" });
    expect(rows()).toHaveLength(0);
  });

  it("cannot be used until the voice is found, for a clip of 「いいとこ取り」, and while recording", () => {
    const cases: ((s: AppState) => void)[] = [
      (s) => (s.pianoRoll.voice!.state = "listening"),
      (s) => (s.song.tracks.flatMap((t) => t.clips).find((c) => c.id === CLIP)!.comp = [{ from: 0, take: 0 }]),
      (s) => (s.transport = { ...s.transport, state: "recording" }),
    ];
    for (const change of cases) {
      panel(change);
      const sent = app.sent.length;
      expect(q("voice-harmony").getAttribute("aria-disabled")).toBe("true");
      q("voice-harmony").click();
      flushSync();
      expect(rows()).toHaveLength(0);
      expect(app.sent.length).toBe(sent);
      void unmount(view!);
      view = null;
    }
  });
});

describe("the wording", () => {
  it("is in both languages, the card's words as they are", () => {
    const keys = ["voice.harmony", "voice.harmonyThirdAbove", "voice.harmonyThirdBelow", "voice.harmonyOctaveAbove", "voice.harmonyOctaveBelow"] as const;
    for (const k of keys) {
      expect(texts[k].text.length, k).toBeGreaterThan(0);
      expect(enTexts[k], k).toBeTruthy();
    }
    expect(keys.map((k) => [texts[k].text, texts[k].source])).toEqual([
      ["ハモリを作る…", "user"],
      ["3 度上", "user"],
      ["3 度下", "user"],
      ["オクターブ上", "user"],
      ["オクターブ下", "user"],
    ]);
    expect(stepNames.makeHarmony.text).toBe("ハモリを作る");
    expect(enStepNames.makeHarmony).toBe("Make a harmony");
    expect(stepNameText("makeHarmony")).toBe("ハモリを作る");
  });
});
