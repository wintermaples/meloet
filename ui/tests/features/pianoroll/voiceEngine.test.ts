// 「作り方」 of the pitch of a vocal clip in the right panel of 「音程を直す」: 「声向き（PSOLA）」 (at first) or
// 「なめらか（Stretch）」, one step 「音程の作り方を変える」. While the voice's own engine cannot be used for the clip (stretched in time, or
// moved as a whole with 「声の感じを保つ」 off) the row shows 「なめらか（Stretch）」 and 「声向き（PSOLA）」 is disabled.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, PitchMethod } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakePitchMethod } from "../../../scenes/fakeR13V5";
import VoicePanel from "../../../src/features/pianoroll/VoicePanel.svelte";
import { t } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import { stepNames, texts } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

/** The clip of the scene r13V5 and its take. */
const CLIP = 96;
const TAKE = 97;

const vocalTrack = (s: AppState) => s.song.tracks.find((t) => t.kind.kind === "vocal")!;

describe("the words", () => {
  it("are the owner's, in Japanese and in English", () => {
    expect(texts["voice.method"]).toMatchObject({ text: "作り方", source: "user" });
    expect(texts["voice.methodPsola"]).toMatchObject({ text: "声向き（PSOLA）", source: "user" });
    expect(texts["voice.methodStretch"]).toMatchObject({ text: "なめらか（Stretch）", source: "user" });
    expect(stepNames.setPitchMethod).toMatchObject({ text: "音程の作り方を変える", source: "user" });
    expect([enTexts["voice.method"], enTexts["voice.methodPsola"], enTexts["voice.methodStretch"]]).toEqual(["Method", "Voice (PSOLA)", "Smooth (Stretch)"]);
    expect(enStepNames.setPitchMethod).toBe("Change the pitch method");
  });
});

describe("the fake's 「作り方」", () => {
  beforeEach(() => fakePitchMethod(CLIP, "psola"));

  async function opened(edit: (s: AppState) => void = () => {}) {
    const scene = fakeScene("r13V5")!.state;
    edit(scene);
    const transport = createFakeTransport(scene);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    await run({ type: "selectClip", clip: CLIP });
    await run({ type: "toggleBand", band: "pianoRoll" });
    return { run, state: () => s };
  }

  it("is 「声向き（PSOLA）」 at first; a change is one step, the same one is none", async () => {
    const { run, state } = await opened();
    expect(state().pianoRoll.voice).toEqual({ clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: null });
    const steps = state().song.undoCount;
    await run({ type: "setPitchMethod", clip: CLIP, method: "stretch" });
    expect(state().pianoRoll.voice).toMatchObject({ method: "stretch", psola: true, take: TAKE });
    expect(state().song.undoCount).toBe(steps + 1);
    await run({ type: "setPitchMethod", clip: CLIP, method: "stretch" });
    expect(state().song.undoCount).toBe(steps + 1);
    await run({ type: "setPitchMethod", clip: CLIP, method: "psola" });
    expect(state().pianoRoll.voice?.method).toBe("psola");
    expect(state().song.undoCount).toBe(steps + 2);
  });

  it("does nothing while recording", async () => {
    const { run, state } = await opened((s) => (s.transport.state = "recording"));
    const steps = state().song.undoCount;
    await run({ type: "setPitchMethod", clip: CLIP, method: "stretch" });
    expect(state().pianoRoll.voice?.method).toBe("psola");
    expect(state().song.undoCount).toBe(steps);
  });

  it("says when the voice's engine cannot be used: stretched in time, or moved with 「声の感じを保つ」 off", async () => {
    const stretch = (s: AppState) => vocalTrack(s).clips[0]!.audio!.stretch;
    const followed = await opened((s) => Object.assign(stretch(s), { follow: true, sourceBpm: 100, ratio: 1.2 }));
    expect(followed.state().pianoRoll.voice).toMatchObject({ method: "psola", psola: false });
    const moved = await opened((s) => Object.assign(stretch(s), { semitones: 2, keepFormant: false }));
    expect(moved.state().pianoRoll.voice?.psola).toBe(false);
    const kept = await opened((s) => Object.assign(stretch(s), { semitones: 2, keepFormant: true }));
    expect(kept.state().pianoRoll.voice?.psola).toBe(true);
  });
});

describe("the row in the right panel", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });

  const q = (test: string) => document.querySelector<HTMLElement>(`[data-test="${test}"]`);
  const rows = () => [...document.querySelectorAll<HTMLButtonElement>('[data-test="voice-method-menu"] button')];

  /** The scene r13V5 with its clip shown in the piano roll, the voice as `voice` says. */
  function panel(voice: { method: PitchMethod; psola: boolean }, edit: (s: AppState) => void = () => {}): void {
    const s = fakeScene("r13V5")!.state;
    const v = vocalTrack(s);
    s.arrange = { ...s.arrange, selectedClips: [CLIP], selectedClip: CLIP, pianoRollClip: CLIP };
    s.pianoRoll = { ...s.pianoRoll, voice: { clip: CLIP, take: TAKE, state: "ready", lead: null, ...voice } };
    edit(s);
    app.setState(s);
    shown.setShown({ clip: v.clips[0]!, track: v, take: null });
    mounted = mount(VoicePanel, { target });
    flushSync();
  }

  it("shows the clip's choice and opens the list; a pick sends one setPitchMethod and closes it", () => {
    panel({ method: "psola", psola: true });
    const button = q("voice-method")!;
    expect(target.textContent).toContain(t("voice.method"));
    expect(button.textContent).toBe(t("voice.methodPsola"));
    expect(button.getAttribute("aria-expanded")).toBe("false");
    button.click();
    flushSync();
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(rows().map((r) => r.textContent?.trim())).toEqual([t("voice.methodPsola"), t("voice.methodStretch")]);
    expect(rows().map((r) => r.getAttribute("aria-checked"))).toEqual(["true", "false"]);
    expect(rows().map((r) => r.disabled)).toEqual([false, false]);
    // The one it has: nothing is sent.
    rows()[0]!.click();
    flushSync();
    expect(app.sent).toEqual([]);
    expect(q("voice-method-menu")).toBeNull();
    button.click();
    flushSync();
    rows()[1]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "setPitchMethod", clip: CLIP, method: "stretch" }]);
    expect(q("voice-method-menu")).toBeNull();
  });

  it("with 「なめらか（Stretch）」 chosen, 「声向き（PSOLA）」 can be picked back", () => {
    panel({ method: "stretch", psola: true });
    const button = q("voice-method")!;
    expect(button.textContent).toBe(t("voice.methodStretch"));
    button.click();
    flushSync();
    expect(rows().map((r) => r.getAttribute("aria-checked"))).toEqual(["false", "true"]);
    rows()[0]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "setPitchMethod", clip: CLIP, method: "psola" }]);
  });

  it("while the voice's engine cannot be used, shows 「なめらか（Stretch）」 and 「声向き（PSOLA）」 is disabled", () => {
    panel({ method: "psola", psola: false });
    const button = q("voice-method")!;
    expect(button.textContent).toBe(t("voice.methodStretch"));
    button.click();
    flushSync();
    expect(rows().map((r) => r.disabled)).toEqual([true, false]);
    expect(rows().map((r) => r.getAttribute("aria-checked"))).toEqual(["false", "true"]);
    rows()[0]!.click();
    flushSync();
    expect(app.sent).toEqual([]);
    // Choosing 「なめらか（Stretch）」 there keeps it for when the engine can be used again.
    rows()[1]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "setPitchMethod", clip: CLIP, method: "stretch" }]);
  });

  it("is 「使えない」 while recording, with the choice still shown", () => {
    panel({ method: "stretch", psola: true }, (s) => (s.transport.state = "recording"));
    const row = q("voice-method")!;
    expect(row.getAttribute("aria-disabled")).toBe("true");
    expect(row.querySelector("button")).toBeNull();
    expect(row.textContent).toContain(t("voice.methodStretch"));
  });
});
