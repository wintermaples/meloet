// The clash map: the cells of the strip, where a press lands, what a cell says and its menu, the head, the row of the track
// menu, the rows of the arrange with the strip, and the fake.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClashView, Command } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeClash, reduceClash } from "../../../scenes";
import { CLASH_ABSENT, CLASH_BANDS, CLASH_NOBODY } from "../../../src/bridge/types";
import * as C from "../../../src/features/arrange/clash";
import ClashHead from "../../../src/features/arrange/ClashHead.svelte";
import ClashStrip from "../../../src/features/arrange/ClashStrip.svelte";
import { arrangeRows } from "../../../src/geom/lanes";
import { closeContextMenu, contextMenu, type MenuEntry, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import { t } from "../../../src/text";
import { enTexts } from "../../../src/text/en";
import { TempoMap } from "../../../src/time/tempoMap";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const shape = (entries: readonly MenuEntry[]): string[] =>
  entries.map((e) => (e.kind === "separator" ? "---" : `${e.text ?? t(e.label)}${e.checked ? " ✓" : ""}${e.sub ? " ▸" : ""}${e.usable ? "" : " (off)"}`));
const BAR = 4 * 1920;

/** Two bars of a map of track 1 against tracks 2 and 3. */
function map(more: Partial<ClashView> = {}): ClashView {
  const N = CLASH_NOBODY;
  const A = CLASH_ABSENT;
  return {
    track: 1,
    state: { kind: "ready" },
    edges: [0, BAR, 2 * BAR],
    // Bar 1: low 10, low-mid 45, mid 80, high absent. Bar 2: absent, 0, 30, 60.
    amounts: [10, 45, 80, A, A, 0, 30, 60],
    firsts: [N, 0, 1, N, N, N, 0, 1],
    seconds: [N, N, 0, N, N, N, N, N],
    partners: [
      { track: 2, amounts: [5, 30, 60, A], hz: [63.1, 251.2, 1000, 3981.1], duck: [false, false, false, false] },
      { track: 3, amounts: [0, 0, 50, 60], hz: [63.1, 501.2, 1995.3, 7943.3], duck: [false, false, true, true] },
    ],
    leftOut: 0,
    stale: false,
    ...more,
  };
}

const tracks = () => {
  const s = scene("r14M12");
  return [1, 2, 3].map((id, i) => ({ ...s.song.tracks[i]!, id, name: ["歌", "ベース", "ドラム"][i]! }));
};
const tempo = () => new TempoMap(scene("r14M12").timeline);
const view = { pxPerTick: 100 / BAR, scrollX: 0, width: 400 };
const dims: C.StripDims = { h: 24, hair: 1 };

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
  closeContextMenu();
  flushSync();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState, props: Record<string, unknown>): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}

describe("the cells of the strip", () => {
  it("are nothing where the track does not sound, then gray, yellow and red by how much is hidden", () => {
    expect([CLASH_ABSENT, 0, 29, 30, 59, 60, 100].map(C.lookOf)).toEqual([null, "clear", "clear", "some", "some", "strong", "strong"]);
    expect(C.LOOK_COLOR).toEqual({ clear: "color.gray.5", some: "color.meter.hot", strong: "color.meter.clip" });
  });

  it("are a bar wide, a quarter of the strip high, the high band on top, with a hair between wide bars", () => {
    const rects = C.clashRects(view, dims, map());
    expect(rects).toEqual([
      { x: 0, y: 18, w: 99, h: 6, color: "color.gray.5" },
      { x: 0, y: 12, w: 99, h: 6, color: "color.meter.hot" },
      { x: 0, y: 6, w: 99, h: 6, color: "color.meter.clip" },
      { x: 100, y: 12, w: 99, h: 6, color: "color.gray.5" },
      { x: 100, y: 6, w: 99, h: 6, color: "color.meter.hot" },
      { x: 100, y: 0, w: 99, h: 6, color: "color.meter.clip" },
    ]);
    // Narrow bars keep no gap; bars out of view are left out.
    const narrow = C.clashRects({ pxPerTick: 4 / BAR, scrollX: 0, width: 400 }, dims, map());
    expect(narrow.every((r) => r.w === 4)).toBe(true);
    expect(C.clashRects({ ...view, scrollX: 150 }, dims, map()).every((r) => r.x === -50)).toBe(true);
    expect(C.clashRects(view, dims, map({ edges: [], amounts: [] }))).toEqual([]);
  });

  it("are found under the pointer", () => {
    expect(C.hitAt(view, dims, map(), 50, 1)).toEqual({ slice: 0, band: 3 });
    expect(C.hitAt(view, dims, map(), 150, 23)).toEqual({ slice: 1, band: 0 });
    expect(C.hitAt(view, dims, map(), 199.9, 13)).toEqual({ slice: 1, band: 1 });
    expect(C.hitAt(view, dims, map(), 200, 13)).toBeNull();
    expect(C.hitAt(view, dims, map(), 50, 24)).toBeNull();
    expect(C.hitAt({ ...view, scrollX: 100 }, dims, map(), 50, 13)).toEqual({ slice: 1, band: 1 });
  });
});

describe("what a cell says, and its menu", () => {
  it("names the bars, the band, how much is hidden and by whom", () => {
    expect(C.bandText(1)).toBe("中低（178 Hz〜708 Hz）");
    expect(C.bandText(0)).toBe("低（〜178 Hz）");
    expect(C.bandText(3)).toBe("高（2.8 kHz〜）");
    const say = (slice: number, band: number) => C.cellText(map(), tempo(), tracks(), { slice, band });
    expect(say(0, 1)).toBe("1 小節 ・ 中低（178 Hz〜708 Hz） ・ 45 % が隠れています ・ おもに ベース");
    expect(say(0, 2)).toBe("1 小節 ・ 中（708 Hz〜2.8 kHz） ・ 80 % が隠れています ・ おもに ドラム と ベース");
    expect(say(0, 3)).toBe("1 小節 ・ 高（2.8 kHz〜） ・ このトラックは鳴っていません");
    expect(say(1, 1)).toBe("2 小節 ・ 中低（178 Hz〜708 Hz） ・ 0 % が隠れています");
    const long = map({ edges: [0, 2 * BAR, 4 * BAR] });
    expect(C.barsText(long, tempo(), 1)).toBe("3〜4 小節");
  });

  it("offers the fixes of the track that hides the most; the duck first where that track mostly sounds alone", () => {
    const sent: Command[] = [];
    const menu = C.cellMenu(map(), tempo(), tracks(), { slice: 0, band: 1 }, true, (c) => sent.push(c));
    expect(shape(menu)).toEqual([
      "1 小節 ・ 中低（178 Hz〜708 Hz） ・ 45 % が隠れています ・ おもに ベース (off)",
      "---",
      "ベース の EQ で 251 Hz を下げる",
      "ベース をこの音でへこませる（サイドチェイン）",
    ]);
    (menu[2] as MenuRow).run();
    (menu[3] as MenuRow).run();
    expect(sent).toEqual([
      { type: "fixClash", partner: 2, band: 1, fix: "cut" },
      { type: "fixClash", partner: 2, band: 1, fix: "duck" },
    ]);
    const high = C.cellMenu(map(), tempo(), tracks(), { slice: 1, band: 3 }, true, () => {});
    expect(shape(high).slice(2)).toEqual(["ドラム をこの音でへこませる（サイドチェイン）", "ドラム の EQ で 7.9 kHz を下げる"]);
  });

  it("puts each of two tracks under its name, and says when no track hides it; recording, nothing can be pressed", () => {
    const two = C.cellMenu(map(), tempo(), tracks(), { slice: 0, band: 2 }, true, () => {});
    expect(shape(two).slice(2)).toEqual(["ドラム ▸", "ベース ▸"]);
    expect(shape((two[2] as MenuRow).sub!)).toEqual(["ドラム をこの音でへこませる（サイドチェイン）", "ドラム の EQ で 2.0 kHz を下げる"]);
    const none = C.cellMenu(map(), tempo(), tracks(), { slice: 1, band: 1 }, true, () => {});
    expect(shape(none).slice(1)).toEqual(["---", "隠しているトラックはありません (off)"]);
    const busy = C.cellMenu(map(), tempo(), tracks(), { slice: 0, band: 1 }, false, () => {});
    expect((busy as MenuRow[]).filter((r) => r.kind === "row").every((r) => !r.usable)).toBe(true);
  });
});

describe("the head of the strip", () => {
  it("says how the measuring goes", () => {
    expect(C.headText(map({ state: { kind: "measuring", percent: 40 } }))).toBe("はかっています 40 %");
    expect(C.headText(map())).toBe("2 本とくらべました");
    expect(C.headText(map({ leftOut: 3 }))).toBe("ほかの 3 本はくらべていません");
    expect(C.headText(map({ stale: true, leftOut: 3 }))).toBe("曲が変わりました");
    expect(C.headText(map({ state: { kind: "nothing" } }))).toBe("いっしょに鳴るトラックがありません");
    expect(C.headText(map({ state: { kind: "failed" } }))).toBe("はかれませんでした");
  });

  it("closes the map, and measures it again once the song changed or it failed", () => {
    const s = scene("r14M12");
    show(ClashHead, s, { clash: s.clash, busy: false });
    expect(target.querySelector("[data-test=clash-said]")!.textContent).toBe(C.headText(s.clash!));
    expect(target.querySelector("[data-test=clash-again]")).toBeNull();
    (target.querySelector("[data-test=clash-close]") as HTMLButtonElement).click();
    const stale = scene("r14M12Stale");
    show(ClashHead, stale, { clash: stale.clash, busy: false });
    expect(target.querySelector("[data-test=clash-said]")).toBeNull();
    (target.querySelector("[data-test=clash-again]") as HTMLButtonElement).click();
    expect(app.sent).toEqual([{ type: "closeClash" }, { type: "showClash", track: stale.clash!.track }]);
    show(ClashHead, s, { clash: { ...s.clash!, state: { kind: "failed" } }, busy: true });
    expect(target.querySelector("[data-test=clash-said]")!.textContent).toBe("はかれませんでした");
    const again = target.querySelector("[data-test=clash-again]") as HTMLButtonElement;
    expect(again.disabled).toBe(false);
    expect(again.getAttribute("aria-disabled")).toBe("true");
    again.click();
    expect(app.sent).toHaveLength(2);
    const measuring = scene("r14M12Measuring");
    show(ClashHead, measuring, { clash: measuring.clash, busy: false });
    expect(target.querySelector("[data-test=clash-said]")!.textContent).toBe("はかっています 40 %");
    expect(target.querySelector("[data-test=clash-again]")).toBeNull();
  });
});

describe("the strip", () => {
  it("opens the menu of the pressed cell", () => {
    const s = scene("r14M12");
    const clash = map();
    show(ClashStrip, s, { clash, tracks: tracks(), view, map: tempo(), busy: false });
    const strip = target.querySelector("[data-test=clash-strip]") as HTMLElement;
    strip.getBoundingClientRect = () => ({ left: 0, top: 0, right: 400, bottom: 24, width: 400, height: 24, x: 0, y: 0, toJSON: () => ({}) });
    strip.dispatchEvent(new MouseEvent("click", { clientX: 50, clientY: 13, button: 0, bubbles: true }));
    flushSync();
    expect(contextMenu.open).not.toBeNull();
    expect(shape(contextMenu.open!.entries)[0]).toContain("45 % が隠れています");
    closeContextMenu();
    // Nothing is pressed while it is measured.
    show(ClashStrip, s, { clash: map({ state: { kind: "measuring", percent: 3 } }), tracks: tracks(), view, map: tempo(), busy: false });
    const again = target.querySelector("[data-test=clash-strip]") as HTMLElement;
    again.dispatchEvent(new MouseEvent("click", { clientX: 50, clientY: 13, button: 0, bubbles: true }));
    expect(contextMenu.open).toBeNull();
  });
});

describe("the track menu and the rows of the arrange", () => {
  it("has 「ぶつかり地図を見る」, checked for the track whose map is shown", () => {
    const s = scene("r14M12");
    const rowOf = (index: number, state: FakeState) =>
      trackContextMenu(state, state.song.tracks[index]!, false, () => {}, (l) => l).find((e): e is MenuRow => e.kind === "row" && e.label === "menu.showClash")!;
    const bass = rowOf(1, s);
    expect(bass.checked).toBe(true);
    const piano = rowOf(0, s);
    expect(piano.checked).toBe(false);
    const sent: Command[] = [];
    C.clashMenuRow(s.clash, s.song.tracks[0]!, false, (c) => sent.push(c)).run();
    C.clashMenuRow(s.clash, s.song.tracks[1]!, false, (c) => sent.push(c)).run();
    expect(sent).toEqual([{ type: "showClash", track: s.song.tracks[0]!.id }, { type: "closeClash" }]);
    expect(C.clashMenuRow(s.clash, s.song.tracks[0]!, true, () => {}).usable).toBe(false);
    expect(C.clashMenuRow(s.clash, s.song.tracks[1]!, true, () => {}).usable).toBe(true);
  });

  it("puts the strip right under its track's row, above the band 「いいとこ取り」", () => {
    const s = scene("r14M12");
    const d = { trackH: 64, laneH: 48, rowH: 24 };
    const plain = arrangeRows(s.song.tracks, [], d);
    const rows = arrangeRows(s.song.tracks, [], d, null, { track: s.song.tracks[1]!.id, height: 100 }, [], { track: s.song.tracks[1]!.id, height: 24 });
    expect(plain.stripTop).toBeNull();
    expect(rows.stripTop).toBe(2 * 64);
    expect(rows.bandTop).toBe(2 * 64 + 24);
    expect(rows.tops.slice(2)).toEqual(plain.tops.slice(2).map((y) => y + 24 + 100));
    expect(rows.height).toBe(plain.height + 124);
  });
});

describe("the fake", () => {
  it("draws a map of the bass in the band of six tracks, and answers the commands", () => {
    const s = scene("r14M12");
    const clash = s.clash!;
    expect(clash.state).toEqual({ kind: "ready" });
    expect(clash.edges.length).toBe(13);
    expect(clash.amounts.length).toBe(12 * CLASH_BANDS);
    expect(clash.firsts.length).toBe(clash.amounts.length);
    expect(clash.partners.length).toBeGreaterThan(0);
    expect(clash.amounts.some((a) => a >= 60 && a !== CLASH_ABSENT)).toBe(true);
    expect(reduceClash(s, { type: "closeClash" })).toEqual([{ section: "clash", value: null }]);
    expect(reduceClash(s, { type: "showClash", track: clash.track })).toEqual([{ section: "clash", value: fakeClash(s, clash.track) }]);
    const fixed = reduceClash(s, { type: "fixClash", partner: clash.partners[0]!.track, band: 1, fix: "cut" })!;
    expect(fixed[0]!.section).toBe("status");
    expect(reduceClash(s, { type: "undo" })).toBeNull();
    expect(scene("r14M12Stale").clash!.stale).toBe(true);
  });

  it("has the English of every word", () => {
    for (const key of Object.keys(enTexts).filter((k) => k.startsWith("clash.") || k.startsWith("msg.clash"))) {
      expect(enTexts[key as keyof typeof enTexts]).toBeTruthy();
    }
    expect(enTexts["menu.showClash"]).toBe("Show the clash map");
  });
});
