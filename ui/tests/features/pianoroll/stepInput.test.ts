// 「1 音ずつ」: the toggle after the tools of the piano roll tool row (only while stopped), ← → for the play line while it is
// on, the fake's answers, and the status line text.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, fakeScene, fakeState } from "../../../scenes/fake";
import Toolbar from "../../../src/features/pianoroll/Toolbar.svelte";
import * as G from "../../../src/model/notes";
import { prView } from "../../../src/state/view.svelte";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";
import { take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

describe("← → while 「1 音ずつ」 is on", () => {
  let state: AppState;
  let sent: Command[];
  let deps: KeyDeps;
  const press = (key: string, init: KeyboardEventInit = {}) => {
    const ev = new KeyboardEvent("keydown", { key, cancelable: true, ...init });
    handleKeydown(ev, deps);
    return ev;
  };

  beforeEach(() => {
    state = fakeState();
    state.workspace.layout = { ...state.workspace.layout, lower: [{ band: "pianoRoll", height: 640 }] };
    state.pianoRoll = { ...state.pianoRoll, take: 7, selectedNotes: [{ start: 0, end: 1 }], stepInput: true };
    sent = [];
    const notes = G.shownOf(take([[0, TPQ, 60]], 7), 4 * TPQ);
    deps = { state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" }, pianoRoll: () => notes, playTick: () => 0 };
    prView.focus = "pianoRoll";
  });
  afterEach(() => {
    prView.focus = "arrange";
  });

  it("move the play line, wherever the keys go; ↑ still moves the notes, Shift ← → do nothing", () => {
    press("ArrowRight");
    press("ArrowLeft");
    press("ArrowUp");
    prView.focus = "arrange";
    press("ArrowRight");
    press("ArrowRight", { shiftKey: true });
    expect(sent).toEqual([
      { type: "stepPlayLine", forward: true },
      { type: "stepPlayLine", forward: false },
      { type: "moveNotes", take: 7, notes: [0], ticks: 0, keys: 1, copy: false },
      { type: "stepPlayLine", forward: true },
    ]);
  });

  it("while it is off, ← → move the selected notes as before", () => {
    state.pianoRoll = { ...state.pianoRoll, stepInput: false };
    press("ArrowRight");
    expect(sent).toEqual([{ type: "moveNotes", take: 7, notes: [0], ticks: TPQ / 4, keys: 0, copy: false }]);
  });
});

describe("the fake", () => {
  it("turns it on only while stopped, moves the play line to the grid lines, and turns it off with the piano roll", async () => {
    const scene = fakeScene("pianoRoll")!;
    const transport = createFakeTransport(scene.state);
    let s = (await transport.snapshot()).state as AppState;
    const run = async (command: Command) => {
      await transport.send(command);
      s = (await transport.snapshot()).state as AppState;
    };
    expect(s.pianoRoll.stepInput).toBe(false);
    await run({ type: "setStepInput", on: true });
    expect(s.pianoRoll.stepInput).toBe(true);
    const at = s.transport.position;
    await run({ type: "stepPlayLine", forward: true });
    expect(s.transport.position).toBe(at + TPQ / 4);
    await run({ type: "setGrid", division: 8, triplet: true });
    await run({ type: "stepPlayLine", forward: false });
    expect(s.transport.position).toBe(at);
    await run({ type: "toggleBand", band: "pianoRoll" });
    expect(s.pianoRoll.stepInput).toBe(false);
  });
});

describe("「1 音ずつ」 in the tool row", () => {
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

  function show(edit: (s: AppState) => void): HTMLElement {
    const s = fakeScene("pianoRoll")!.state;
    edit(s);
    app.setState(s);
    const track = s.song.tracks[0]!;
    const clip = track.clips[0]!;
    shown.setShown({ clip, track, take: take([[0, 1, 60]], clip.takeId) });
    mounted = mount(Toolbar, { target });
    flushSync();
    return document.querySelector<HTMLElement>("[data-test=pr-step-input]")!;
  }

  it("comes after the tools and before the zoom; pressing it asks for the other state", () => {
    const button = show(() => {});
    expect(button.textContent?.trim()).toBe(t("pr.stepInput"));
    expect(button.previousElementSibling?.classList.contains("tools")).toBe(true);
    expect(button.nextElementSibling?.classList.contains("zoom")).toBe(true);
    expect(button.getAttribute("aria-pressed")).toBe("false");
    button.click();
    expect(app.sent).toEqual([{ type: "setStepInput", on: true }]);
  });

  it("shows on with the accent, and is 「使えない」 while the song moves", () => {
    let button = show((s) => (s.pianoRoll.stepInput = true));
    expect(button.classList.contains("on")).toBe(true);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    unmount(mounted!);
    button = show((s) => (s.transport.state = "playing"));
    expect(button.getAttribute("aria-disabled")).toBe("true");
    button.click();
    expect(app.sent).toEqual([]);
  });
});
