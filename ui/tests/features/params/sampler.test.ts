// Sounds of the song's own audio. The rows of a sound on every key (their bars and what they send), the panel, the
// shelf's 「この曲の音色」, the drum rows of slices, the words, and the fake's copy of Rust's rules.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, SamplerView, ShelfView } from "../../../src/bridge";
import { createFakeTransport, fakeScene, type FakeState } from "../../../scenes";
import { FIRST_SLICE_KEY, MAX_ENVELOPE_MS } from "../../../src/bridge/types";
import { drumKeysOf, drumName, keysDrums, trackDrums } from "../../../src/model/drums";
import { keysOf, keysRows, loopOf, pieceText, samplerFraction, samplerValue, withField } from "../../../src/features/params/samplerRows";
import SamplerPanel from "../../../src/features/params/SamplerPanel.svelte";
import { shelfCounts, shelfModel, type ShelfLook } from "../../../src/features/shelf/shelfList";
import { sameSound, soundNameText, soundRefName } from "../../../src/model/sounds";
import { stepNameText, t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

/** The sound of the track below 「6 歌」 in the scenes. */
function samplerOf(s: AppState): { track: number; view: SamplerView } {
  const tr = s.song.tracks.find((x) => x.sound.kind === "sampler")!;
  const { kind: _, ...view } = tr.sound as SamplerView & { kind: "sampler" };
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

describe("the rows of a sound on every key", () => {
  it("map their bars to values, the times squared", () => {
    const place = { min: 0, max: 96_000, step: 480, fine: 48 };
    expect(samplerValue(place, 0.5)).toBe(48_000);
    expect(samplerFraction(place, 24_000)).toBe(0.25);
    expect(samplerValue(place, 2)).toBe(96_000);
    expect(samplerFraction(place, -5)).toBe(0);
    const time = { min: 0, max: MAX_ENVELOPE_MS, time: true, step: 10, fine: 1 };
    expect(samplerValue(time, 0.1)).toBe(100);
    expect(samplerFraction(time, 2_500)).toBeCloseTo(0.5);
    for (const v of [0, 7, 300, 9_999]) expect(samplerValue(time, samplerFraction(time, v))).toBe(v);
  });

  it("list the values of the song, the loop's ends only while it loops", () => {
    const { view } = samplerOf(scene("r14E4Keys"));
    const keys = keysOf(view.form)!;
    expect(keys).not.toHaveProperty("kind");
    const rows = keysRows(view, keys);
    expect(rows.map((r) => r.name)).toEqual([
      "はじめ",
      "おわり",
      "ループ",
      "ループのはじめ",
      "ループのおわり",
      "もとの高さ",
      "立ち上がり",
      "おちつくまで",
      "おちつく大きさ",
      "のび",
    ]);
    const of = (field: string) => rows.find((r) => r.field === field)!;
    expect(of("start").text(of("start").value)).toBe("0.050 s");
    expect(of("root").text(of("root").value)).toBe("A3");
    expect(of("sustain").text(of("sustain").value)).toBe("70 %");
    expect(of("releaseMs").text(of("releaseMs").value)).toBe("450 ms");
    expect(of("loop").toggle).toBe(true);
    expect(of("loopEnd").disabled).toBe(false);
    const flat = withField(keys, "loop", 0);
    expect(flat.looped).toBeNull();
    const again = keysRows(view, flat);
    expect(again.find((r) => r.field === "loopStart")!.disabled).toBe(true);
    // Turned on: the second half of what a key plays.
    expect(withField(flat, "loop", 1).looped).toEqual(loopOf(flat));
    expect(loopOf({ ...flat, start: 1_000, end: 3_000 })).toEqual([2_000, 3_000]);
    expect(withField(keys, "loopEnd", 150_000).looped).toEqual([96_000, 150_000]);
    expect(withField(keys, "root", 48).root).toBe(48);
    expect(pieceText(view)).toBe("4.00 秒の音 ・ ステレオ");
    expect(keysOf({ kind: "slices", by: "onsets", cuts: [0] })).toBeNull();
  });
});

describe("the panel", () => {
  it("shows a sound on every key and sends one step for a value and for a layout", async () => {
    const s = scene("r14E4Keys");
    app.setState(s);
    const { track, view } = samplerOf(s);
    mounted = mount(SamplerPanel, { target, props: { track, view } });
    flushSync();
    expect(text(target.querySelector('[data-test="sampler-piece"]'))).toBe("4.00 秒の音 ・ ステレオ");
    expect(target.querySelectorAll('[data-test^="sampler-row-"]').length).toBe(10);
    expect(target.querySelector('[data-test="sampler-layout-keys"]')!.className).toMatch(/on/);
    const loop = target.querySelector('[data-test="sampler-row-loop"] [data-test="sampler-switch"]') as HTMLButtonElement;
    loop.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setSamplerKeys", track, keys: { ...keysOf(view.form)!, looped: null } });
    // The answer: the state of its rev is here, and the fake's state kept nothing of the step.
    await Promise.resolve();
    flushSync();
    // ← on 「もとの高さ」: one key down, one step.
    const root = target.querySelector('[data-test="sampler-row-root"] [data-test="sampler-slider"]') as HTMLElement;
    root.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setSamplerKeys", track, keys: { ...keysOf(view.form)!, root: 56 } });
    (target.querySelector('[data-test="sampler-layout-onsets"]') as HTMLButtonElement).click();
    expect(app.sent.at(-1)).toEqual({ type: "setSamplerLayout", track, layout: "onsets" });
  });

  it("builds a change on the one sent before until the state of its answer is here", async () => {
    const s = scene("r14E4Keys");
    app.setState(s);
    app.setRev(4);
    app.replyWith(5);
    const { track, view } = samplerOf(s);
    const keys = keysOf(view.form)!;
    mounted = mount(SamplerPanel, { target, props: { track, view } });
    flushSync();
    const row = (field: string, part: string) => target.querySelector(`[data-test="sampler-row-${field}"] [data-test="${part}"]`) as HTMLElement;
    (row("loop", "sampler-switch") as HTMLButtonElement).click();
    flushSync();
    await Promise.resolve();
    // The answer names rev 5, whose state has not come: 「もとの高さ」 is changed over the loop just turned off.
    row("root", "sampler-slider").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setSamplerKeys", track, keys: { ...keys, looped: null, root: 56 } });
    // The state of the answers is here and kept nothing of them (core took neither): a change is built on it again.
    await Promise.resolve();
    app.setRev(6);
    flushSync();
    row("root", "sampler-slider").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "setSamplerKeys", track, keys: { ...keys, root: 56 } });
  });

  it("shows slices as a count, and no rows", () => {
    const s = scene("r14E4Slices");
    app.setState(s);
    const { track, view } = samplerOf(s);
    mounted = mount(SamplerPanel, { target, props: { track, view } });
    flushSync();
    expect(text(target.querySelector('[data-test="sampler-slices"]'))).toBe("13 切れ ・ C1 から上の鍵盤に 1 つずつ");
    expect(target.querySelectorAll('[data-test^="sampler-row-"]').length).toBe(0);
    expect(target.querySelector('[data-test="sampler-layout-onsets"]')!.className).toMatch(/on/);
  });
});

describe("slices are drum rows", () => {
  it("named 「切れ 1」 from C1 up, the highest on top", () => {
    const s = scene("r14E4Slices");
    const tr = s.song.tracks.find((x) => x.sound.kind === "sampler")!;
    const drums = trackDrums(tr);
    expect(drums).not.toBe(false);
    expect(drumKeysOf(tr, drums)).toEqual(tr.drumKeys);
    expect(tr.drumKeys![0]).toBe(FIRST_SLICE_KEY + 12);
    expect(drumName(FIRST_SLICE_KEY, drums)).toBe("切れ 1");
    expect(drumName(FIRST_SLICE_KEY + 12, drums)).toBe("切れ 13");
    expect(drumName(FIRST_SLICE_KEY + 13, drums)).toBeNull();
    expect(trackDrums(samplerTrack(scene("r14E4Keys")))).toBe(false);
    // The keys play the slices of the sound the shelf auditions.
    expect(keysDrums(scene("r14E4Shelf"))).not.toBe(false);
  });
});

function samplerTrack(s: AppState) {
  return s.song.tracks.find((x) => x.sound.kind === "sampler")!;
}

describe("the shelf", () => {
  const look: ShelfLook = { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "" };
  it("lists the song's own sounds last, without a star, and counts them", () => {
    const s = scene("r14E4Shelf");
    const model = shelfModel("instruments", s.shelf, s.library, look);
    const at = model.entries.findIndex((e) => e.id === "section:song");
    expect(at).toBeGreaterThan(model.entries.findIndex((e) => e.id === "section:added"));
    const row = model.entries[at + 1];
    expect(row).toMatchObject({ kind: "row", name: "ドラム", sound: { kind: "sampler", id: 90 }, number: "13 切れ" });
    expect(model.entries[at]).toMatchObject({ label: "この曲の音色 ・ 1" });
    const none: ShelfView = { ...s.shelf, samplers: [] };
    expect(shelfCounts(s.shelf, s.library).instruments).toBe(shelfCounts(none, s.library).instruments + 1);
    // Not among the favorites, and found by its name.
    expect(shelfModel("instruments", s.shelf, s.library, { ...look, favoritesOnly: true }).rows.some((r) => r.sound?.kind === "sampler")).toBe(false);
    const found = shelfModel("instruments", s.shelf, s.library, { ...look, query: "ドラ" });
    expect(found.rows.some((r) => r.sound?.kind === "sampler")).toBe(true);
    expect(shelfModel("effects", s.shelf, s.library, look).entries.some((e) => e.id === "section:song")).toBe(false);
    expect(soundRefName({ kind: "sampler", id: 90 }, s.library, s.shelf.samplers)).toBe("ドラム");
    expect(sameSound({ kind: "sampler", id: 90 }, { kind: "sampler", id: 90 })).toBe(true);
    expect(sameSound({ kind: "sampler", id: 90 }, { kind: "sampler", id: 91 })).toBe(false);
  });
});

describe("the words", () => {
  it("of the steps, the menu, the panel and the status line", () => {
    expect(stepNameText("makeSampler")).toBe("音色にする");
    expect(stepNameText("setSampler")).toBe("音色を変える");
    expect(t("menu.makeSampler")).toBe("音色にする");
    expect([t("sampler.layoutKeys"), t("sampler.layoutOnsets"), t("sampler.layoutBeats")]).toEqual(["鍵盤に並べる", "音の頭で切る", "拍で切る"]);
    expect(t("button.samplerFromFile")).toBe("音のファイルから作る…");
    expect(t("msg.samplerUnreadable", { name: "ループ" })).toBe("「ループ」の音が読めなかったので、音色にできませんでした");
    expect(soundNameText({ kind: "sampler", name: "ドラム" })).toBe("ドラム");
  });
});

describe("the fake", () => {
  it("makes a sound of a clip on a new track below it, and changes every track of the sound", async () => {
    const s = scene("r14E4Clip") as FakeState;
    const transport = createFakeTransport(s);
    let state = s as AppState;
    const run = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    const vocal = state.song.tracks.findIndex((x) => x.kind.kind === "vocal");
    const clip = state.song.tracks[vocal]!.clips[0]!.id;
    const before = state.song.undoCount;
    await run({ type: "makeSampler", clip, layout: "onsets" });
    expect(state.song.undoCount).toBe(before + 1);
    const made = state.song.tracks[vocal + 1]!;
    expect(made.sound.kind).toBe("sampler");
    expect(made.name).toBe("歌 テイク 1");
    expect(made.drumKeys?.length).toBeGreaterThan(1);
    expect(state.song.playTarget).toBe(made.id);
    expect(state.shelf.samplers.length).toBe(1);
    expect(state.params.selected).toMatchObject({ kind: "sound", track: made.id });
    await run({ type: "setSamplerLayout", track: made.id, layout: "keys" });
    expect(state.song.undoCount).toBe(before + 2);
    const now = state.song.tracks[vocal + 1]!;
    expect(now.drumKeys).toBeNull();
    expect(now.sound.kind === "sampler" && now.sound.form.kind).toBe("keys");
    // The same layout again is no step.
    await run({ type: "setSamplerLayout", track: made.id, layout: "keys" });
    expect(state.song.undoCount).toBe(before + 2);
    await run({ type: "makeSampler", clip, layout: "beats" });
    expect(state.status.message).toEqual({ id: "samplerNoBeat" });
  });
});
