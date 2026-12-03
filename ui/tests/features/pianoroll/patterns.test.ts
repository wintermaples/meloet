// 「パターン ▾」 of the piano roll: the rows under six headings, where 「置く」 puts the chosen one, the button
// (「使えない」 off drum rows), the list (▶, Space, Enter, the list staying open, closing stops ▶) and the fake's answers.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, Command, TrackView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { FAKE_PATTERNS } from "../../../scenes/fakeP4";
import { decodeTake } from "../../../src/bridge/take";
import { patternModel, patternName, patternStart, patternUi, placeCommand, stepPattern } from "../../../src/features/pianoroll/patterns";
import Toolbar from "../../../src/features/pianoroll/Toolbar.svelte";
import { closeMenu } from "../../../src/parts/menu/openMenu";
import { TIP_DELAY_MS, tipView } from "../../../src/parts/tip.svelte";
import { useLanguage, t } from "../../../src/text";
import { TempoMap } from "../../../src/time/tempoMap";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const BAR = 4 * 1920;
const scene = (name: string) => fakeScene(name)!.state;

describe("the patterns (tools/patterns/drums.json)", () => {
  it("the fake has Rust's rows, in their order, and every one has a name in both languages", () => {
    // tools/ is outside ui/; the tests run in ui/.
    const node = (globalThis as unknown as { process: { cwd(): string; getBuiltinModule(id: "node:fs"): { readFileSync(p: string, e: "utf8"): string } } })
      .process;
    const read = node.getBuiltinModule("node:fs").readFileSync(`${node.cwd()}/../tools/patterns/drums.json`, "utf8");
    const file = JSON.parse(read) as { patterns: { id: string; group: string; bars: number }[] };
    expect(FAKE_PATTERNS).toEqual(file.patterns.map(({ id, group, bars }) => ({ id, group, bars })));
    expect(FAKE_PATTERNS.length).toBe(49);
    for (const p of FAKE_PATTERNS) expect(patternName(p.id)).not.toContain("pattern.");
    expect(patternName("motown")).toBe("スネアを 4 つ");
    expect(patternName("slowTwelveEight")).toBe("12/8 のスロー");
    expect(patternName("buildUp")).toBe("盛り上げ");
    useLanguage("en");
    try {
      for (const p of FAKE_PATTERNS) expect(patternName(p.id)).not.toContain("pattern.");
      expect(patternName("halfTimeShuffle")).toBe("Half-time shuffle");
    } finally {
      useLanguage("ja");
    }
  });

  it("six headings, all open at first, in their order; a folded heading leaves its rows out of ↑ ↓", () => {
    const all = patternModel(FAKE_PATTERNS, new Set());
    expect(all.entries.filter((e) => e.kind === "heading").map((e) => e.label)).toEqual([
      "基本",
      "ロック ・ ポップ",
      "ダンス",
      "ファンク ・ ヒップホップ",
      "レゲエ ・ ラテン ・ ジャズ",
      "フィルイン",
    ]);
    expect(all.entries.every((e) => e.kind !== "heading" || !e.folded)).toBe(true);
    expect(all.rows.length).toBe(49);
    const folded = patternModel(FAKE_PATTERNS, new Set(["basic", "rockPop", "dance", "funkHipHop", "world"]));
    expect(folded.rows).toEqual(FAKE_PATTERNS.filter((p) => p.group === "fill").map((p) => p.id));
    expect(folded.entries.filter((e) => e.kind === "heading" && e.folded).length).toBe(5);
  });

  it("↑ ↓ go across the headings and stop at the ends; a row not in view gives the first one", () => {
    const { rows } = patternModel(FAKE_PATTERNS, new Set());
    expect(stepPattern(rows, "ballad", 1)).toBe("slowRock");
    expect(stepPattern(rows, "slowRock", -1)).toBe("ballad");
    expect(stepPattern(rows, "eightBeat", -1)).toBe("eightBeat");
    expect(stepPattern(rows, "buildUp", 1)).toBe("buildUp");
    const fills = patternModel(FAKE_PATTERNS, new Set(["basic"])).rows;
    expect(stepPattern(fills, "ballad", 1)).toBe("slowRock");
    expect(stepPattern([], null, 1)).toBeNull();
  });

  it("where 「置く」 starts: the play line's bar inside the clip, else the clip's first whole bar; with no clip, the play line's bar", () => {
    const map = new TempoMap({ tempoBpm: 120, meterNum: 4, meterDen: 4, tempoPoints: [], meterChanges: [] } as never);
    const clip = { start: BAR, end: 5 * BAR };
    expect(patternStart(map, 2 * BAR + 300, clip)).toBe(2 * BAR);
    expect(patternStart(map, 7 * BAR, clip)).toBe(BAR);
    expect(patternStart(map, 0, clip)).toBe(BAR);
    expect(patternStart(map, 0, { start: BAR / 2, end: 4 * BAR })).toBe(BAR);
    expect(patternStart(map, 3 * BAR + 10, null)).toBe(3 * BAR);
    expect(placeCommand(map, 7 * BAR, { ...clip, takeId: 9 }, "funk")).toEqual({ type: "addPattern", take: 9, id: "funk", start: BAR });
    expect(placeCommand(map, 3 * BAR + 10, null, "funk")).toEqual({ type: "addPattern", take: null, id: "funk", start: 3 * BAR });
  });

  it("the status line's words", () => {
    expect(t("msg.patternKeysMissing", { count: 3 })).toBe("3 つの音は、この音源にないキーなので書きませんでした。");
    expect(t("msg.patternNeedsFourFour")).toBe("4/4 のところにだけ置けます");
    useLanguage("en");
    try {
      expect(t("msg.patternKeysMissing", { count: 1 })).toBe("1 note was not written: this instrument does not have its key.");
    } finally {
      useLanguage("ja");
    }
  });
});

describe("「パターン ▾」 in the tool row", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    patternUi.folded = new Set();
    target = document.createElement("div");
    document.body.append(target);
  });
  afterEach(() => {
    closeMenu();
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
    vi.useRealTimers();
  });
  const q = (sel: string) => document.querySelector<HTMLElement>(sel);
  const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
  const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
  const key = (el: Element, k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

  /** `trackAt`: the index of the track whose shown clip is `arrange.pianoRollClip`. */
  async function show(name: string, edit?: (s: AppState) => void): Promise<{ s: AppState; clip: ClipView; track: TrackView }> {
    const s = scene(name);
    edit?.(s);
    const track = s.song.tracks.find((x) => x.clips.some((c) => c.id === s.arrange.pianoRollClip))! as TrackView;
    const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
    const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
    app.setState(s);
    shown.setShown({ clip, track, take });
    mounted = mount(Toolbar as Component, { target });
    flushSync();
    return { s, clip, track };
  }
  function open(): HTMLElement {
    q("[data-test=pr-pattern-open]")!.click();
    flushSync();
    return q("[data-test=pr-patterns]")!;
  }

  it("off drum rows: 「使えない」 with its tip, and it does not open", async () => {
    vi.useFakeTimers();
    await show("pianoRoll");
    const button = q("[data-test=pr-pattern-open]")!;
    expect(text(button)).toBe("パターン ▾");
    expect(button.getAttribute("aria-disabled")).toBe("true");
    button.click();
    flushSync();
    expect(q("[data-test=pr-patterns]")).toBeNull();
    button.dispatchEvent(new PointerEvent("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS + 10);
    expect(tipView.value?.body).toBe("パターンはドラムのトラックで使えます。");
    button.dispatchEvent(new PointerEvent("pointerleave"));
  });

  it("right after 「ほかのトラックも見る ▾」, and usable on a builtin kit, an SF2 kit and a plugin that names its keys", async () => {
    for (const name of ["drumRoll", "drumRollSf2", "drumRollPlugin"]) {
      await show(name);
      const button = q("[data-test=pr-pattern-open]")!;
      expect(button.previousElementSibling?.getAttribute("data-test")).toBe("pr-ghost-menu");
      expect(button.getAttribute("aria-disabled")).toBeNull();
      expect(open()).not.toBeNull();
      closeMenu();
      unmount(mounted!);
      mounted = null;
    }
    await show("drumRollPluginUnnamed");
    expect(q("[data-test=pr-pattern-open]")!.getAttribute("aria-disabled")).toBe("true");
  });

  it("the list: six headings, the rows with their bars, the bottom line; ▶ plays with the shown track and does not choose the row", async () => {
    const { track } = await show("drumRoll");
    const list = open();
    expect(qa("[data-test=pr-pattern-heading]").map(text)).toEqual([
      "▾ 基本",
      "▾ ロック ・ ポップ",
      "▾ ダンス",
      "▾ ファンク ・ ヒップホップ",
      "▾ レゲエ ・ ラテン ・ ジャズ",
      "▾ フィルイン",
    ]);
    const rows = qa("[data-test=pr-patterns] [data-row]");
    expect(rows.length).toBe(49);
    expect(text(rows[2]!)).toBe("16 ビート 1 小節");
    expect(text(q("[data-row=breakbeat]"))).toBe("ブレイクビーツ 2 小節");
    expect(text(q("[data-row=buildUp]"))).toBe("盛り上げ 4 小節");
    expect(text(list.querySelector(".foot"))).toBe("▶ で聞く ・ Enter で置く 置く");
    expect(rows[0]!.getAttribute("aria-selected")).toBe("true");
    const listen = rows[4]!.querySelector<HTMLElement>("[data-test=pr-pattern-listen]")!;
    listen.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    listen.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "playPattern", id: "shuffle", track: track.id });
    expect(rows[0]!.getAttribute("aria-selected")).toBe("true");
    expect(rows[4]!.getAttribute("aria-selected")).toBe("false");
  });

  it("↓ and Enter put the chosen row from the play line's bar; the list stays open with the row chosen; Space plays it", async () => {
    const { clip, track } = await show("drumRoll", (s) => (s.transport.position = 2 * BAR + 500));
    const list = open();
    key(list, "ArrowDown");
    key(list, "ArrowDown");
    flushSync();
    key(list, "Enter");
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "addPattern", take: clip.takeId, id: "sixteenBeat", start: 2 * BAR });
    expect(q("[data-test=pr-patterns]")).not.toBeNull();
    expect(q("[data-row=sixteenBeat]")!.getAttribute("aria-selected")).toBe("true");
    key(list, " ");
    expect(app.sent.at(-1)).toEqual({ type: "playPattern", id: "sixteenBeat", track: track.id });
    q("[data-row=funk]")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    q("[data-test=pr-pattern-place]")!.click();
    expect(app.sent.at(-1)).toEqual({ type: "addPattern", take: clip.takeId, id: "funk", start: 2 * BAR });
  });

  it("with the play line past the clip, from the clip's first bar", async () => {
    const { clip } = await show("drumRoll", (s) => (s.transport.position = 9 * BAR));
    expect(9 * BAR >= clip.end).toBe(true);
    key(open(), "Enter");
    expect(app.sent.at(-1)).toEqual({ type: "addPattern", take: clip.takeId, id: "eightBeat", start: Math.ceil(clip.start / BAR) * BAR });
  });

  it("the row playing shows ■ and its ▶ stops it; Esc stops it as the list closes", async () => {
    await show("patternMenu");
    open();
    const listen = q("[data-row=sixteenBeat] [data-test=pr-pattern-listen]")!;
    expect(listen.classList.contains("playing")).toBe(true);
    listen.click();
    expect(app.sent.at(-1)).toEqual({ type: "stopSample" });
    app.sent.length = 0;
    closeMenu();
    flushSync();
    expect(q("[data-test=pr-patterns]")).toBeNull();
    expect(app.sent).toEqual([{ type: "stopSample" }]);
  });

  it("closing sends nothing while no pattern sounds; a press outside closes it", async () => {
    await show("drumRoll");
    open();
    app.sent.length = 0;
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    flushSync();
    expect(q("[data-test=pr-patterns]")).toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("the roll switching away from drum rows closes the list and stops ▶", async () => {
    const { s } = await show("patternMenu");
    open();
    app.sent.length = 0;
    const next = structuredClone(s);
    const piano = next.song.tracks[0]!;
    const clip = piano.clips[0]!;
    next.arrange.pianoRollClip = clip.id;
    app.setState(next);
    shown.setShown({ clip, track: piano, take: null });
    flushSync();
    expect(q("[data-test=pr-patterns]")).toBeNull();
    expect(q("[data-test=pr-pattern-open]")!.getAttribute("aria-disabled")).toBe("true");
    expect(app.sent).toEqual([{ type: "stopSample" }]);
  });
});

describe("the fake", () => {
  async function opened(state: AppState) {
    const tr = createFakeTransport(state as never);
    await tr.subscribe(
      () => {},
      () => {},
    );
    const now = async () => (await tr.snapshot()).state as AppState;
    return { now, send: (c: Command) => tr.send(c) };
  }

  it("「置く」 writes into the shown clip as one step and moves the play line to the end of what was placed", async () => {
    const s = scene("drumRoll");
    const { now, send } = await opened(s);
    const before = await now();
    const clip = before.song.tracks[2]!.clips.find((c) => c.id === before.arrange.pianoRollClip)!;
    await send({ type: "addPattern", take: clip.takeId, id: "breakbeat", start: 2 * BAR });
    const after = await now();
    expect(after.song.undoCount).toBe(before.song.undoCount + 1);
    expect(after.transport.position).toBe(4 * BAR);
    const placed = after.song.tracks[2]!.clips.find((c) => c.id === clip.id)!;
    expect([placed.start, placed.end]).toEqual([clip.start, clip.end]);
    expect(placed.takeId).not.toBe(clip.takeId);
    expect(after.pianoRoll.take).toBe(placed.takeId);
  });

  it("refused where a bar is not 4/4; ▶ shows the pattern playing until StopSample", async () => {
    const s = scene("drumRoll");
    s.timeline.meterChanges = [{ bar: 2, meterNum: 3, meterDen: 4 }];
    s.transport.canPlay = true;
    const { now, send } = await opened(s);
    const before = await now();
    const clip = before.song.tracks[2]!.clips.find((c) => c.id === before.arrange.pianoRollClip)!;
    await send({ type: "addPattern", take: clip.takeId, id: "eightBeat", start: 2 * BAR });
    expect((await now()).status.message).toEqual({ id: "patternNeedsFourFour" });
    expect((await now()).song.undoCount).toBe(before.song.undoCount);
    await send({ type: "playPattern", id: "shuffle", track: before.song.tracks[2]!.id });
    expect((await now()).pianoRoll.patternSample?.id).toBe("shuffle");
    await send({ type: "stopSample" });
    expect((await now()).pianoRoll.patternSample).toBeNull();
  });
});
