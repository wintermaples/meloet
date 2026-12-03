// In the whole app (the fake): the history band's 「ミックスだけこの時にして聞く」, the mark of the row whose mix is heard,
// and the box that opens and closes with it.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import App from "../../../src/shell/App.svelte";
import { historyUi } from "../../../src/features/history/historyUi.svelte";
import { current } from "../../../src/state/app.svelte";

vi.mock("../../../src/shell/Surface.svelte", () => ({ default: () => {} }));

const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
  flushSync();
};

/** jsdom does not measure sizes. Only the row box gets the height of 8 band rows. */
function giveRowsHeight(px: number): () => void {
  const was = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight")!;
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get(this: HTMLElement) {
      return this.dataset.test === "history-rows" ? px : was.get!.call(this);
    },
  });
  return () => delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
}

const text = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const rowOf = (index: number) => document.querySelector<HTMLElement>(`[data-test=history-list] .row[data-index="${index}"]`);
const box = () => document.querySelector<HTMLElement>("[data-test=mix-listen-box]");

describe("r14M10History: 14 steps, 2 undone, the mix of step 10 heard", () => {
  let app: ReturnType<typeof mount>;
  let restore: () => void;
  beforeAll(async () => {
    restore = giveRowsHeight(192);
    history.replaceState(null, "", "/?scene=r14M10History&scale=100");
    app = mount(App, { target: document.body });
    await settle();
    await settle();
  });
  afterAll(() => {
    unmount(app);
    restore();
    history.replaceState(null, "", "/");
    historyUi.selected = null;
  });

  it("the row of step 10 says its mix is heard, and the box is open", () => {
    expect(text(rowOf(10))).toBe("10 「ループの範囲を変える」・ 5〜9 小節 アレンジ このミックスで聞いています");
    expect(text(box()?.querySelector("[data-test=mix-listen-title]"))).toBe("10 手目のミックスで聞いています");
  });

  it("a lit row (also an undone one) has 「ミックスだけこの時にして聞く」 before 「ここまで戻す」; the current row has neither", async () => {
    rowOf(13)!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    await settle();
    const buttons = [...rowOf(13)!.querySelectorAll("button")].map((b) => b.dataset.test);
    expect(buttons).toEqual(["history-listen-mix", "history-jump"]);
    rowOf(12)!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    await settle();
    expect(rowOf(12)!.querySelector("button")).toBeNull();
  });

  it("pressing it hears that step's mix: the mark and the box follow; 「やめる」 ends it", async () => {
    rowOf(13)!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
    await settle();
    rowOf(13)!.querySelector<HTMLButtonElement>("[data-test=history-listen-mix]")!.click();
    await settle();
    expect(current.state!.workspace.mixListen?.from).toEqual({ kind: "step", index: 13, step: 13 });
    expect(current.state!.history).toMatchObject({ total: 14, current: 12 });
    expect(text(rowOf(10))).not.toContain("このミックスで聞いています");
    expect(text(box()?.querySelector("[data-test=mix-listen-title]"))).toBe("13 手目のミックスで聞いています");
    box()!.querySelector<HTMLButtonElement>("[data-test=mix-listen-end]")!.click();
    await settle();
    expect(box()).toBeNull();
  });
});
