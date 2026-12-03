// 「声の音 ▾」 and 「強さ」 of a vocal track's strip, the fake's copy of Rust's chain, the history rows and the wording.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, HistoryRow, VoicePresetId } from "../../../src/bridge";
import { INSERT_SLOTS, VOICE_PRESETS, VOICE_STRENGTH_DEFAULT } from "../../../src/bridge/types";
import { fakeScene, reduceMixer } from "../../../scenes/fake";
import { FAKE_VOICE_NONE, reduceVoicePreset } from "../../../scenes/fakeR13V3";
import { historyRowText, type StepContext } from "../../../src/features/history/stepText";
import { contextMenu } from "../../../src/parts/menu/contextMenu.svelte";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { parseStrength, stepStrength, strengthAt, voiceLabel } from "../../../src/features/mixer/voice";
import { cancelDrag } from "../../../src/state/drag.svelte";
import { t } from "../../../src/text";
import { stepNames } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  vi.useRealTimers();
});
function show(state: AppState): void {
  app.setState(state);
  mounted = mount(MixerStrips, { target });
  flushSync();
}
const strip = (key: string) => target.querySelector<HTMLElement>(`[data-strip="${key}"]`)!;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
function pointer(el: Element, type: string, x: number): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: 0, button: 0 }));
  flushSync();
}
function frame(): void {
  vi.advanceTimersToNextFrame();
  flushSync();
}

describe("the wording of V3", () => {
  it("is the spec's", () => {
    expect(t("voice.title")).toBe("声の音");
    expect(`${t("voice.title")} ${t("voice.open")}`).toBe("声の音 ▾");
    expect(t("voice.preset.none")).toBe("なし");
    expect(VOICE_PRESETS.map((p) => t(`voice.preset.${p.id}`))).toEqual(["くっきり", "やさしく", "ラジオ", "広いホール", "ラップ"]);
    expect(t("voice.changed", { name: "くっきり" })).toBe("くっきり（変えてあります）");
    expect(t("voice.strength")).toBe("強さ");
    expect([stepNames.setVoicePreset.text, stepNames.setVoiceStrength.text]).toEqual(["声の音を選ぶ", "声の音の強さを変える"]);
  });

  it("the button's name", () => {
    expect(voiceLabel(FAKE_VOICE_NONE)).toBe("声の音");
    expect(voiceLabel({ preset: "hall", strength: 60, changed: false })).toBe("広いホール");
    expect(voiceLabel({ preset: "clear", strength: 60, changed: true })).toBe("くっきり（変えてあります）");
  });

  it("the history rows", () => {
    const ctx = { song: scene("r13V3").song, library: scene("r13V3").library } as StepContext;
    const track = { number: 5, name: "歌" };
    const row = (what: HistoryRow["what"], name: HistoryRow["name"]): HistoryRow =>
      ({ name, what, place: { kind: "track", track }, number: 1 }) as unknown as HistoryRow;
    expect(historyRowText(row({ kind: "voice", track, preset: "clear" }, { kind: "setVoicePreset" }), ctx)).toBe("「声の音を選ぶ」・ くっきり");
    expect(historyRowText(row({ kind: "voice", track, preset: null }, { kind: "setVoicePreset" }), ctx)).toBe("「声の音を選ぶ」・ なし");
    expect(historyRowText(row({ kind: "voiceStrength", track, from: 60, to: 85 }, { kind: "setVoiceStrength" }), ctx)).toBe(
      "「声の音の強さを変える」・ 強さ 60 → 85 %",
    );
  });
});

describe("「強さ」 values", () => {
  it("drag, keys and typing", () => {
    expect(strengthAt(60, 15, 100)).toBe(75);
    expect(strengthAt(60, 15, 125)).toBe(72);
    expect(strengthAt(60, 200, 100)).toBe(100);
    expect(strengthAt(60, -200, 100)).toBe(0);
    expect(stepStrength(60, "ArrowRight", false)).toBe(61);
    expect(stepStrength(60, "ArrowDown", true)).toBe(50);
    expect(stepStrength(95, "ArrowUp", true)).toBe(100);
    expect(stepStrength(60, "Enter", false)).toBeUndefined();
    expect(parseStrength("70")).toBe(70);
    expect(parseStrength(" 70 % ")).toBe(70);
    expect(parseStrength("７０％")).toBe(70);
    expect(parseStrength("250")).toBe(100);
    expect(parseStrength("-5")).toBeUndefined();
    expect(parseStrength("abc")).toBeUndefined();
  });
});

describe("the fake's chain", () => {
  type Track = Parameters<typeof reduceVoicePreset>[0][number];
  const vocal = (inserts: Track["inserts"]): Track => ({ id: 1, kind: { kind: "vocal", input: "mono1", inputReady: true, armed: false, monitor: false }, voice: { ...FAKE_VOICE_NONE }, inserts });
  const choose = (tr: Track, preset: VoicePresetId | null, busy = false) => reduceVoicePreset([tr], { type: "setVoicePreset", track: 1, preset }, busy);

  it("goes before the person's inserts, and 「なし」 leaves them", () => {
    const tr = vocal(["limiter", null, null, null]);
    expect(choose(tr, "rap")).toBeNull();
    expect(tr.inserts).toEqual(["gate", "eq4", "compressor", "limiter"]);
    expect(tr.voice).toEqual({ preset: "rap", strength: VOICE_STRENGTH_DEFAULT, changed: false });
    reduceVoicePreset([tr], { type: "setVoiceStrength", track: 1, strength: 85, commit: false }, false);
    expect(tr.voice!.strength).toBe(60);
    reduceVoicePreset([tr], { type: "setVoiceStrength", track: 1, strength: 85, commit: true }, false);
    choose(tr, "gentle");
    expect(tr.inserts).toEqual(["eq4", "compressor", "reverb", "limiter"]);
    expect(tr.voice!.strength).toBe(85);
    choose(tr, null);
    expect(tr.inserts).toEqual([null, null, null, "limiter"]);
    expect(tr.voice).toEqual(FAKE_VOICE_NONE);
  });

  it("says so when there is no room, and does nothing while recording", () => {
    const tr = vocal(["limiter", null, "chorus", null]);
    expect(choose(tr, "clear")).toEqual({ id: "voiceNoRoom", free: 1 });
    expect(tr.inserts).toEqual(["limiter", null, "chorus", null]);
    expect(choose(vocal([null, null, null, null]), "clear", true)).toBeNull();
    for (const p of VOICE_PRESETS) expect(p.effects.length).toBeLessThan(INSERT_SLOTS);
  });

  it("through the mixer's reducer", () => {
    const s = scene("r13V3");
    const done = reduceMixer(s, s.shelf, s.song, { type: "setVoicePreset", track: s.song.tracks[6]!.id, preset: "radio" })!;
    expect(done.song.tracks[6]!.voice).toEqual({ preset: "radio", strength: 60, changed: false });
    expect((done.song.tracks[6] as unknown as { inserts: unknown[] }).inserts).toEqual(["compressor", "saturation", "eq4", null]);
  });
});

describe("the strip", () => {
  it("the vocal tracks have 「声の音 ▾」; every strip keeps the rows", () => {
    show(scene("r13V3"));
    const s = app.current.state!;
    const ids = s.song.tracks.map((tr) => tr.id);
    const button = (id: number) => strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-button]");
    expect(ids.slice(0, 4).map(button)).toEqual([null, null, null, null]);
    const name = (id: number) => [text(button(id)!.querySelector(".cut")), text(button(id)!.querySelector(".mark"))];
    expect(name(ids[4]!)).toEqual(["くっきり", "▾"]);
    expect(name(ids[5]!)).toEqual(["やさしく（変えてあります）", "▾"]);
    expect(name(ids[6]!)).toEqual(["声の音", "▾"]);
    expect(button(ids[4]!)!.classList.contains("on")).toBe(true);
    expect(button(ids[6]!)!.classList.contains("on")).toBe(false);
    const strength = (id: number) => strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-strength]");
    expect(strength(ids[4]!)!.dataset.strength).toBe("60");
    expect(strength(ids[5]!)!.dataset.strength).toBe("75");
    expect(strength(ids[6]!)).toBeNull();
    for (const el of target.querySelectorAll("[data-test=mixer-strip]")) expect(el.querySelectorAll("[data-test=mixer-voice] .row").length).toBe(2);
  });

  it("no vocal track: no rows", () => {
    show(scene("mixer"));
    expect(target.querySelector("[data-test=mixer-voice]")).toBeNull();
  });

  it("the list: 「なし」 and the five, the chosen one checked; a row sends the intent", () => {
    show(scene("r13V3"));
    const id = app.current.state!.song.tracks[4]!.id;
    strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-button]")!.click();
    flushSync();
    const entries = contextMenu.open!.entries.filter((e) => e.kind === "row");
    expect(entries.map((e) => (e.kind === "row" ? [t(e.label), e.checked] : null))).toEqual([
      ["なし", false],
      ["くっきり", true],
      ["やさしく", false],
      ["ラジオ", false],
      ["広いホール", false],
      ["ラップ", false],
    ]);
    const hall = entries[4]!;
    if (hall.kind === "row") hall.run();
    expect(app.sent).toEqual([{ type: "setVoicePreset", track: id, preset: "hall" }]);
  });

  it("「強さ」: a drag sends sound only, release one step, Esc cancels", () => {
    show(scene("r13V3"));
    const id = app.current.state!.song.tracks[4]!.id;
    const bar = strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-strength]")!;
    pointer(bar, "pointerdown", 0);
    pointer(bar, "pointermove", 20);
    expect(bar.dataset.strength).toBe("80");
    expect(text(strip(`track-${id}`).querySelector("[data-test=mixer-voice-strength-text]"))).toBe("80 %");
    frame();
    pointer(bar, "pointerup", 20);
    pointer(bar, "pointerdown", 0);
    pointer(bar, "pointermove", -10);
    frame();
    expect(cancelDrag()).toBe(true);
    flushSync();
    expect(app.sent).toEqual([
      { type: "setVoiceStrength", track: id, strength: 80, commit: false },
      { type: "setVoiceStrength", track: id, strength: 80, commit: true },
      { type: "setVoiceStrength", track: id, strength: 50, commit: false },
      { type: "cancelMixPreview" },
    ]);
  });

  it("neither works while recording", () => {
    const s = scene("r13V3");
    s.transport.state = "recording";
    show(s);
    const id = s.song.tracks[4]!.id;
    const button = strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-button]")!;
    expect(button.getAttribute("aria-disabled")).toBe("true");
    button.click();
    expect(contextMenu.open).toBeNull();
    const bar = strip(`track-${id}`).querySelector<HTMLElement>("[data-test=mixer-voice-strength]")!;
    pointer(bar, "pointerdown", 0);
    pointer(bar, "pointermove", 20);
    pointer(bar, "pointerup", 20);
    expect(app.sent).toEqual([]);
  });
});
