// A keys track whose sound is an outside device. The shelf's 「外の機械」, the names of a device (and of one pulled
// out), the parameters panel (channel, 「早めに出す」, 「外の音を録る準備」), the clock's row of the advanced settings, the words,
// and the fake's copy of Rust's rules.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, OutsideView, ShelfView } from "../../../src/bridge";
import { OUTSIDE_EARLY_MAX_MS } from "../../../src/bridge";
import { createFakeTransport, fakeScene, type FakeState } from "../../../scenes";
import { FAKE_OUT_PORTS } from "../../../scenes";
import { keysDrums } from "../../../src/model/drums";
import OutsidePanel from "../../../src/features/params/OutsidePanel.svelte";
import { readWhole } from "../../../src/features/params/outside";
import { shelfCounts, shelfModel, type ShelfLook } from "../../../src/features/shelf/shelfList";
import { sameSound, soundNameText, soundRefName, soundViewName } from "../../../src/model/sounds";
import { stepNameText, t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const LOOK: ShelfLook = { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "" };

function outsideOf(s: AppState): { track: number; view: OutsideView } {
  const tr = s.song.tracks.find((x) => x.sound.kind === "outside")!;
  const { kind: _, ...view } = tr.sound as OutsideView & { kind: "outside" };
  return { track: tr.id, view };
}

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

describe("the shelf", () => {
  it("lists the PC's ports last under 「外の機械」, with no star, and nothing while there is none", () => {
    const s = scene("r14X2Shelf");
    const shelf: ShelfView = s.shelf;
    const model = shelfModel("instruments", shelf, s.library, LOOK, null, s.audio.midiOuts);
    const at = model.entries.findIndex((e) => e.id === "section:outside");
    expect(at).toBeGreaterThan(0);
    const section = model.entries[at]!;
    expect(section.kind === "section" && section.label).toBe("外の機械 ・ 2");
    const rows = model.entries.slice(at + 1);
    expect(rows.map((r) => r.kind === "row" && [r.name, r.number])).toEqual([
      ["reface DX", "reface DX MIDI 1"],
      ["TR-8S", "TR-8S MIDI 1"],
    ]);
    expect(model.rows.at(-1)!.sound).toEqual({ kind: "outside", port: FAKE_OUT_PORTS[1]!.id });
    expect(shelfCounts(shelf, s.library, s.audio.midiOuts).instruments).toBe(shelfCounts(shelf, s.library).instruments + 2);
    const none = shelfModel("instruments", shelf, s.library, LOOK, null, []);
    expect(none.entries.some((e) => e.id === "section:outside")).toBe(false);
    const favorites = shelfModel("instruments", shelf, s.library, { ...LOOK, favoritesOnly: true }, null, s.audio.midiOuts);
    expect(favorites.rows.some((r) => r.sound?.kind === "outside")).toBe(false);
    const searched = shelfModel("instruments", shelf, s.library, { ...LOOK, query: "tr-8", searchFor: "tr-8" }, null, s.audio.midiOuts);
    expect(searched.rows.filter((r) => r.sound?.kind === "outside").map((r) => r.name)).toEqual(["TR-8S"]);
    expect(shelfModel("effects", shelf, s.library, LOOK, null, s.audio.midiOuts).entries.some((e) => e.id === "section:outside")).toBe(false);
  });

  it("names a device by its port, compares by port and has no drum rows", () => {
    const s = scene("r14X2Shelf");
    const port = { kind: "outside" as const, port: FAKE_OUT_PORTS[0]!.id };
    expect(soundRefName(port, s.library, [], s.audio.midiOuts)).toBe("reface DX");
    expect(soundRefName(port, s.library)).toBe(FAKE_OUT_PORTS[0]!.id);
    expect(sameSound(port, { ...port })).toBe(true);
    expect(sameSound(port, { kind: "outside", port: "other" })).toBe(false);
    expect(keysDrums(s)).toBe(false);
  });
});

describe("the names", () => {
  it("of a device pulled out say so, and the head shows it in gray.8", () => {
    const view: OutsideView = { port: "x", name: "reface DX", channel: 0, earlyMs: 0, connected: false };
    expect(soundViewName({ kind: "outside", ...view })).toBe("reface DX（つながっていません）");
    expect(soundViewName({ kind: "outside", ...view, connected: true })).toBe("reface DX");
    expect(soundNameText({ kind: "outside", name: "reface DX" })).toBe("reface DX");
    expect(outsideOf(scene("r14X2Missing")).view.connected).toBe(false);
  });

  it("are the made-up words, the step name too", () => {
    expect(t("shelf.outside")).toBe("外の機械");
    expect(t("outside.early")).toBe("早めに出す");
    expect(t("button.prepareOutside")).toBe("外の音を録る準備");
    expect(t("settings.midiClock")).toBe("MIDI クロックを送る");
    expect(t("freeze.blocked.outside")).toBe("外の機械の音は meloet の中にないので、フリーズできません");
    expect(t("msg.outsideRecordingReady", { track: "4 reface DXの音" })).toBe("4 reface DXの音 に外の機械の音を録ります ・ R で録音");
    expect(stepNameText("setOutside")).toBe("外の機械の設定を変える");
  });
});

describe("the parameters panel", () => {
  it("reads whole numbers in range", () => {
    expect(readWhole("12", 0, OUTSIDE_EARLY_MAX_MS)).toBe(12);
    expect(readWhole(" 900 ", 0, OUTSIDE_EARLY_MAX_MS)).toBe(500);
    expect(readWhole("-3", 0, 10)).toBe(0);
    expect(readWhole("1.5", 0, 10)).toBeNull();
    expect(readWhole("x", 0, 10)).toBeNull();
  });

  it("reads full-width digits and the U+2212 minus as the other number boxes do", () => {
    expect(readWhole("１２", 1, 16)).toBe(12);
    expect(readWhole("　３０　", 0, OUTSIDE_EARLY_MAX_MS)).toBe(30);
    expect(readWhole("−3", -10, 10)).toBe(-3);
  });

  it("shows the port, the channel from 1 and the time early, and sends one step for each", () => {
    const s = scene("r14X2");
    app.setState(s);
    const { track, view } = outsideOf(s);
    mounted = mount(OutsidePanel, { target, props: { track, view } });
    flushSync();
    expect(text(target.querySelector('[data-test="outside-port"]'))).toBe("reface DX");
    expect(text(target.querySelector('[data-test="outside-channel"]'))).toBe("1");
    expect(text(target.querySelector('[data-test="outside-early"]'))).toBe("12");
    (target.querySelector('[data-test="outside-channel"]') as HTMLButtonElement).click();
    flushSync();
    const input = target.querySelector('input[data-test="outside-channel"]') as HTMLInputElement;
    input.value = "10";
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setOutside", track, channel: 9, earlyMs: 12 });
    (target.querySelector('[data-test="outside-prepare"]') as HTMLButtonElement).click();
    expect(app.sent.at(-1)).toEqual({ type: "prepareOutsideRecording", track });
  });

  it("shows a device pulled out in gray.8", () => {
    const s = scene("r14X2Missing");
    app.setState(s);
    const { track, view } = outsideOf(s);
    mounted = mount(OutsidePanel, { target, props: { track, view } });
    flushSync();
    const port = target.querySelector('[data-test="outside-port"]')!;
    expect(text(port)).toBe("reface DX（つながっていません）");
    expect(port.classList.contains("missing")).toBe(true);
  });
});

describe("the fake", () => {
  it("changes the channel and the time early as one step, and makes the vocal track that records it back", async () => {
    const s = scene("r14X2") as FakeState;
    const transport = createFakeTransport(s);
    let state = s as AppState;
    const run = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    const { track } = outsideOf(state);
    const before = state.song.undoCount;
    await run({ type: "setOutside", track, channel: 3, earlyMs: 40 });
    expect(outsideOf(state).view).toMatchObject({ channel: 3, earlyMs: 40 });
    expect(state.song.undoCount).toBe(before + 1);
    await run({ type: "setOutside", track, channel: 3, earlyMs: 40 });
    expect(state.song.undoCount).toBe(before + 1);
    await run({ type: "prepareOutsideRecording", track });
    const at = state.song.tracks.findIndex((x) => x.id === track);
    const made = state.song.tracks[at + 1]!;
    expect(made.name).toBe("reface DXの音");
    expect(made.kind).toMatchObject({ kind: "vocal", armed: true });
    expect(state.status.message?.id).toBe("outsideRecordingReady");
    await run({ type: "setMidiClock", port: null });
    expect(state.audio.midiClock).toBeNull();
    await run({ type: "setMidiClock", port: FAKE_OUT_PORTS[0]!.id });
    expect(state.audio.midiClock?.name).toBe("reface DX");
  });
});
