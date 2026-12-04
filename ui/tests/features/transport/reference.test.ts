// 「参考曲」: the toggle and its ▾ in the top band, the reference's marks over the bars, the telemetry's bars of
// the reference, the status line, and the fake's answer.
import { filePath } from "../../support/here";
import { readFileSync } from "node:fs";
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReferenceView } from "../../../src/bridge";
import { createFakeTransport, encodeTelemetry, fakeState } from "../../../scenes";
import { FAKE_REFERENCE, NO_REFERENCE } from "../../../scenes";
import { decodeTelemetry } from "../../../src/bridge/telemetry";
import { signedDb } from "../../../src/model/format";
import ReferenceButton from "../../../src/features/transport/ReferenceButton.svelte";
import { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import { paintSpectrum } from "../../../src/gl/paint";
import { t } from "../../../src/text";
// Both files are written by `cargo test -p meloet-protocol` from the Rust encoder.
import expected from "../../fixtures/telemetry-r13p3.json";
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
  document.querySelectorAll('[data-test="reference-menu"]').forEach((el) => el.parentElement?.remove());
});

function show(reference: ReferenceView): void {
  if (mounted) unmount(mounted);
  mounted = mount(ReferenceButton, { target, props: { reference } });
  flushSync();
}
const toggle = () => target.querySelector<HTMLButtonElement>('[data-test="transport-reference"]')!;
const stub = () => target.querySelector<HTMLButtonElement>('[data-test="transport-reference-stub"]')!;
const menuText = () => document.querySelector('[data-test="reference-menu"]')?.textContent ?? "";

describe("the wording", () => {
  it("is the spec's", () => {
    expect(t("transport.reference")).toBe("参考曲");
    expect(t("transport.referenceChoose")).toBe("参考曲を選ぶ…");
    expect(t("transport.referenceRemove")).toBe("外す");
    expect(t("transport.referenceMissing")).toBe("参考曲が見つかりません");
    expect(t("msg.referenceMatched", { gain: signedDb(-3.1) })).toBe("大きさをそろえて聞いています（−3.1 dB）");
  });

  it("the gain has its sign", () => {
    expect([signedDb(-3.14), signedDb(2), signedDb(0), signedDb(-0.04)]).toEqual(["−3.1", "+2.0", "0.0", "0.0"]);
  });
});

describe("the toggle and its ▾", () => {
  it("with no file the toggle is 「使えない」 and the ▾ chooses one", () => {
    show(NO_REFERENCE);
    expect(toggle().getAttribute("aria-disabled")).toBe("true");
    toggle().click();
    expect(app.sent).toEqual([]);
    stub().click();
    flushSync();
    const buttons = [...document.querySelectorAll<HTMLButtonElement>('[data-test="reference-menu"] button')];
    expect(buttons.map((b) => [b.textContent?.trim(), b.disabled])).toEqual([
      [t("transport.referenceChoose"), false],
      [t("transport.referenceRemove"), true],
    ]);
    buttons[0]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "chooseReference" }]);
    expect(document.querySelector('[data-test="reference-menu"]')).toBeNull();
  });

  it("ready, it turns on and off; on, it is lit", () => {
    show(FAKE_REFERENCE);
    expect(toggle().getAttribute("aria-disabled")).toBe("false");
    toggle().click();
    show({ ...FAKE_REFERENCE, on: true });
    expect(toggle().classList.contains("on")).toBe(true);
    expect(toggle().getAttribute("aria-pressed")).toBe("true");
    toggle().click();
    expect(app.sent).toEqual([
      { type: "setReference", on: true },
      { type: "setReference", on: false },
    ]);
  });

  it("the ▾ names the file and says when it is not found; 「外す」 takes it away", () => {
    show({ file: "好きな曲.flac", state: "missing", on: false, gainDb: null });
    expect(toggle().getAttribute("aria-disabled")).toBe("true");
    stub().click();
    flushSync();
    expect(menuText()).toContain("好きな曲.flac");
    expect(menuText()).toContain("参考曲が見つかりません");
    const remove = [...document.querySelectorAll<HTMLButtonElement>('[data-test="reference-menu"] button')].find(
      (b) => b.textContent?.trim() === t("transport.referenceRemove"),
    )!;
    expect(remove.disabled).toBe(false);
    remove.click();
    expect(app.sent).toEqual([{ type: "removeReference" }]);
  });
});

describe("the reference's marks over the bars", () => {
  const ofColor = (b: Batch, name: Parameters<typeof rgb>[0]) =>
    b
      .rects()
      .filter((r) => r.slice(4).every((v, i) => v === Math.fround(rgb(name)[i]!)))
      .map((r) => r.slice(0, 4));

  it("a mark of two device pixels over each band with its top at the reference's level; none for silence or none", () => {
    const bands = new Uint8Array(24).fill(100);
    const reference = Uint8Array.from({ length: 24 }, (_, i) => (i === 5 ? 0 : i === 6 ? 255 : 200));
    const b = new Batch();
    b.clip(0, 0, 1000, 1000);
    paintSpectrum(b, { x0: 0, y0: 0, x1: 72, y1: 28 }, bands, undefined, reference);
    const marks = ofColor(b, "color.meter.peak");
    expect(marks).toHaveLength(23);
    const top = 28 - Math.round((28 * 200) / 255);
    expect(marks[0]).toEqual([0, top, 2, top + 2]);
    // At the top of the box it stays inside it.
    expect(marks[5]).toEqual([18, 0, 20, 2]);
    const plain = new Batch();
    plain.clip(0, 0, 1000, 1000);
    paintSpectrum(plain, { x0: 0, y0: 0, x1: 72, y1: 28 }, bands);
    expect(ofColor(plain, "color.meter.peak")).toEqual([]);
  });
});

describe("the telemetry", () => {
  it("reads the reference's bars Rust wrote after the mic meters", () => {
    const here = filePath(import.meta.url);
    const dir = here.slice(0, here.lastIndexOf("/"));
    const bytes = new Uint8Array(readFileSync(`${dir}/../../fixtures/telemetry-r13p3.bin`));
    const tm = decodeTelemetry(bytes);
    expect(Array.from(tm.referenceSpectrum!)).toEqual(expected.referenceSpectrum);
    expect(Array.from(tm.spectrum)).toEqual(expected.spectrum);
    expect(Array.from(tm.trackPeaks)).toEqual(expected.trackPeaks);
    expect(tm.mics[0]!.track).toBe(expected.micTrack);
    expect(tm.mics[0]!.pitch).toEqual(expected.micPitch);
    expect(Array.from(tm.folderPeaks!)).toEqual(expected.folderPeaks);
    // Without the flag the same bytes are too long.
    const flagless = bytes.slice();
    flagless[35] = flagless[35]! & ~8;
    expect(() => decodeTelemetry(flagless)).toThrow(/expected/);
  });

  it("the fake writes them as Rust does, and none while off", () => {
    const on = decodeTelemetry(encodeTelemetry({ referenceSpectrum: [5, 6, 7] }, 1, 0, 2));
    expect(Array.from(on.referenceSpectrum!).slice(0, 4)).toEqual([5, 6, 7, 0]);
    expect(decodeTelemetry(encodeTelemetry({}, 1, 0, 2)).referenceSpectrum).toBeNull();
  });
});

describe("the fake", () => {
  it("choosing gives a file ready and off; on, the status line says the gain; 「外す」 takes it away", async () => {
    const transport = createFakeTransport(fakeState());
    await transport.subscribe(
      () => {},
      () => {},
    );
    const now = async () => (await transport.snapshot()).state;
    await transport.send({ type: "setReference", on: true });
    expect((await now()).transport.reference).toEqual(NO_REFERENCE);
    await transport.send({ type: "chooseReference" });
    expect((await now()).transport.reference).toEqual(FAKE_REFERENCE);
    await transport.send({ type: "setReference", on: true });
    expect((await now()).transport.reference.on).toBe(true);
    expect((await now()).status.message).toEqual({ id: "referenceMatched", gainDb: -3.1 });
    await transport.send({ type: "removeReference" });
    expect((await now()).transport.reference).toEqual(NO_REFERENCE);
    expect((await now()).status.message?.id).not.toBe("referenceMatched");
  });
});
