// The multiband compressor and the dynamic EQ in the params panel: their tables, names, bands, values, and
// 「何の音で下げるか」 at the head (the fake's copy of Rust's `takes_key`).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, EffectKind, SelectedInsert } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { fakeKeyChoices } from "../../../scenes/fakeP2";
import { EFFECT_KINDS, EFFECT_PARAMS, FACTORY_PRESETS } from "../../../src/bridge/types";
import { valueText } from "../../../src/model/params";
import RightRail from "../../../src/shell/RightRail.svelte";
import { hasText, t, type TextKey } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state;
const builtin = (s: AppState) => s.params.selected as SelectedInsert;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const spec = (effect: EffectKind, id: string) => EFFECT_PARAMS[effect].find((p) => p.id === id)!;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  vi.unstubAllGlobals();
});
function show(state: AppState): void {
  app.setState(state);
  mounted = mount(RightRail, { target });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(`[data-test="${sel}"]`);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(`[data-test="${sel}"]`)];

describe("the tables of the two effects", () => {
  it("come after the nine, with no presets of their own", () => {
    expect(EFFECT_KINDS.slice(9)).toEqual(["multiband", "dynamicEq"]);
    expect(FACTORY_PRESETS.multiband).toEqual([]);
    expect(FACTORY_PRESETS.dynamicEq).toEqual([]);
  });

  it("the multiband compressor: two crossovers, the two times, then three bands of three", () => {
    const params = EFFECT_PARAMS.multiband;
    expect(params.map((p) => p.id).slice(0, 4)).toEqual(["lowSplit", "highSplit", "attack", "release"]);
    expect(params.slice(0, 4).every((p) => p.group === null)).toBe(true);
    expect(params.slice(4).map((p) => p.group)).toEqual(["low", "low", "low", "mid", "mid", "mid", "high", "high", "high"]);
    expect(spec("multiband", "lowSplit")).toMatchObject({ min: 40, max: 1000, default: 200, unit: "hz" });
    expect(spec("multiband", "highSplit")).toMatchObject({ min: 1000, max: 16000, default: 3000, unit: "hz" });
    expect(spec("multiband", "midRatio")).toMatchObject({ min: 1, max: 20, default: 2, unit: "ratio" });
  });

  it("the dynamic EQ: three bands of four, and nothing moved as it is new; down to −18 dB, up to +6 dB", () => {
    const params = EFFECT_PARAMS.dynamicEq;
    expect(params.map((p) => p.group)).toEqual(["low", "low", "low", "low", "mid", "mid", "mid", "mid", "high", "high", "high", "high"]);
    const amounts = params.filter((p) => p.id.endsWith("Gain"));
    expect(amounts.map((p) => p.id)).toEqual(["lowGain", "midGain", "highGain"]);
    expect(amounts.map((p) => [p.min, p.max, p.default])).toEqual([
      [-18, 6, 0],
      [-18, 6, 0],
      [-18, 6, 0],
    ]);
    expect(spec("dynamicEq", "midFreq")).toMatchObject({ min: 100, max: 10000, default: 1000, unit: "hz" });
  });

  it("every name, row and band has its text", () => {
    for (const kind of ["multiband", "dynamicEq"] as const) {
      expect(hasText(`effect.${kind}`)).toBe(true);
      for (const p of EFFECT_PARAMS[kind]) {
        expect(hasText(`param.${kind}.${p.id}`), `${kind} ${p.id}`).toBe(true);
        if (p.group !== null) expect(hasText(`param.${kind}.group.${p.group}`), `${kind} ${p.group}`).toBe(true);
      }
    }
    expect(t("effect.multiband" as TextKey)).toBe("マルチバンドコンプ");
    expect(t("effect.dynamicEq" as TextKey)).toBe("ダイナミック EQ");
  });

  it("values are written like the other effects'", () => {
    expect(valueText("multiband", spec("multiband", "lowSplit"), 200)).toBe("200 Hz");
    expect(valueText("multiband", spec("multiband", "attack"), 10)).toBe("10.0 ms");
    expect(valueText("multiband", spec("multiband", "lowRatio"), 2)).toBe("2.0 : 1");
    expect(valueText("multiband", spec("multiband", "highThreshold"), -18)).toBe("−18.0 dB");
    expect(valueText("dynamicEq", spec("dynamicEq", "lowWidth"), 1)).toBe("1.0 oct");
    expect(valueText("dynamicEq", spec("dynamicEq", "highGain"), -6)).toBe("−6.0 dB");
    expect(valueText("dynamicEq", spec("dynamicEq", "highGain"), 6)).toBe("+6.0 dB");
    expect(valueText("dynamicEq", spec("dynamicEq", "highGain"), 0)).toBe("0.0 dB");
  });
});

describe("the two in the params panel", () => {
  it("the multiband compressor: its name, 13 rows under three band headings, and 「何の音で下げるか」 at the head", () => {
    show(scene("paramsMultiband"));
    expect(text(q("params")!.querySelector(".who"))).toContain("マルチバンドコンプ");
    expect(text(q("params-count"))).toBe("13 / 13");
    const list = q("params-list")!;
    const first = list.querySelector('[data-test="param-key"], [data-test="param-row"]');
    expect(first?.getAttribute("data-test")).toBe("param-key");
    expect(text(q("param-key-button"))).toBe("このトラック ▾");
    expect([...list.querySelectorAll("[data-group]")].map((g) => text(g.querySelector(".group-name")))).toEqual(["低い音", "中の音", "高い音"]);
    expect(qa("param-value").map(text).slice(0, 7)).toEqual(["200 Hz", "3000 Hz", "10.0 ms", "100 ms", "−18.0 dB", "2.0 : 1", "0.0 dB"]);
    expect(qa("param-row").map((r) => text(r.querySelector(".name"))).slice(0, 7)).toEqual([
      "低と中の境目",
      "中と高の境目",
      "おさえるまで",
      "もどるまで",
      "おさえはじめ",
      "おさえる強さ",
      "持ち上げ",
    ]);
  });

  it("the dynamic EQ: its name, 12 rows under three band headings, and 「何の音で下げるか」 at the head", () => {
    show(scene("paramsDynamicEq"));
    expect(text(q("params")!.querySelector(".who"))).toContain("ダイナミック EQ");
    expect(text(q("params-count"))).toBe("12 / 12");
    expect(q("param-key")).not.toBeNull();
    const list = q("params-list")!;
    expect([...list.querySelectorAll("[data-group]")].map((g) => text(g.querySelector(".group-name")))).toEqual(["低い音", "中の音", "高い音"]);
    expect(qa("param-value").map(text).slice(0, 4)).toEqual(["150 Hz", "1.0 oct", "−30.0 dB", "0.0 dB"]);
    expect(qa("param-row").map((r) => text(r.querySelector(".name"))).slice(0, 4)).toEqual(["高さ", "幅", "しきい値", "上げ下げ"]);
  });
});

describe("the fake's rule of what can hear another track", () => {
  it("the four effects on a track, and no other", () => {
    const s = scene("paramsMultiband");
    const insert = builtin(s).insert;
    const can = EFFECT_KINDS.filter((kind) => fakeKeyChoices(s.song.tracks, insert, kind) !== null);
    expect(can).toEqual(["compressor", "gate", "multiband", "dynamicEq"]);
    expect(fakeKeyChoices(s.song.tracks, { strip: { kind: "master" }, slot: 0 }, "multiband")).toBeNull();
  });

  it("setKey on a dynamic EQ is one step", async () => {
    const tr = createFakeTransport(scene("paramsDynamicEq"));
    await tr.subscribe(
      () => {},
      () => {},
    );
    const now = async () => (await tr.snapshot()).state as AppState;
    let s = await now();
    const insert = builtin(s).insert;
    const source = s.song.tracks[1]!.id;
    const before = s.song.undoCount;
    await tr.send({ type: "setKey", insert, source });
    s = await now();
    expect(s.song.tracks[0]!.slots[0]!.key).toBe(source);
    expect(s.song.undoCount).toBe(before + 1);
  });
});
