// The overflow part of the transport (spec 3 "Fitting in the smallest window", Transport; mock LA-Rows1280): what goes in and
// when, where it sits, its rows in row order, the reading of 「処理の負荷」 while the list is open, and the master surface's slots.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene, fakeState } from "../../../scenes";
import Transport from "../../../src/features/transport/Transport.svelte";
import { watchSlots, type GlSlot } from "../../../src/gl/slot";
import { closeMenu, menuVisible } from "../../../src/parts/menu/openMenu";
import { metrics } from "../../../src/state/metrics.svelte";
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

// jsdom has no layout. Every box is 10 wide but these; the group of buttons and the position box are as wide as what is in them.
// Gaps read as 0 (the CSS variables are not computed), so the overflow button adds its 28. With them, measure() finds:
// what never leaves 70; 「さっきのを残す」 104; the song name 200 (its ▾ 28); 「処理の負荷」 100; the count-in 100; the
// position labels 44 (with the narrow forms); 「重ねる」 and 「弾き直し」 108. All: 726.
const PART: Record<string, number> = { songName: 200, songStub: 28, load: 100, countIn: 100, countInCounting: 100, spectrum: 72 };
const ALL = 726;
const LABELS = 44;
function widths(row: number): void {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(row);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    const part = this.dataset.part;
    if (this.classList.contains("key") || part?.startsWith("key-") || part?.startsWith("label-") || part?.startsWith("readout-")) return 0;
    if (part === "keepPlayed") return 100;
    if (part === "overdub" || part === "replay") return 50;
    if (part !== undefined) return PART[part] ?? 10;
    if (this.classList.contains("buttons")) {
      const keep = this.querySelector('[data-test="transport-keep-played"]') ? 100 + metrics.px("space.1") : 0;
      const overdub = this.querySelector('[data-test="transport-overdub"]') ? 100 + 2 * metrics.px("space.1") : 0;
      return 10 + keep + overdub;
    }
    if (this.classList.contains("position")) return this.classList.contains("narrow") ? 10 : 10 + LABELS;
    if (this.classList.contains("master") && this.querySelector('[data-test="transport-spectrum"]')) return 10 + 72 + metrics.px("space.1");
    return 10;
  });
}
function show(state: AppState, row: number): void {
  if (mounted) unmount(mounted);
  vi.restoreAllMocks();
  widths(row);
  app.setState(state);
  mounted = mount(Transport, { target });
  flushSync();
}
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const button = () => q<HTMLButtonElement>('[data-test="transport-overflow"]');
const list = () => document.querySelector<HTMLElement>('[data-test="transport-overflow-list"]');
const labels = () => [...list()!.querySelectorAll(".label")].map((e) => e.textContent);
const rowsOf = () => [...list()!.querySelectorAll<HTMLButtonElement>("button")];
const open = () => {
  button()!.click();
  flushSync();
};
const header = () => q("header.transport")!;
/** The boxes of the row (not of the hidden ruler that measures it) that are slots of the master surface. */
const covers = () => [...header().querySelectorAll<HTMLElement>('[data-gl-slot="cover"]')].filter((el) => !el.closest(".ruler"));
const inRow = (sel: string) => [...header().querySelectorAll(sel)].some((el) => !el.closest(".ruler"));
const nothingToKeep = () => structuredClone(fakeScene("nothingToKeep")!.state);
const ready = () => structuredClone(fakeScene("keepPlayedReady")!.state);

describe("what goes into the overflow part, and when", () => {
  it("a part stays in its row while it fits: with room for everything there is no overflow part", () => {
    show(nothingToKeep(), ALL);
    expect(button()).toBeNull();
    expect(inRow('[data-test="transport-keep-played"]')).toBe(true);
    expect(inRow('[data-part="load"]')).toBe(true);
  });

  it("one px short: 「さっきのを残す」 goes first; 「処理の負荷」 stays in the row", () => {
    show(nothingToKeep(), ALL - 1);
    expect(inRow('[data-test="transport-keep-played"]')).toBe(false);
    expect(inRow('[data-part="load"]')).toBe(true);
    open();
    expect(labels()).toEqual(["さっきのを残す"]);
  });

  it("then the song name leaves its ▾, and 「処理の負荷」 goes in as a reading row (the LA-Rows1280 form, the count-in still in the row here)", () => {
    // 「さっきのを残す」 out and the overflow button in (726 − 104 + 28 = 650), the song name to its ▾ (478), 「処理の負荷」 out (378).
    show(nothingToKeep(), 400);
    expect(q('[data-test="transport-song-stub"]')).not.toBeNull();
    expect(inRow('[data-part="load"]')).toBe(false);
    expect(q('[data-test="transport-count-in"]')).not.toBeNull();
    expect(q(".position")!.classList.contains("narrow")).toBe(false);
    app.setTelemetry(app.telemetryWith({ loadPermille: 140 }));
    flushSync();
    open();
    expect(labels()).toEqual(["さっきのを残す", "処理の負荷"]);
    const reading = list()!.querySelector<HTMLElement>('[data-test="menu-reading"]')!;
    expect(reading.textContent?.replace(/\s+/g, " ").trim()).toBe("処理の負荷 14 %");
  });

  it("with no room at all: 「重ねる」 and 「弾き直し」 go in last, and the rows keep the order of the row", () => {
    show(nothingToKeep(), 0);
    expect(inRow('[data-test="transport-overdub"]')).toBe(false);
    expect(inRow('[data-test="transport-replay"]')).toBe(false);
    // 「ループ」 and 「パンチ」 never leave.
    expect(inRow('[data-test="transport-loop"]')).toBe(true);
    expect(inRow('[data-test="transport-punch"]')).toBe(true);
    open();
    expect(labels()).toEqual(["重ねる", "弾き直し", "さっきのを残す", "処理の負荷"]);
  });

  it("the overflow part counts in the room the bars of the master's sound need", () => {
    // Bars on (fakeState): 76 more with their gap. All 726 + 76 = 802 shows them.
    show(fakeState(), ALL + 76);
    expect(q('[data-test="transport-spectrum"]')).not.toBeNull();
    show(fakeState(), ALL + 75);
    expect(q('[data-test="transport-spectrum"]')).toBeNull();
    // One px less: 「さっきのを残す」 goes into the overflow part (650). Without the button's 28 the bars would have room
    // (622 + 76 = 698); with it they do not (726).
    show(fakeState(), ALL - 1);
    expect(button()).not.toBeNull();
    expect(q('[data-test="transport-spectrum"]')).toBeNull();
  });
});

describe("where it sits", () => {
  it("just left of the master's box, which stays at the right edge; after 「参考曲 ▾」 in the order of the row and of Tab", () => {
    show(nothingToKeep(), 400);
    const b = button()!;
    expect(b.nextElementSibling!.classList.contains("master")).toBe(true);
    expect(b.previousElementSibling!.querySelector('[data-test="transport-reference-stub"]')).not.toBeNull();
    // With 「処理の負荷」 still in the row, between them.
    show(nothingToKeep(), 700);
    expect(button()!.previousElementSibling!.getAttribute("data-part")).toBe("load");
  });

  it("is the 28-wide button 「…▾」 named 「入りきらない物」", () => {
    show(nothingToKeep(), 0);
    expect(button()!.textContent).toBe("…▾");
    expect(button()!.getAttribute("aria-label")).toBe("入りきらない物");
  });
});

describe("the rows do what the parts do", () => {
  it("「さっきのを残す」 with Shift R: disabled while there is nothing to keep, and then it sends nothing", () => {
    show(nothingToKeep(), 0);
    open();
    const keep = rowsOf()[2]!;
    expect(keep.querySelector(".key")?.textContent).toBe("Shift R");
    expect(keep.disabled).toBe(true);
    keep.click();
    flushSync();
    expect(app.sent).toEqual([]);
  });

  it("its key is the one set in 「キーの一覧」 when there is one, as the menu bar writes it", () => {
    const s = nothingToKeep();
    s.workspace.shortcuts = [{ id: "menu.keepPlayed", key: "Mod+K" }];
    show(s, 0);
    open();
    expect(rowsOf()[2]!.querySelector(".key")?.textContent).toBe("Ctrl K");
  });

  it("with something played it sends keepPlayed, and the list closes", () => {
    show(ready(), 0);
    open();
    const keep = rowsOf()[2]!;
    expect(keep.disabled).toBe(false);
    keep.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "keepPlayed" }]);
    expect(list()).toBeNull();
  });

  it("「重ねる」 and 「弾き直し」 are on / off rows with a check while on, and send the other way", () => {
    const s = nothingToKeep();
    s.transport.overdub = true;
    show(s, 0);
    open();
    const [overdub, replay] = rowsOf();
    expect([overdub!.getAttribute("aria-checked"), replay!.getAttribute("aria-checked")]).toEqual(["true", "false"]);
    overdub!.click();
    flushSync();
    open();
    rowsOf()[1]!.click();
    flushSync();
    expect(app.sent).toEqual([
      { type: "setOverdub", on: false },
      { type: "setReplay", on: true },
    ]);
  });
});

describe("「処理の負荷」 as a reading row", () => {
  it("changes while the list is open, as the row's value did; the row that has the focus keeps it", async () => {
    show(ready(), 400);
    app.setTelemetry(app.telemetryWith({ loadPermille: 140 }));
    flushSync();
    const b = button()!;
    b.focus();
    b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    const focused = document.activeElement;
    expect(focused?.textContent).toContain("さっきのを残す");
    const value = () => list()!.querySelector('[data-test="menu-reading"] .m-num')!.textContent;
    expect(value()).toBe("14 %");
    app.setTelemetry(app.telemetryWith({ loadPermille: 230 }));
    flushSync();
    expect(value()).toBe("23 %");
    expect(document.activeElement).toBe(focused);
    expect(list()).not.toBeNull();
  });

  it("closed, the overflow button is not touched when the load changes", () => {
    show(nothingToKeep(), 400);
    const b = button()!;
    const changes = new MutationObserver(() => {});
    changes.observe(b, { attributes: true, childList: true, characterData: true, subtree: true });
    for (const loadPermille of [140, 230, 310]) {
      app.setTelemetry(app.telemetryWith({ loadPermille }));
      flushSync();
    }
    expect(button()).toBe(b);
    expect(changes.takeRecords()).toEqual([]);
    changes.disconnect();
  });
});

describe("the master surface (masterMeter) and its slots", () => {
  it("「処理の負荷」 in the overflow part takes its cover slot with it; the master keeps its own; the overflow button has none", () => {
    show(nothingToKeep(), ALL);
    const before = covers();
    expect(before.some((el) => el.dataset.part === "load")).toBe(true);
    show(nothingToKeep(), 400);
    const after = covers();
    expect(after.some((el) => el.dataset.part === "load")).toBe(false);
    expect(after.length).toBe(before.length - 1);
    expect(q(".master")!.dataset.glSlot).toBe("cover");
    expect(button()!.dataset.glSlot).toBeUndefined();
    expect(button()!.closest("[data-gl-region]")?.getAttribute("data-gl-region")).toBe("masterMeter");
    // The list floats in the page (not inside the region), and draws nothing of WebGL.
    open();
    expect(list()!.closest("[data-gl-region]")).toBeNull();
    expect(list()!.querySelector("[data-gl-slot]")).toBeNull();
  });

  it("the position and the time are stamped with the position: with no bars beside the overflow part, the canvas is still shown in each frame they change", () => {
    const slots = new Map<HTMLElement, GlSlot>();
    const stop = watchSlots({
      attach: (node, slot) => slots.set(node, slot),
      update: (node, slot) => slots.set(node, slot),
      detach: (node) => slots.delete(node),
    });
    try {
      const s = nothingToKeep();
      show(s, 400);
      expect(q('[data-test="transport-spectrum"]')).toBeNull();
      const cols = [...q(".position")!.querySelectorAll<HTMLElement>(":scope > .col")];
      expect(cols).toHaveLength(2);
      const stamps = () =>
        cols.map((el) => {
          const slot = slots.get(el);
          return slot?.kind === "cover" ? slot.stamp : undefined;
        });
      const first = stamps();
      expect(first.every((x) => typeof x === "number")).toBe(true);
      // The load alone stamps nothing new.
      app.setTelemetry(app.telemetryWith({ loadPermille: 230 }));
      flushSync();
      expect(stamps()).toEqual(first);
      const moved = structuredClone(s);
      moved.transport.position += 480;
      app.setState(moved);
      flushSync();
      const next = stamps();
      expect([next[0] === first[0], next[1] === first[1]]).toEqual([false, false]);
    } finally {
      stop();
    }
  });

  it("when the row has room again, 「処理の負荷」 is back in it with its cover slot", () => {
    show(nothingToKeep(), 400);
    expect(inRow('[data-part="load"]')).toBe(false);
    show(nothingToKeep(), 700);
    expect(covers().some((el) => el.dataset.part === "load")).toBe(true);
    open();
    expect(labels()).toEqual(["さっきのを残す"]);
  });
});
