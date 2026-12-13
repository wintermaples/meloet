// 「もう一度スキャン」 in the shelf's instrument list: on the line 「プラグイン ・ N」 over the plugin kinds, as the 「あとから入れたもの」
// row has 「SF2 を足す…」 there (the effect list keeps it on that row).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { emptyLibrary, fakeScene } from "../../../scenes";
import RightRail from "../../../src/shell/RightRail.svelte";
import { shelfUi } from "../../../src/features/shelf/shelfUi.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => structuredClone(fakeScene(name)!.state);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  Object.assign(shelfUi, { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "", keys: false, view: "instruments" });
  vi.useRealTimers();
});
function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const click = (sel: string) => {
  q(sel)!.click();
  flushSync();
};
const line = () => q("[data-test='section:plugins']");

describe("「もう一度スキャン」 in the instrument list", () => {
  it("「あとから入れたもの」 keeps 「SF2 を足す…」; the line over the plugin kinds has 「もう一度スキャン」, which rescans", () => {
    show(RightRail, scene("shelfPlugins"));
    expect(text(q("[data-test='section:added']"))).toBe("あとから入れたもの ・ 171 SF2 を足す…");
    expect(text(line())).toBe("プラグイン ・ 34 もう一度スキャン");
    const next = line()!.nextElementSibling;
    expect(text(next)).toBe("▸ シンセ 21");
    click("[data-test='section:plugins'] [data-test=shelf-rescan]");
    expect(app.sent).toEqual([{ type: "rescanPlugins" }]);
  });

  it("there with no plugin too, when something else was added; not in the plain form with nothing added later", () => {
    const s = scene("shelfPlugins");
    s.library = { ...s.library, plugins: [] };
    show(RightRail, s);
    expect(text(line())).toBe("プラグイン ・ 0 もう一度スキャン");
    unmount(mounted!);
    const plain = scene("shelfPlugins");
    plain.library = emptyLibrary();
    show(RightRail, plain);
    expect(line()).toBeNull();
  });

  it("the effect list has it on 「あとから入れたもの」 only", () => {
    show(RightRail, scene("shelfPlugins"));
    click("[data-test=shelf-effects]");
    expect(line()).toBeNull();
    expect(q("[data-test='section:added'] [data-test=shelf-rescan]")).not.toBeNull();
  });

  it("while searching, only when a plugin matches, with the count of matches", () => {
    shelfUi.query = "Surge";
    show(RightRail, scene("shelfPlugins"));
    expect(text(line())).toBe("プラグイン ・ 1 / 34 もう一度スキャン");
    unmount(mounted!);
    shelfUi.query = "FluidR3";
    show(RightRail, scene("shelfPlugins"));
    expect(line()).toBeNull();
  });
});
