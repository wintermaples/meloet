// The head of the mixer band (spec 3 "Fitting in the smallest window", Head of the mixer band; mock LA-Mix720):
// 「残したミックス ▾」, then 「ミュートのセット ▾」 go into the overflow part; the unit stays; the sentence is cut with its tip.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../src/bridge";
import { fakeScene } from "../../scenes";
import LowerBand from "../../src/shell/LowerBand.svelte";
import { closeContextMenu, listEntries } from "../../src/parts/menu/contextMenuState.svelte";
import { closeMenu } from "../../src/parts/menu/openMenu";
import { TIP_DELAY_MS, hideTip, tipView } from "../../src/parts/tipState.svelte";
import { muteSetEntries, mixSnapshotEntries } from "../../src/features/mixer";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state);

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
  closeMenu();
  closeContextMenu();
  hideTip();
  flushSync();
  vi.restoreAllMocks();
});

// jsdom has no layout: the head is `head` wide, and each part as wide as in the app at 100 % (rounded).
const PARTS: Record<string, number> = { flow: 600, muteSets: 130, mixSnapshots: 110, fold: 80, unit: 110 };
function widths(head: number): void {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    if (this.dataset.part) return PARTS[this.dataset.part] ?? 0;
    if (this.dataset.test === "band-fold") return PARTS.fold!;
    if (this.dataset.test === "mixer-unit") return PARTS.unit!;
    return 0;
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    if (this.classList.contains("head")) return head;
    if (this.dataset.test === "mixer-flow") return Math.max(0, head - 400);
    return 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.dataset.test === "mixer-flow" ? PARTS.flow! : 0;
  });
}
function show(state: AppState): void {
  app.setState(state);
  mounted = mount(LowerBand, { target, props: { band: "mixer", height: 516 } });
  flushSync();
}
const q = (test: string) => target.querySelector<HTMLElement>(`[data-test="${test}"]`);

describe("the head of the mixer band", () => {
  it("at 1920 both buttons are in the row, and there is no overflow part", () => {
    widths(1920);
    show(scene("mixerMuteSets"));
    expect(q("mute-sets-button")).not.toBeNull();
    expect(q("mix-snapshots-button")).not.toBeNull();
    expect(q("mixer-overflow")).toBeNull();
    expect(q("mixer-unit")).not.toBeNull();
  });

  it("at 936 (the params panel open at 1280) both are in the overflow part, right of the unit, in row order", () => {
    widths(936);
    show(scene("mixerMuteSets"));
    expect(q("mute-sets-button")).toBeNull();
    expect(q("mix-snapshots-button")).toBeNull();
    const unit = q("mixer-unit")!;
    const ov = q("mixer-overflow")!;
    expect(ov).not.toBeNull();
    expect(unit.nextElementSibling).toBe(ov);
    ov.click();
    flushSync();
    const list = document.querySelector<HTMLElement>('[data-test="mixer-overflow-list"]')!;
    const rows = [...list.querySelectorAll<HTMLButtonElement>("button")];
    expect(rows.map((r) => r.querySelector(".label")?.textContent)).toEqual(["ミュートのセット", "残したミックス"]);
    expect(rows.every((r) => r.getAttribute("aria-haspopup") === "menu" && !r.disabled)).toBe(true);
  });

  it("a row's ▸ list is the list its ▾ opens (the same rows as the menu bar's)", () => {
    widths(936);
    const state = scene("mixerMuteSets");
    show(state);
    q("mixer-overflow")!.click();
    flushSync();
    const list = document.querySelector<HTMLElement>('[data-test="mixer-overflow-list"]')!;
    // A list's own rows (not those of a ▸ list inside it).
    const own = (menu: Element) => [...menu.querySelectorAll<HTMLElement>(".row")].filter((r) => r.closest('[role="menu"]') === menu);
    const sub = () => {
      const menu = document.querySelector('[data-test="mixer-overflow-list-sub"]');
      return menu ? own(menu).map((r) => r.querySelector(".label")?.textContent) : [];
    };
    const expected = (entries: ReturnType<typeof listEntries>) => entries.flatMap((e) => (e.kind === "row" ? [e.label] : []));
    own(list)[0]!.click();
    flushSync();
    expect(sub()).toEqual(expected(listEntries(muteSetEntries(state, () => {}, null))));
    own(list)[1]!.click();
    flushSync();
    expect(sub()).toEqual(expected(listEntries(mixSnapshotEntries(state, () => {}, null))));
    expect(sub().length).toBeGreaterThan(0);
  });

  it("with a little less room only 「残したミックス ▾」 leaves", () => {
    // jsdom reads no gaps or padding from the CSS variables. Everything: 80 + 600 + 110 + 130 + 110 = 1030;
    // 「残したミックス ▾」 out and the overflow button (28) in: 948.
    widths(1000);
    show(scene("mixerMuteSets"));
    expect(q("mute-sets-button")).not.toBeNull();
    expect(q("mix-snapshots-button")).toBeNull();
    q("mixer-overflow")!.click();
    flushSync();
    const list = document.querySelector<HTMLElement>('[data-test="mixer-overflow-list"]')!;
    expect([...list.querySelectorAll(".label")].map((e) => e.textContent)).toEqual(["残したミックス"]);
  });

  it("the sentence is cut with 「…」 and shows its whole text when cut; it stays in its place", () => {
    widths(936);
    show(scene("mixerMuteSets"));
    const flow = q("mixer-flow")!;
    expect(flow.previousElementSibling).toBe(q("band-fold"));
    vi.useFakeTimers();
    flow.dispatchEvent(new PointerEvent("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value).toMatchObject({ term: null, body: "音は上から下へ流れます: 音源 → インサート → センド → パン → フェーダー → マスター" });
    vi.useRealTimers();
  });

  it("the sentence has no tip while it is whole", () => {
    widths(1920);
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(0);
    show(scene("mixerMuteSets"));
    vi.useFakeTimers();
    q("mixer-flow")!.dispatchEvent(new PointerEvent("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value).toBeNull();
    vi.useRealTimers();
  });
});
