// The loudness of two whole mixes matched (user): 「音量をそろえる」 and 「範囲」 of the box while a mix is
// heard, the line of the result and the thin line under it, the list of 「範囲」, and the fake. Listening only: no intent here is a step.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, MixLevelView, MixListenView, SectionBoxView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { reduceMixListen } from "../../../scenes";
import MixListenBox from "../../../src/features/mixer/MixListenBox.svelte";
import { mixLevelLine, mixLevelNote, mixRangeRows, mixRangeText, sameOver } from "../../../src/features/mixer/mixListen";
import { mapOf } from "../../../src/time/bars";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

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
  flushSync();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const q = (id: string) => document.querySelector<HTMLButtonElement>(`[data-test="${id}"]`);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

const level = (change: Partial<MixLevelView> = {}): MixLevelView => ({
  matched: true,
  over: { kind: "loop" },
  bars: { from: 5, to: 9 },
  louderDb: 1.8,
  state: { kind: "measured" },
  ...change,
});
const heard = (change: Partial<MixLevelView> = {}, strips = 2): MixListenView => ({
  from: { kind: "step", index: 11, step: 11 },
  then: true,
  strips,
  passed: 0,
  lost: 0,
  level: level(change),
});
const lineText = (listen: MixListenView) => {
  const line = mixLevelLine(listen);
  if (line === null) return null;
  return line.kind === "differs" ? `${line.before} ${line.amount} ${line.after}` : line.text;
};
const box = (marker: number, name: string, from: number, to: number): SectionBoxView => ({ marker, name, color: null, from, to, bars: (to - from) / 7680 });

describe("the line of the result", () => {
  it("reads as 「聞きくらべ」: louder, quieter, the same", () => {
    expect(lineText(heard())).toBe("この時のミックスだと +1.8 dB 大きくなっていました");
    expect(lineText(heard({ louderDb: -2.4 }))).toBe("この時のミックスだと 2.4 dB 小さくなっていました");
    expect(lineText(heard({ louderDb: 0 }))).toBe("この時のミックスでも、大きさは変わりませんでした");
    expect(lineText(heard({ louderDb: -0.04 }))).toBe("この時のミックスでも、大きさは変わりませんでした");
  });

  it("says why there is no number: measuring, silence, a failed rendering, no range", () => {
    expect(lineText(heard({ louderDb: null, state: { kind: "measuring", percent: 40 } }))).toBe("大きさをはかっています（40 %）");
    expect(lineText(heard({ louderDb: null, state: { kind: "silent" } }))).toBe("この範囲は音が小さすぎて、くらべられませんでした");
    expect(lineText(heard({ louderDb: null, state: { kind: "failed" } }))).toBe("この範囲を鳴らせなかったので、はかれませんでした");
    expect(lineText(heard({ louderDb: null, bars: null, state: { kind: "idle" } }))).toBe("この範囲には何もありません");
  });

  it("is not there while the mix is the song's, and the thin line comes only with a number", () => {
    expect(mixLevelLine(heard({}, 0))).toBeNull();
    expect(mixLevelNote(heard({}, 0))).toBeNull();
    expect(mixLevelNote(heard())).toBe("compare.note");
    expect(mixLevelNote(heard({ state: { kind: "measuring", percent: 10 } }))).toBe("compare.measuringAgain");
    expect(mixLevelNote(heard({ louderDb: null, state: { kind: "measuring", percent: 10 } }))).toBeNull();
  });
});

describe("「範囲」", () => {
  it("says where it is measured, with its bar lines", () => {
    const boxes = [box(4, "サビ", 16 * 7680, 24 * 7680)];
    expect(mixRangeText(level(), boxes)).toBe("ループ 5〜9");
    expect(mixRangeText(level({ bars: null }), boxes)).toBe("ループ");
    expect(mixRangeText(level({ over: { kind: "here" }, bars: { from: 3, to: 11 } }), boxes)).toBe("再生位置から 8 小節（3〜11）");
    expect(mixRangeText(level({ over: { kind: "section", marker: 4 }, bars: { from: 17, to: 25 } }), boxes)).toBe("サビ（17〜25）");
    expect(mixRangeText(level({ over: { kind: "song" }, bars: { from: 1, to: 7 } }), boxes)).toBe("曲ぜんぶ");
  });

  it("lists the loop (off without one), 8 bars from the play position, each section and the whole song, the one measured checked", () => {
    const s = scene("r14M10Listen");
    const bars = mapOf(s.timeline);
    const boxes = [box(4, "A メロ", 0, 8 * 7680), box(6, "サビ", 8 * 7680, 16 * 7680)];
    const rows = mixRangeRows(level({ over: { kind: "section", marker: 6 } }), { start: 4 * 7680, end: 8 * 7680 }, boxes, bars);
    expect(rows.map((r) => [r.label, r.usable, r.checked])).toEqual([
      ["ループ 5〜9", true, false],
      ["再生位置から 8 小節", true, false],
      ["A メロ（1〜9）", true, false],
      ["サビ（9〜17）", true, true],
      ["曲ぜんぶ", true, false],
    ]);
    expect(rows.map((r) => r.value)).toEqual([
      { kind: "loop" },
      { kind: "here" },
      { kind: "section", marker: 4 },
      { kind: "section", marker: 6 },
      { kind: "song" },
    ]);
    const none = mixRangeRows(level(), null, [], bars);
    expect(none.map((r) => [r.label, r.usable, r.checked])).toEqual([
      ["ループ", false, true],
      ["再生位置から 8 小節", true, false],
      ["曲ぜんぶ", true, false],
    ]);
    expect(sameOver({ kind: "section", marker: 1 }, { kind: "section", marker: 2 })).toBe(false);
  });
});

describe("the box", () => {
  it("shows the result and sends 「音量をそろえる」 and a range as one intent each", () => {
    show(MixListenBox, scene("r14M10Listen"));
    expect([...q("mix-listen-level")!.children].map((c) => c.textContent)).toEqual(["この時のミックスだと", "+1.8 dB", "大きくなっていました"]);
    expect(text(document.querySelector('[data-test="mix-listen-level-note"]'))).toBe("そろえて聞くと、ちがいは音の質だけになります");
    expect(q("mix-listen-match")!.getAttribute("aria-pressed")).toBe("true");
    expect(text(q("mix-listen-range"))).toBe("ループ 5〜9 ▾");
    q("mix-listen-match")!.click();
    q("mix-listen-range")!.click();
    flushSync();
    const rows = [...document.querySelectorAll<HTMLButtonElement>('[data-test="mix-listen-range-menu"] button')];
    expect(rows.map((r) => text(r))).toContain("再生位置から 8 小節");
    rows.find((r) => text(r) === "再生位置から 8 小節")!.click();
    flushSync();
    expect(app.sent).toEqual([
      { type: "setListenMixMatch", on: false },
      { type: "measureListenMix", over: { kind: "here" } },
    ]);
    expect(document.querySelector('[data-test="mix-listen-range-menu"]')).toBeNull();
  });

  it("while measuring says how far, with no thin line", () => {
    show(MixListenBox, scene("r14M10Measuring"));
    expect(text(q("mix-listen-level"))).toBe("大きさをはかっています（40 %）");
    expect(document.querySelector('[data-test="mix-listen-level-note"]')).toBeNull();
    expect(text(q("mix-listen-range"))).toBe("再生位置から 8 小節（1〜9） ▾");
  });

  it("with the song's own mix heard, 「音量をそろえる」 and 「範囲」 are off and there is no result", () => {
    const s = scene("r14M10Listen");
    s.workspace.mixListen = { ...s.workspace.mixListen!, strips: 0 };
    show(MixListenBox, s);
    expect(q("mix-listen-match")!.classList.contains("on")).toBe(false);
    for (const id of ["mix-listen-match", "mix-listen-range", "mix-listen-apply"]) {
      expect(q(id)!.disabled).toBe(false);
      expect(q(id)!.getAttribute("aria-disabled")).toBe("true");
      q(id)!.click();
    }
    flushSync();
    expect(app.sent).toEqual([]);
    expect(document.querySelector('[data-test="mix-listen-range-menu"]')).toBeNull();
    expect(q("mix-listen-level")).toBeNull();
  });
});

describe("the fake", () => {
  it("hears over the loop while it is on, takes 「音量をそろえる」 and another range, and nothing is a step", () => {
    const s = scene("r14M10");
    const land = (changes: ReturnType<typeof reduceMixListen>) => {
      for (const ch of changes ?? []) Object.assign(s, { [ch.section]: ch.value });
    };
    const undo = s.song.undoCount;
    s.song.loopRange = { start: 4 * 7680, end: 8 * 7680 };
    s.song.loopOn = true;
    land(reduceMixListen(s, { type: "listenMix", from: { kind: "snapshot", name: "静かめ" } }));
    expect(s.workspace.mixListen!.level).toEqual({ matched: true, over: { kind: "loop" }, bars: { from: 5, to: 9 }, louderDb: 1.8, state: { kind: "measured" } });
    land(reduceMixListen(s, { type: "setListenMixMatch", on: false }));
    expect(s.workspace.mixListen!.level.matched).toBe(false);
    land(reduceMixListen(s, { type: "measureListenMix", over: { kind: "here" } }));
    expect(s.workspace.mixListen!.level).toMatchObject({ over: { kind: "here" }, bars: { from: 1, to: 9 } });
    s.song.loopRange = null;
    land(reduceMixListen(s, { type: "measureListenMix", over: { kind: "loop" } }));
    expect(s.workspace.mixListen!.level).toMatchObject({ matched: false, over: { kind: "loop" }, bars: null, louderDb: null, state: { kind: "idle" } });
    land(reduceMixListen(s, { type: "measureListenMix", over: { kind: "song" } }));
    expect(s.workspace.mixListen!.level).toMatchObject({ over: { kind: "song" }, louderDb: 1.8 });
    expect(s.song.undoCount).toBe(undo);
  });
});
