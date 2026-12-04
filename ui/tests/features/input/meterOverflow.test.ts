// The input meter's overflow part (spec 3 "Fitting in the smallest window", Input meter; mock LA-Rows1280): what has no room
// goes into it instead of away, its rows in row order, the readings that change while it is open, the small windows that open
// under it, and the split meter's one overflow part at the right end of the whole row.
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import InputMeter from "../../../src/features/input/InputMeter.svelte";
import { meterFit, type MeterFitInput } from "../../../src/features/input/meterFit";
import { closeMenu, menuVisible } from "../../../src/parts/menu/openMenu";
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
  if (menuVisible()) closeMenu();
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

const scene = (name: string, edit: (s: AppState) => void = () => {}) => {
  const s = structuredClone(fakeScene(name)!.state);
  edit(s);
  return s;
};
function show(state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(InputMeter, { target });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const listRows = () =>
  [...(q('[data-test="meter-overflow-list"]')?.querySelectorAll<HTMLElement>(".row") ?? [])].map((r) =>
    [...r.querySelectorAll(".label, .key, .value")].map(text).filter(Boolean).join(" "),
  );
function openList(): void {
  q('[data-test="meter-overflow"]')!.click();
  flushSync();
}

// jsdom lays nothing out: the parts of the hidden copy are as wide as below, and the row is `row` wide (no gaps, no padding).
// Without 「アルペジオ」 (90) and 「キーで弾く」 (70): 890 + the name + pitch bend 100 + modulation 110.
const PARTS: Record<string, number> = { name: 140, typed: 70, octave: 50, arp: 90, bend: 100, mod: 110, sustain: 80, "target-label": 80, "target-value": 120 };
function widths(row: number): void {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return PARTS[this.dataset.part ?? ""] ?? 0;
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.classList.contains("meter") && !this.classList.contains("ruler") ? row : 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    if (!this.classList.contains("ruler")) return 0;
    const typedOn = this.querySelector('[data-part="octave"]') !== null;
    return 1400 + (typedOn ? PARTS.octave! : 0);
  });
}
const slim = (name: string) => scene(name, (s) => (s.workspace.layout.meter = "slim"));
const full = (name: string) => scene(name, (s) => (s.workspace.layout.meter = "full"));

describe("the input meter's overflow part", () => {
  it("with room for everything there is none, and the parts are in the row as before", () => {
    widths(4000);
    show(slim("arpOn"));
    expect(q('[data-test="meter-overflow"]')).toBeNull();
    for (const part of ["arp", "arp-open", "typed-keys"]) expect(q(`[data-test="${part}"]`)).not.toBeNull();
    for (const part of ["pitch-bend", "modulation"]) expect(q(`.meter:not(.ruler) > [data-test="${part}"]`)).not.toBeNull();
  });

  it("slim (mock LA-Rows1280 2): 「アルペジオ ▾」 takes the room left; 「キーで弾く」 and 「オクターブ」 go into the overflow part, at its right end", () => {
    // Slim: 890 + 140 + 100 + 110 = 1240; with the overflow button 1268; 92 left: the arpeggio (90), not the switch.
    widths(1360);
    show(slim("typedKeys"));
    expect(q('[data-test="arp"]')).not.toBeNull();
    expect(q('[data-test="typed-keys"]')).toBeNull();
    expect(q('.meter:not(.ruler) > [data-part="octave"]')).toBeNull();
    // At the right end: after the target, before only the hidden copy the row measures with.
    const ov = q('[data-test="meter-overflow"]')!;
    expect([ov.previousElementSibling!.getAttribute("data-test"), ov.nextElementSibling!.classList.contains("ruler")]).toEqual(["meter-right", true]);
    openList();
    expect(listRows()).toEqual(["キーで弾く Ctrl K", "オクターブ C3"]);
    const rows = [...q('[data-test="meter-overflow-list"]')!.querySelectorAll<HTMLElement>(".row")];
    expect(rows[0]!.getAttribute("aria-checked")).toBe("true");
    expect(rows[1]!.dataset.test).toBe("menu-reading");
    rows[0]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "typedKeys", on: false }]);
    expect(q('[data-test="meter-overflow-list"]')).toBeNull();
  });

  it("full (mock LA-Rows1280 3): 「キーで弾く」 stays, 「アルペジオ」 and modulation go into it, in row order", () => {
    // Full: 890 + 148 + 100 + 110 = 1248; modulation out and the button in: 1166; 74 left: the switch (70), not the arpeggio.
    widths(1240);
    show(full("arpOn"));
    expect([q('[data-test="typed-keys"]') !== null, q('[data-test="arp"]'), q('.meter:not(.ruler) > [data-test="modulation"]'), q('.meter:not(.ruler) > [data-test="pitch-bend"]') !== null]).toEqual([
      true,
      null,
      null,
      true,
    ]);
    openList();
    expect(listRows()).toEqual(["アルペジオ", "アルペジオの設定", "モジュレーション 000"]);
    const rows = [...q('[data-test="meter-overflow-list"]')!.querySelectorAll<HTMLElement>(".row")];
    expect(rows[0]!.getAttribute("aria-checked")).toBe("true");
    rows[0]!.click();
    const id = app.current.state!.song.keysTarget!;
    expect(app.sent).toEqual([{ type: "setArp", track: id, arp: { ...app.current.state!.song.tracks.find((x) => x.id === id)!.arp, on: false } }]);
  });

  it("a reading row changes while the list is open, as the row's reading would", () => {
    widths(1240);
    show(full("arpOn"));
    openList();
    expect(listRows().at(-1)).toBe("モジュレーション 000");
    app.setTelemetry(app.telemetryWith({ modulation: 64 }));
    flushSync();
    expect(listRows().at(-1)).toBe("モジュレーション 064");
  });

  it("closed, its button is not touched when a reading in it changes", () => {
    widths(1240);
    show(full("arpOn"));
    const b = q('[data-test="meter-overflow"]')!;
    const changes = new MutationObserver(() => {});
    changes.observe(b, { attributes: true, childList: true, characterData: true, subtree: true });
    app.setTelemetry(app.telemetryWith({ modulation: 64 }));
    flushSync();
    app.setTelemetry(app.telemetryWith({ modulation: 90, pitchBend: 300, sustain: 127 }));
    flushSync();
    expect(q('[data-test="meter-overflow"]')).toBe(b);
    expect(changes.takeRecords()).toEqual([]);
    changes.disconnect();
  });

  it("「アルペジオの設定」 opens the arpeggio's window under the overflow button, right edges lined up; Esc closes it, focus back on the button", async () => {
    widths(1240);
    show(full("arpSettings"));
    openList();
    const rows = [...q('[data-test="meter-overflow-list"]')!.querySelectorAll<HTMLElement>(".row")];
    rows[1]!.click();
    flushSync();
    await tick();
    const win = q('[data-test="arp-window"]')!;
    const popup = win.parentElement!;
    expect(popup.parentElement).toBe(document.body);
    // jsdom puts every box at 0: the right edge of the button is 0 from the left.
    expect([popup.style.left, popup.style.right]).toEqual(["", `${window.innerWidth}px`]);
    expect(menuVisible()).toBe(true);
    closeMenu();
    flushSync();
    expect(q('[data-test="arp-window"]')).toBeNull();
    expect(document.activeElement).toBe(q('[data-test="meter-overflow"]'));
  });

  it("「アルペジオの設定」 is disabled with no keys track; 「アルペジオ」 too", () => {
    widths(1240);
    show(full("arpOn"));
    const s = structuredClone(app.current.state!);
    s.song.keysTarget = null;
    app.setState(s);
    flushSync();
    openList();
    const rows = [...q('[data-test="meter-overflow-list"]')!.querySelectorAll<HTMLButtonElement>("button.row")];
    expect(rows.slice(0, 2).map((r) => r.disabled)).toEqual([true, true]);
  });
});

describe("the split meter: one overflow part at the right end of the whole row", () => {
  const SPLIT: Record<string, number> = { left: 500, right: 400, who: 100, keys: 200, target: 80, monitor: 60, fx: 60, tuner: 50, "tuner-switch": 40 };
  function boxes(right: number): void {
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
      return SPLIT[this.dataset.part ?? ""] ?? 0;
    });
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      const part = this.dataset.part;
      return part === "left" ? 600 : part === "right" ? right : 0;
    });
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const part = this instanceof HTMLElement ? (this.dataset.part ?? "") : "";
      const box = !this.closest(".ruler") && (part === "left" || part === "right");
      return new DOMRect(0, 0, box ? (part === "left" ? 600 : right) : (SPLIT[part] ?? 0), 0);
    });
  }

  it("with room, 「効果 ▾」 is in the row and there is no overflow part", () => {
    boxes(600);
    show(scene("r13V2"));
    expect(q('[data-test="monitor-fx-open"]')).not.toBeNull();
    expect(q('[data-test="meter-overflow"]')).toBeNull();
  });

  it("without, 「モニターの効果」 is its row; it opens the effects' window under the overflow button", async () => {
    // The right half without the tuner and 「効果 ▾」: 290. In 330 the tuner's switch takes the room; with the button in,
    // 「モニター オン」 gives way to the tuner and 「効果 ▾」 still has no room.
    boxes(330);
    show(scene("r13V2"));
    expect(q('[data-test="monitor-fx-open"]')).toBeNull();
    const ov = q('[data-test="meter-overflow"]')!;
    expect(ov.parentElement!.dataset.test).toBe("meter-mic-half");
    expect(ov.parentElement!.lastElementChild).toBe(ov);
    openList();
    expect(listRows()).toEqual(["モニターの効果"]);
    q('[data-test="meter-overflow-list"] .row')!.click();
    flushSync();
    await tick();
    const popup = q('[data-test="monitor-fx-window"]')!.parentElement!;
    expect([popup.style.left, popup.style.right]).toEqual(["", `${window.innerWidth}px`]);
    closeMenu();
    flushSync();
    expect(q('[data-test="monitor-fx-window"]')).toBeNull();
  });

  it("「モニターの効果」 is disabled while 「モニター」 is off, with the button's reason", () => {
    boxes(330);
    show(scene("vocalTrack"));
    openList();
    const row = q('[data-test="meter-overflow-list"] button.row') as HTMLButtonElement;
    expect([row.disabled, text(row.querySelector('[data-test="menu-hint"]'))]).toEqual([true, "「モニター」がオンのときに使えます"]);
  });
});

describe("the fit with the overflow part", () => {
  const input: MeterFitInput = { meter: "slim", scale: 100, nameChars: 5, available: 2000, rest: 500, name: 200, pitchBend: 90, modulation: 110, overflow: 30 };

  it("the button is counted once, as soon as a reading goes in", () => {
    // All: 500 + 176 + 90 + 110 = 876.
    expect(meterFit({ ...input, available: 876 }).inOverflow).toEqual(new Set());
    // Modulation out, the button in: 766 + 30 = 796.
    expect(meterFit({ ...input, available: 875 })).toMatchObject({ modulation: false, pitchBend: true, inOverflow: new Set(["modulation"]) });
    expect(meterFit({ ...input, available: 796 })).toMatchObject({ modulation: false, pitchBend: true });
    expect(meterFit({ ...input, available: 795 })).toMatchObject({ pitchBend: false, inOverflow: new Set(["modulation", "pitchBend"]) });
    // The name keeps its 176 (cut with 「…」 when the row is still too narrow).
    expect(meterFit({ ...input, available: 10 }).nameWidth).toBe("size.meter.name.slim");
  });

  it("a part that came after the rules going in makes room for the button first", () => {
    // 876 fits without the arpeggio (100); with it going in, the button's 30 hides modulation.
    const fit = meterFit({ ...input, rest: 600, arp: 100, available: 900 });
    expect(fit).toMatchObject({ arp: false, modulation: false, pitchBend: true, inOverflow: new Set(["modulation", "arp"]) });
  });

  it("with no keyboard there are no readings to move, and no button for them", () => {
    expect(meterFit({ ...input, pitchBend: 0, modulation: 0, available: 600 }).inOverflow).toEqual(new Set());
  });
});
