// The drawn EQ. Its line is the model's (the table Rust writes), its rows follow the bands in use, its points
// are dragged into one step, the telemetry carries the sound behind it, and the fake answers as Rust does.
import { filePath } from "../../support/here";
import { readFileSync } from "node:fs";
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, SelectedInsert } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { EQ_SPECTRUM_BANDS } from "../../../src/bridge/generated/r14m5";
import { decodeTelemetry } from "../../../src/bridge/telemetry";
import { EFFECT_PARAMS } from "../../../src/bridge/types";
import { stepNameText } from "../../../src/features/history/stepText";
import { cancelDrag } from "../../../src/state/drag.svelte";
import {
  EQ_BAND_ROWS,
  bandAt,
  bandDb,
  bandNear,
  bandOfRow,
  chosenText,
  dragTo,
  eqDb,
  freeBand,
  freqAt,
  inUse,
  wheelWidth,
  withBand,
  xOf,
  yOf,
} from "../../../src/model/eq";
import { allRows } from "../../../src/model/params";
import RightRail from "../../../src/shell/RightRail.svelte";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import { EQ_COLORS, paintEq } from "../../../src/gl/eqPaint";
import { REGIONS } from "../../../src/gl/budget";
import { t } from "../../../src/text";
// Written by `cargo test -p meloet-protocol` from the model's line and the Rust encoder.
import curves from "../../fixtures/eq-curve-table.json";
import telemetryExpected from "../../fixtures/telemetry-r14m5.json";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const at = (id: string) => EFFECT_PARAMS.eq4.findIndex((p) => p.id === id);
const defaults = () => EFFECT_PARAMS.eq4.map((p) => p.default);
const scene = (name: string) => fakeScene(name)!.state;
const eqOf = (s: AppState) => s.params.selected as SelectedInsert;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => {
    f(0);
    return 0;
  });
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

describe("the line", () => {
  it("is the model's at every frequency, rate and band (Rust's table)", () => {
    let worst = 0;
    for (const setting of curves.settings) {
      for (const curve of setting.curves) {
        curves.freqs.forEach((freq, i) => {
          worst = Math.max(worst, Math.abs(eqDb(setting.values, freq, curve.rate) - curve.db[i]!));
          curve.bands.forEach((band, b) => {
            worst = Math.max(worst, Math.abs(bandDb(setting.values, b, freq, curve.rate) - band[i]!));
          });
        });
      }
    }
    expect(worst).toBeLessThan(1e-6);
    expect(curves.settings.length).toBe(4);
  });

  it("is flat as the EQ is new, and bands 5 to 8 count only while in use", () => {
    const v = defaults();
    expect(Math.abs(eqDb(v, 1000, 48000))).toBeLessThan(1e-9);
    expect([0, 1, 2, 3, 4, 5, 6, 7].map((b) => inUse(v, b))).toEqual([true, true, true, true, false, false, false, false]);
    expect(freeBand(v)).toBe(4);
    v[at("band5On")] = 1;
    v[at("band5Gain")] = 6;
    v[at("band5Freq")] = 300;
    expect(eqDb(v, 300, 48000)).toBeCloseTo(6, 6);
    expect(freeBand(v)).toBe(5);
  });
});

describe("the bands and their rows", () => {
  it("each band has the rows of its table, and a row names its band", () => {
    expect(EQ_BAND_ROWS.map((b) => EFFECT_PARAMS.eq4[b.freq]!.id)).toEqual(["lowFreq", "lowMidFreq", "highMidFreq", "highFreq", "band5Freq", "band6Freq", "band7Freq", "band8Freq"]);
    expect(EQ_BAND_ROWS[0]!.cut).toEqual({ on: at("lowCut"), slope: at("lowSlope") });
    expect(EQ_BAND_ROWS[3]!.width).toBeNull();
    expect(EQ_BAND_ROWS[7]!.on).toBe(at("band8On"));
    expect(bandOfRow(at("highMidWidth"))).toBe(2);
    expect(bandOfRow(at("highSlope"))).toBe(3);
    expect(bandOfRow(at("band6Gain"))).toBe(5);
  });

  it("the list has band 5 to 8 only while in use, and the gain of a band that cuts does nothing", () => {
    const v = defaults();
    v[at("band6On")] = 1;
    v[at("highCut")] = 1;
    const groups = allRows("eq4", v);
    expect(groups.map((g) => g.name)).toEqual(["低い音", "中の低い音", "中の高い音", "高い音", "帯域 6"]);
    expect(groups[4]!.rows.map((r) => r.name)).toEqual(["使う", "高さ", "上げ下げ", "幅"]);
    const high = groups[3]!.rows;
    expect(high.map((r) => [r.name, r.idle === true])).toEqual([
      ["高さ", false],
      ["上げ下げ", true],
      ["高い音を落とす", false],
      ["傾き", false],
    ]);
  });
});

describe("where things are", () => {
  it("the x axis is 20 Hz to 20 kHz on a log scale, the y axis ±20 dB", () => {
    expect(xOf(20, 300)).toBeCloseTo(0, 9);
    expect(xOf(20000, 300)).toBeCloseTo(300, 9);
    expect(freqAt(xOf(632.5, 300), 300)).toBeCloseTo(632.5, 6);
    expect(yOf(0, 144)).toBe(72);
    expect(yOf(20, 144)).toBe(0);
  });

  it("a drag keeps a band in its range, the gain to 0.1 dB, and a band that cuts keeps its gain", () => {
    const v = defaults();
    const from = bandAt(v, 1);
    const to = dragTo(1, 300, -50, 300, 144, from);
    expect(to).toEqual({ freq: 5000, gain: 18, width: 1 });
    expect(dragTo(1, xOf(1234.56, 300), yOf(-4.44, 144), 300, 144, from)).toEqual({ freq: 1234.6, gain: -4.4, width: 1 });
    v[at("lowCut")] = 1;
    v[at("lowGain")] = 6;
    const moved = withBand(v, 0, { freq: 80, gain: -12, width: 3 });
    expect([moved[at("lowFreq")], moved[at("lowGain")]]).toEqual([80, 6]);
    expect(bandAt(v, 0).gain).toBe(0);
    expect(wheelWidth(1, true)).toBe(1.12);
    expect(wheelWidth(0.2, false)).toBe(0.2);
  });

  it("the point under the pointer, the nearest of those in use", () => {
    const v = defaults();
    const p = bandAt(v, 2);
    expect(bandNear(v, xOf(p.freq, 300) + 3, yOf(p.gain, 144) - 2, 300, 144, 12)).toBe(2);
    expect(bandNear(v, xOf(p.freq, 300) + 30, yOf(p.gain, 144), 300, 144, 12)).toBeNull();
    expect(bandNear(v, xOf(200, 300), yOf(0, 144), 300, 144, 12)).toBeNull();
  });

  it("the chosen band is said as the proposal card's sample", () => {
    const v = defaults();
    v[at("highMidFreq")] = 2400;
    v[at("highMidGain")] = -4.5;
    v[at("highMidWidth")] = 1.2;
    expect(chosenText(v, 2)).toBe("選択：帯域 3 ・ 2.4 kHz ・ −4.5 dB ・ 幅 1.2");
    expect(chosenText(v, 0)).toBe("選択：帯域 1 ・ 100 Hz ・ 0.0 dB");
    v[at("lowCut")] = 1;
    expect(chosenText(v, 0)).toBe("選択：帯域 1 ・ 100 Hz ・ 24 dB/oct");
    expect(chosenText(v, 3, { freq: 12000, gain: 3, width: 1 })).toBe("選択：帯域 4 ・ 12 kHz ・ +3.0 dB");
    expect(chosenText(v, 3, { freq: 9990, gain: 3, width: 1 })).toBe("選択：帯域 4 ・ 10 kHz ・ +3.0 dB");
    expect(chosenText(v, 3, { freq: 999.6, gain: 3, width: 1 })).toBe("選択：帯域 4 ・ 1.0 kHz ・ +3.0 dB");
    expect(chosenText(v, 3, { freq: 999.4, gain: 3, width: 1 })).toBe("選択：帯域 4 ・ 999 Hz ・ +3.0 dB");
    expect(chosenText(v, 3, { freq: 9949, gain: 3, width: 1 })).toBe("選択：帯域 4 ・ 9.9 kHz ・ +3.0 dB");
  });
});

describe("the picture", () => {
  const rectsOf = (b: Batch, color: Parameters<typeof rgb>[0]) => b.rects().filter((x) => x.slice(4).every((v, i) => v === Math.fround(rgb(color)[i]!)));

  it("the ground, the line, a point for each band in use and the chosen one in gray.10; the sound only when there is", () => {
    const out = new Batch();
    out.clip(0, 0, 1000, 1000);
    const v = defaults();
    paintEq(out, { x0: 0, y0: 0, x1: 300, y1: 144 }, { values: v, before: null, chosen: 2, rate: 48000 }, null, 1, 100);
    const first = out.rects()[0]!;
    expect(first.slice(0, 4)).toEqual([0, 0, 300, 144]);
    expect(rectsOf(out, EQ_COLORS.soundTop)).toEqual([]);
    // The flat line sits on the 0 dB line, two pixels thick.
    const line = rectsOf(out, EQ_COLORS.line);
    expect(line.length).toBe(300 + 3 * 8);
    expect(line[0]!.slice(1, 4)).toEqual([71, 1, 73]);
    // The chosen point is round and 12 px across; the others 8.
    const chosen = rectsOf(out, EQ_COLORS.chosen);
    expect(chosen.length).toBe(12);

    const withSound = new Batch();
    withSound.clip(0, 0, 1000, 1000);
    const sound = new Uint8Array(EQ_SPECTRUM_BANDS).fill(128);
    paintEq(withSound, { x0: 0, y0: 0, x1: 300, y1: 144 }, { values: v, before: v, chosen: 2, rate: 48000 }, sound, 1, 100);
    const top = rectsOf(withSound, EQ_COLORS.soundTop);
    expect(top.length).toBe(1);
    expect(top[0]![1]).toBe(144 - Math.round((128 / 255) * 144));
    expect(rectsOf(withSound, EQ_COLORS.before).length).toBeGreaterThan(300);
  });

  it("is a region of its own", () => {
    expect(REGIONS.eqGraph).toEqual({ opaque: false });
  });
});

describe("the telemetry", () => {
  it("reads the EQ's bars Rust wrote after the reference's", () => {
    const here = filePath(import.meta.url);
    const dir = here.slice(0, here.lastIndexOf("/"));
    const tm = decodeTelemetry(new Uint8Array(readFileSync(`${dir}/../../fixtures/telemetry-r14m5.bin`)));
    expect(Array.from(tm.eqSpectrum!)).toEqual(telemetryExpected.eqSpectrum);
    expect(Array.from(tm.referenceSpectrum!)).toEqual(telemetryExpected.referenceSpectrum);
    expect(Array.from(tm.moreReturnPeaks!)).toEqual(telemetryExpected.moreReturnPeaks);
  });
});

describe("in the params panel", () => {
  it("the drawn view is above the rows, with its buttons in the row of 「プリセット ▾」", () => {
    show(scene("r14M5"));
    expect(q("eq-graph")).not.toBeNull();
    expect(q("eq-spectrum")?.classList.contains("on")).toBe(true);
    expect(q("eq-chosen")?.textContent).toBe("選択：帯域 3 ・ 2.4 kHz ・ −4.5 dB ・ 幅 1.2");
    const groups = [...target.querySelectorAll("[data-group]")].map((g) => g.querySelector(".group-name")?.textContent);
    expect(groups).toEqual(["低い音", "中の低い音", "中の高い音", "高い音", "帯域 5"]);
    q("eq-spectrum")!.click();
    q("eq-add")!.click();
    const sel = eqOf(app.current.state!);
    expect(app.sent).toEqual([
      { type: "setEqSpectrum", on: false },
      { type: "addEqBand", insert: sel.insert, at: null },
    ]);
  });

  it("a point dragged is heard once a frame and is one step when let go; Esc goes back", () => {
    show(scene("r14M5"));
    const hit = q("eq-hit")!;
    // jsdom lays nothing out: the view is 300 × 144 at the top left.
    q("eq-graph")!.querySelector<HTMLElement>(".graph")!.getBoundingClientRect = () => new DOMRect(0, 0, 300, 144);
    const sel = eqOf(app.current.state!);
    const p = bandAt(sel.values, 2);
    const point = (type: string, x: number, y: number) =>
      hit.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true }));
    const x = xOf(p.freq, 300);
    const y = yOf(p.gain, 144);
    point("pointerdown", x, y);
    point("pointermove", x + 30, y - 18);
    point("pointermove", x + 40, y - 18);
    point("pointerup", x + 40, y - 18);
    flushSync();
    const moves = app.sent.filter((c) => c.type === "setEqBand");
    expect(moves.map((c) => c.type === "setEqBand" && c.commit)).toEqual([false, false, true]);
    const last = moves.at(-1)!;
    expect(last).toMatchObject({ insert: sel.insert, band: 2, width: 1.2 });
    expect(last.type === "setEqBand" && last.gain).toBeCloseTo(-4.5 + 5, 5);
    // The band was chosen already: no row is chosen again.
    expect(app.sent.some((c) => c.type === "selectParam")).toBe(false);

    app.sent.length = 0;
    point("pointerdown", x, y);
    point("pointermove", x + 30, y);
    expect(cancelDrag()).toBe(true);
    point("pointerup", x + 30, y);
    flushSync();
    expect(app.sent.map((c) => c.type)).toContain("setEqBand");
    expect(app.sent.filter((c) => c.type === "setEqBand" && c.commit)).toEqual([]);
  });

  it("a double click where there is no point puts a band there; the wheel turns a peak's width", () => {
    show(scene("r14M5"));
    const hit = q("eq-hit")!;
    q("eq-graph")!.querySelector<HTMLElement>(".graph")!.getBoundingClientRect = () => new DOMRect(0, 0, 300, 144);
    const sel = eqOf(app.current.state!);
    hit.dispatchEvent(new MouseEvent("dblclick", { clientX: xOf(5000, 300), clientY: yOf(6, 144), bubbles: true }));
    const add = app.sent.find((c) => c.type === "addEqBand");
    expect(add?.type === "addEqBand" && add.at![0]).toBeCloseTo(5000, -1);
    expect(add?.type === "addEqBand" && add.at![1]).toBe(6);
    app.sent.length = 0;
    const p = bandAt(sel.values, 1);
    hit.dispatchEvent(new WheelEvent("wheel", { clientX: xOf(p.freq, 300), clientY: yOf(p.gain, 144), deltaY: -100, bubbles: true, cancelable: true }));
    flushSync();
    const turn = app.sent.filter((c) => c.type === "setEqBand");
    expect(turn).toEqual([{ type: "setEqBand", insert: sel.insert, band: 1, freq: p.freq, gain: p.gain, width: wheelWidth(p.width, true), commit: false }]);
  });

  it("the fake answers as Rust does", async () => {
    const transport = createFakeTransport(scene("r14M5New"));
    await transport.subscribe(
      () => {},
      () => {},
    );
    const now = async () => (await transport.snapshot()).state;
    const insert = eqOf(await now()).insert;
    await transport.send({ type: "setEqBand", insert, band: 1, freq: 300, gain: 4, width: 2, commit: false });
    expect(eqOf(await now()).values[at("lowMidFreq")]).toBe(500);
    await transport.send({ type: "setEqBand", insert, band: 1, freq: 300, gain: 4, width: 2, commit: true });
    expect(eqOf(await now()).values.slice(2, 5)).toEqual([300, 4, 2]);
    await transport.send({ type: "addEqBand", insert, at: [700, -3] });
    const added = eqOf(await now());
    expect([added.values[at("band5On")], added.values[at("band5Freq")], added.values[at("band5Gain")], added.row]).toEqual([1, 700, -3, at("band5Freq")]);
    await transport.send({ type: "removeEqBand", insert, band: 4 });
    expect(eqOf(await now()).values[at("band5On")]).toBe(0);
    expect((await now()).workspace.eqSpectrum).toBe(false);
    await transport.send({ type: "setEqSpectrum", on: true });
    expect((await now()).workspace.eqSpectrum).toBe(true);
  });
});

describe("the wording", () => {
  it("the step names say the band from 1", () => {
    expect(stepNameText({ kind: "moveEqBand", band: 2 })).toBe("EQ 4 バンドの「帯域 3」を動かす");
    expect(stepNameText({ kind: "addEqBand", band: 4 })).toBe("EQ 4 バンドに「帯域 5」を足す");
    expect(stepNameText({ kind: "removeEqBand", band: 7 })).toBe("EQ 4 バンドの「帯域 8」を外す");
    expect(t("eq.spectrum")).toBe("スペクトル");
  });
});
