// The piano roll opens on a vocal track too (E, the band's tab, the menu; spec 3), on the track's chosen clip, else its
// clip under the play line, else its first one, as the fake has Rust's rule. On a vocal clip the parts of the piano roll that write
// notes are 「使えない」.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeAudioClip, fakeVocalClip } from "../../../scenes/fakeAudio";
import { vocalRollClip } from "../../../scenes/fakeR13V5";
import BandRow from "../../../src/shell/BandRow.svelte";
import ChordRow from "../../../src/features/pianoroll/ChordRow.svelte";
import Toolbar from "../../../src/features/pianoroll/Toolbar.svelte";
import { prView } from "../../../src/state/view.svelte";
import { topMenus, type ListRow } from "../../../src/shell/menu/menus";
import { handleKeydown } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";
import { take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BAR = 4 * TPQ;
/** The clip of the scene r13V5 (bars 5–8 of 「6 歌」) and its take. */
const CLIP = 96;
const TAKE = 97;

const vocalTrack = (s: AppState) => s.song.tracks.find((t) => t.kind.kind === "vocal")!;

describe("E, the tab and the menu on a vocal track", () => {
  it("E sends the same intent as on a keys track; nothing on the screen keeps it back", () => {
    const s = fakeScene("r13V5")!.state;
    s.song.playTarget = vocalTrack(s).id;
    const sent: Command[] = [];
    const ev = new KeyboardEvent("keydown", { key: "e", code: "KeyE", cancelable: true });
    handleKeydown(ev, { state: () => s, send: (c) => void sent.push(c), nav: { platform: "Linux" } });
    expect(sent).toEqual([{ type: "toggleBand", band: "pianoRoll" }]);
  });

  it("the fake opens the piano roll on the clip under the play line, with its voice", async () => {
    const transport = createFakeTransport(fakeScene("r13V5")!.state);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    await run({ type: "selectTrack", track: vocalTrack(s).id, fromArm: false });
    expect(s.arrange.selectedClips).toEqual([]);
    await run({ type: "toggleBand", band: "pianoRoll" });
    expect(s.workspace.layout.lower.map((b) => b.band)).toEqual(["pianoRoll"]);
    expect(s.status.message).not.toEqual({ id: "vocalHasNoPianoRoll" });
    expect(s.arrange.pianoRollClip).toBe(CLIP);
    expect(s.pianoRoll.voice).toEqual({ clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: null });
    // The arrange's choice is not changed.
    expect(s.arrange.selectedClips).toEqual([]);
    // Pressed again it closes, as on a keys track.
    await run({ type: "toggleBand", band: "pianoRoll" });
    expect(s.workspace.layout.lower).toEqual([]);
  });

  it("the clip the fake picks: the chosen one, else the one under the play line, else the first", () => {
    const s = fakeScene("r13V5")!.state;
    const v = vocalTrack(s);
    const clip = v.clips[0]!;
    v.clips = [
      fakeVocalClip(80, "歌 A", 0, 4 * BAR, clip.audio!),
      fakeVocalClip(82, "歌 B", 4 * BAR, 8 * BAR, fakeAudioClip({ id: 60, file: "b.wav", sampleRate: 48000, bits: 24, channels: 1, frames: 1 })),
      fakeVocalClip(84, "歌 C", 8 * BAR, 12 * BAR, clip.audio!),
    ];
    s.song.playTarget = v.id;
    s.transport.position = 5 * BAR;
    expect(vocalRollClip(s)).toBe(82);
    s.transport.position = 20 * BAR;
    expect(vocalRollClip(s)).toBe(80);
    s.arrange = { ...s.arrange, selectedClips: [84, 82], selectedClip: null };
    expect(vocalRollClip(s)).toBe(82);
    s.arrange = { ...s.arrange, selectedClip: 84 };
    expect(vocalRollClip(s)).toBe(84);
    v.clips = [];
    expect(vocalRollClip(s)).toBeUndefined();
    s.song.playTarget = s.song.tracks[0]!.id;
    expect(vocalRollClip(s)).toBeUndefined();
  });
});

describe("the parts that write notes, on a vocal clip", () => {
  let mounted: Record<string, unknown>[] = [];
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    prView.tool = "draw";
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    for (const m of mounted) unmount(m);
    mounted = [];
    target.remove();
    prView.tool = "select";
  });

  const q = (test: string) => target.querySelector<HTMLElement>(`[data-test="${test}"]`);
  const show = (component: Component) => {
    mounted.push(mount(component, { target }));
    flushSync();
  };

  /** The scene r13V5 with its clip chosen and shown (as after a press on it), the piano roll open. */
  function vocalShown(): AppState {
    const s = fakeScene("r13V5")!.state;
    const v = vocalTrack(s);
    s.song.playTarget = v.id;
    s.arrange = { ...s.arrange, selectedClips: [CLIP], selectedClip: CLIP, pianoRollClip: CLIP };
    s.pianoRoll = { ...s.pianoRoll, voice: { clip: CLIP, take: TAKE, state: "ready", method: "psola", psola: true, lead: null }, scale: { ...s.pianoRoll.scale, lock: true } };
    s.workspace.layout = { ...s.workspace.layout, lower: [{ band: "pianoRoll", height: 640 }] };
    app.setState(s);
    shown.setShown({ clip: v.clips[0]!, track: v, take: null });
    return s;
  }

  it("the tab sends the same intent", () => {
    vocalShown();
    show(BandRow);
    target.querySelector<HTMLElement>('[data-band="pianoRoll"]')!.click();
    expect(app.sent).toEqual([{ type: "toggleBand", band: "pianoRoll" }]);
  });

  it("the menu's row is usable and sends the same intent", () => {
    const s = vocalShown();
    s.workspace.layout = { ...s.workspace.layout, lower: [] };
    const sent: Command[] = [];
    const deps = { state: () => s, send: (c: Command) => void sent.push(c), nav: { platform: "Linux" } };
    const view = topMenus(s, deps, "other").find((m) => m.label === t("menu.view"))!;
    const row = view.entries.find((e): e is ListRow => e.kind === "row" && e.label === t("menu.pianoRoll"))!;
    expect([row.usable, row.checked]).toEqual([true, false]);
    row.run!();
    expect(sent).toEqual([{ type: "toggleBand", band: "pianoRoll" }]);
  });

  it("「書く」, 「消す」, 「和音の形」 ▾ and 「1 音ずつ」 are 「使えない」, 「選ぶ」 shows; the scale stays usable", () => {
    vocalShown();
    show(Toolbar);
    for (const test of ["pr-tool-draw", "pr-tool-erase", "pr-chord-menu", "pr-step-input"]) expect(q(test)?.getAttribute("aria-disabled"), test).toBe("true");
    expect(q("pr-tool-select")!.classList.contains("on")).toBe(true);
    expect(q("pr-tool-draw")!.classList.contains("on")).toBe(false);
    expect(q("pr-tool-chord")).toBeNull();
    expect(q("pr-pattern-open")!.getAttribute("aria-disabled")).toBe("true");
    expect(q("pr-scale-lock")!.getAttribute("aria-disabled")).toBeNull();
    q("pr-tool-erase")!.click();
    q("pr-step-input")!.click();
    expect(prView.tool).toBe("draw");
    expect(app.sent).toEqual([]);
  });

  it("「1 音ずつ」 left on can still be turned off there", () => {
    const s = vocalShown();
    app.setState({ ...s, pianoRoll: { ...s.pianoRoll, stepInput: true } });
    show(Toolbar);
    const button = q("pr-step-input")!;
    expect(button.getAttribute("aria-disabled")).toBeNull();
    expect(button.classList.contains("on")).toBe(true);
    button.click();
    expect(app.sent).toEqual([{ type: "setStepInput", on: false }]);
  });

  it("the chord row is 「使えない」 and has no 「進行から並べる ▾」", () => {
    vocalShown();
    show(ChordRow);
    const row = q("pr-chord-row")!;
    expect(row.classList.contains("unusable")).toBe(true);
    expect(row.getAttribute("aria-disabled")).toBe("true");
    expect(row.querySelectorAll("button").length).toBe(0);
  });

  it("back on a keys clip, everything is as before", () => {
    const s = vocalShown();
    const keys = s.song.tracks[0]!;
    const clip = keys.clips[0]!;
    shown.setShown({ clip, track: keys, take: take([[0, TPQ, 60]], clip.takeId) });
    app.setState({ ...s, arrange: { ...s.arrange, pianoRollClip: clip.id }, pianoRoll: { ...s.pianoRoll, voice: null } });
    show(Toolbar);
    show(ChordRow);
    for (const test of ["pr-tool-draw", "pr-tool-erase", "pr-chord-menu", "pr-step-input"]) expect(q(test)?.getAttribute("aria-disabled"), test).toBeNull();
    expect(q("pr-tool-draw")!.classList.contains("on")).toBe(true);
    expect(q("pr-chord-row")!.classList.contains("unusable")).toBe(false);
  });
});
