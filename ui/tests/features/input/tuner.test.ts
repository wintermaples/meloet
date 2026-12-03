// 「チューナー」 in the input meter's right part (spec 3): the switch, the reading 「A4 +12」 or 「—」 and its bar
// from −50 to +50 cents, read from the telemetry's mic meter of the vocal track shown.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, MicMeter } from "../../../src/bridge";
import { fakeScene } from "../../../scenes/fake";
import { reduceTuner } from "../../../scenes/fakeV9";
import InputMeter from "../../../src/features/input/InputMeter.svelte";
import MicTuner from "../../../src/features/input/MicTuner.svelte";
import { signedCents, tunerFill, tunerStamp, tunerText, tunerWidest } from "../../../src/features/input/tuner";
import { watchSlots, type GlSlot } from "../../../src/gl/slot";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const slots = new Map<HTMLElement, GlSlot>();
let stopWatch: () => void = () => {};
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  slots.clear();
  stopWatch = watchSlots({
    attach: (node, slot) => slots.set(node, slot),
    update: (node, slot) => slots.set(node, slot),
    detach: (node) => slots.delete(node),
  });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  stopWatch();
});

function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}

const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const scene = (name: string) => fakeScene(name)!.state as AppState;
const vocalOf = (s: AppState) => s.song.tracks.find((x) => x.kind.kind === "vocal")!;
const mic = (track: number, pitch: MicMeter["pitch"]): MicMeter => ({ track, peak: [0.25, 0.25], clipped: false, stereo: false, pitch });

describe("the reading", () => {
  it("is the nearest note and the cents with their sign, 「—」 with no pitch", () => {
    expect(tunerText({ note: 69, cents: 12 })).toBe("A4 +12");
    expect(tunerText({ note: 61, cents: -5 })).toBe("C#4 −5");
    expect(tunerText({ note: 40, cents: 0 })).toBe("E2 +0");
    expect(tunerText(null)).toBe(t("meter.tunerNone"));
    expect(signedCents(-50)).toBe("−50");
    expect(tunerWidest()).toBe("C#4 −50");
    // Every reading of the range the detector finds (70 Hz to 1 kHz) is as long as the widest at most.
    for (let note = 37; note <= 84; note++) {
      for (const cents of [-50, -9, 0, 9, 50]) expect(tunerText({ note, cents }).length).toBeLessThanOrEqual(tunerWidest().length);
    }
  });

  it("fills its bar from the middle to the cents, and stamps the canvas only when the shown value changes", () => {
    expect(tunerFill(null)).toBeNull();
    expect(tunerFill({ note: 69, cents: 0 })).toEqual({ from: 0.5, width: 0 });
    expect(tunerFill({ note: 69, cents: 25 })).toEqual({ from: 0.5, width: 0.25 });
    expect(tunerFill({ note: 69, cents: -50 })).toEqual({ from: 0, width: 0.5 });
    expect(tunerFill({ note: 69, cents: 50 })).toEqual({ from: 0.5, width: 0.5 });
    const stamps = new Set<number>([tunerStamp(null)]);
    for (let note = 0; note < 128; note++) for (let cents = -50; cents <= 50; cents++) stamps.add(tunerStamp({ note, cents }));
    expect(stamps.size).toBe(1 + 128 * 101);
  });
});

describe("the switch", () => {
  it("is off at first and shows no reading; pressing it sends setTuner", () => {
    const s = scene("vocalTrack");
    expect(s.workspace.tuner).toBe(false);
    show(MicTuner, s, { track: vocalOf(s).id, slim: false, measuring: false });
    const button = q('[data-test="tuner"]')!;
    expect(button.textContent).toBe(t("meter.tuner"));
    expect(button.getAttribute("aria-pressed")).toBe("false");
    expect(q('[data-test="tuner-reading"]')).toBeNull();
    button.click();
    expect(app.sent).toEqual([{ type: "setTuner", on: true }]);
  });

  it("while on: accent, and the reading of its own track under the inputMeter canvas", () => {
    const s = scene("r13V9");
    const id = vocalOf(s).id;
    show(MicTuner, s, { track: id, slim: false, measuring: false });
    const button = q('[data-test="tuner"]')!;
    expect(button.classList.contains("on")).toBe(true);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    const reading = q('[data-test="tuner-reading"]')!;
    expect(reading.textContent).toBe("—");
    app.setTelemetry(app.telemetryWith({ mics: [mic(id, { note: 69, cents: 12 })] }));
    flushSync();
    expect(reading.textContent).toBe("A4 +12");
    expect(q(".fill")!.style.left).toBe("50%");
    expect(q(".fill")!.style.width).toBe("12%");
    expect(slots.get(q(".reading")!)).toEqual({ kind: "cover", stamp: 69_012 });
    // Another track's reading is not this one's.
    app.setTelemetry(app.telemetryWith({ mics: [mic(id + 1, { note: 50, cents: 3 })] }));
    flushSync();
    expect(reading.textContent).toBe("—");
    expect(q(".fill")).toBeNull();
    app.setTelemetry(app.telemetryWith({ mics: [mic(id, null)] }));
    flushSync();
    expect(reading.textContent).toBe("—");
    button.click();
    expect(app.sent).toEqual([{ type: "setTuner", on: false }]);
  });

  it("the switch alone where there is no room for the reading", () => {
    const s = scene("r13V9");
    show(MicTuner, s, { track: vocalOf(s).id, slim: true, measuring: false, reading: false });
    expect(q('[data-test="tuner"]')!.classList.contains("on")).toBe(true);
    expect(q('[data-test="tuner-reading"]')).toBeNull();
  });
});

describe("in the input meter", () => {
  it("is in the right part, after the dB reading; the ruler measures it with its reading and its switch", () => {
    const s = scene("r13V9");
    show(InputMeter, s);
    const half = q('[data-test="meter-mic-half"]')!;
    const tuner = half.querySelector('[data-test="tuner-part"]')!;
    expect(tuner).not.toBeNull();
    const db = half.querySelector('[data-test="mic-db"]')!;
    expect(db.compareDocumentPosition(tuner) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(q('.ruler [data-part="tuner"]')).not.toBeNull();
    expect(q('.ruler [data-part="tuner-switch"]')!.textContent).toBe(t("meter.tuner"));
    expect(q('.ruler [data-part="tuner"]')!.textContent).toContain(tunerWidest());
  });

  it("not without a vocal track", () => {
    show(InputMeter, scene("connect3"));
    expect(q('[data-test="tuner"]')).toBeNull();
  });
});

describe("the fake", () => {
  it("takes setTuner as a setting, not a step", () => {
    const s = scene("vocalRec") as Parameters<typeof reduceTuner>[0];
    expect(reduceTuner(s, { type: "setMonoListen", on: true })).toBeNull();
    expect(reduceTuner(s, { type: "setTuner", on: false })).toEqual([]);
    const changes = reduceTuner(s, { type: "setTuner", on: true })!;
    expect(changes).toEqual([{ section: "workspace", value: { ...s.workspace, tuner: true } }]);
  });
});
