// The overflow part (spec 3 "Fitting in the smallest window"): the 「…▾」 button, its list, keys, ▸ lists, reading rows, Esc.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Overflow from "../../src/parts/Overflow.svelte";
import type { ListEntry } from "../../src/parts/menu/list";
import { closeMenu, menuVisible } from "../../src/parts/menu/openMenu";
import { TIP_DELAY_MS, hideTip, tipView } from "../../src/parts/tipState.svelte";

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  closeMenu();
  hideTip();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const ran: string[] = [];
function rows(): ListEntry[] {
  ran.length = 0;
  return [
    { kind: "row", label: "一", usable: true, run: () => ran.push("一") },
    { kind: "reading", label: "処理の負荷", value: "9 %" },
    { kind: "row", label: "二", usable: false, run: () => ran.push("二") },
    {
      kind: "row",
      label: "三",
      usable: true,
      sub: [
        { kind: "row", label: "三の一", usable: true, run: () => ran.push("三の一") },
        { kind: "row", label: "三の二", usable: true, run: () => ran.push("三の二") },
      ],
    },
  ];
}
function show(entries: ListEntry[], onopen?: (at: { x: number; y: number }) => void): HTMLButtonElement | null {
  mounted = mount(Overflow, { target, props: { rows: entries, onopen, test: "ov" } });
  flushSync();
  return target.querySelector<HTMLButtonElement>('[data-test="ov"]');
}
const list = () => document.querySelector<HTMLElement>('[data-test="ov-list"]');
const sub = () => document.querySelector<HTMLElement>('[data-test="ov-list-sub"]');
const key = (el: Element, k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
const settle = async () => {
  flushSync();
  await Promise.resolve();
  await Promise.resolve();
  flushSync();
};

describe("the overflow part", () => {
  it("draws nothing with no rows", () => {
    expect(show([])).toBeNull();
    expect(target.children.length).toBe(0);
  });

  it("is a 「…▾」 button named 「入りきらない物」, with that tip", () => {
    vi.useFakeTimers();
    const b = show(rows())!;
    expect(b.textContent).toBe("…▾");
    expect(b.getAttribute("aria-label")).toBe("入りきらない物");
    expect(b.getAttribute("aria-haspopup")).toBe("menu");
    expect(b.getAttribute("aria-expanded")).toBe("false");
    b.dispatchEvent(new PointerEvent("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value).toMatchObject({ term: null, body: "入りきらない物" });
  });

  it("a press opens the list under it, its right edge under the button's right edge", () => {
    let at: { x: number; y: number } | null = null;
    const again = show(rows(), (p) => (at = p))!;
    vi.spyOn(again, "getBoundingClientRect").mockReturnValue(new DOMRect(900, 160, 28, 24));
    again.click();
    flushSync();
    expect(list()).not.toBeNull();
    expect(again.getAttribute("aria-expanded")).toBe("true");
    expect(again.classList.contains("open")).toBe(true);
    expect(menuVisible()).toBe(true);
    const popup = list()!.parentElement!;
    expect(popup.style.right).toBe(`${window.innerWidth - 928}px`);
    expect(popup.style.top).toBe("184px");
    expect(at).toEqual({ x: 900, y: 184 });
    // A second press closes it.
    again.click();
    flushSync();
    expect(list()).toBeNull();
  });

  it("rows in the order given; a reading row shows its name and value and is not a button", () => {
    show(rows())!.click();
    flushSync();
    const l = list()!;
    expect([...l.querySelectorAll(".label")].map((e) => e.textContent)).toEqual(["一", "処理の負荷", "二", "三"]);
    const reading = l.querySelector<HTMLElement>('[data-test="menu-reading"]')!;
    expect(reading.tagName).toBe("DIV");
    expect(reading.textContent?.replace(/\s+/g, " ").trim()).toBe("処理の負荷 9 %");
    expect(reading.querySelector(".m-num")?.textContent).toBe("9 %");
  });

  it("Enter opens with the first usable row focused; ↑ ↓ skip the reading and disabled rows", async () => {
    const b = show(rows())!;
    b.focus();
    key(b, "Enter");
    await settle();
    const buttons = () => [...list()!.querySelectorAll<HTMLButtonElement>("button")];
    expect(document.activeElement).toBe(buttons()[0]);
    key(document.activeElement!, "ArrowDown");
    expect(document.activeElement?.textContent).toContain("三");
    key(document.activeElement!, "ArrowUp");
    expect(document.activeElement?.textContent).toContain("一");
  });

  it("Space and ↓ open it too", async () => {
    for (const k of [" ", "ArrowDown"]) {
      const b = show(rows())!;
      key(b, k);
      await settle();
      expect(list()).not.toBeNull();
      closeMenu();
      flushSync();
      unmount(mounted!);
      mounted = null;
    }
  });

  it("→ opens a ▸ row's list, ← closes it; Enter on a row closes everything, then runs it, focus back on the button", async () => {
    const b = show(rows())!;
    b.focus();
    key(b, "Enter");
    await settle();
    key(document.activeElement!, "ArrowDown");
    key(document.activeElement!, "ArrowRight");
    await settle();
    expect(sub()).not.toBeNull();
    expect(document.activeElement?.textContent).toContain("三の一");
    key(document.activeElement!, "ArrowLeft");
    flushSync();
    expect(sub()).toBeNull();
    key(document.activeElement!, "ArrowRight");
    await settle();
    key(document.activeElement!, "ArrowDown");
    key(document.activeElement!, "Enter");
    flushSync();
    expect(ran).toEqual(["三の二"]);
    expect(list()).toBeNull();
    expect(menuVisible()).toBe(false);
    expect(document.activeElement).toBe(b);
  });

  it("Esc (the menus' turn) closes it and gives the focus back to the button", async () => {
    const b = show(rows())!;
    b.focus();
    key(b, "Enter");
    await settle();
    expect(list()!.contains(document.activeElement)).toBe(true);
    closeMenu();
    flushSync();
    expect(list()).toBeNull();
    expect(document.activeElement).toBe(b);
  });

  it("a press outside closes it", () => {
    show(rows())!.click();
    flushSync();
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    expect(list()).toBeNull();
  });
});
