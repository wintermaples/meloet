// Mounts the piano roll band and checks the toolbar (text, take tags, tools, − ＋, grid list, triplets, scale lock), folding the left and right panels,
// the shelf and the params panel in the place of 「選んだノート」, and the CC tags.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Band } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import LowerBand from "../../../src/shell/LowerBand.svelte";
import { ccLanes, prPanels } from "../../../src/features/pianoroll/band.svelte";
import { prView } from "../../../src/state/view.svelte";
import * as app from "../../support/fake-app.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import { take } from "../../support/pianoroll-fixture";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  takeNotes: (id: number) =>
    Promise.resolve(
      take([[0, TPQ, 60]], id, {
        controlTicks: Uint32Array.from([0, TPQ / 48, TPQ / 24]),
        controlKinds: Uint8Array.from([0, 0, 1]),
        controlNumbers: Uint8Array.from([64, 64, 0]),
        controlValues: Int16Array.from([127, 0, 300]),
      }),
    ),
}));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  prPanels.list = true;
  prPanels.inspector = true;
  prView.tool = "select";
  prView.quarterPx = 40;
  ccLanes.open = [];
  ccLanes.other = null;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  vi.restoreAllMocks();
  target.remove();
  document.querySelectorAll("[data-test=pr-grid-menu]").forEach((n) => n.parentElement?.remove());
});

function show(state: AppState): void {
  app.setState(state);
  mounted = mount(LowerBand, { target, props: { band: "pianoRoll", height: 640 } });
  flushSync();
}
const scene = () => fakeScene("pianoRoll")!.state;
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const settle = async () => {
  for (let i = 0; i < 3; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
};

describe("toolbar", () => {
  it("right of the title, only the track name (user), also with notes selected", () => {
    show(scene());
    expect(text(q("[data-test=pr-info]"))).toBe("ピアノ");
    expect(q("[data-test=pr-info]")!.children).toHaveLength(0);
    expect(q("[data-test=pr-take]")).toBeNull();
  });

  it("with 2 or more takes, a switch tag. ◂ ▸ is StepTake", () => {
    const s = scene();
    s.song.tracks[0]!.clips[0] = { ...s.song.tracks[0]!.clips[0]!, take: 2, takes: 3 };
    show(s);
    expect(text(q("[data-test=pr-take]"))).toBe("◂ テイク 2 / 3 ▸ T");
    q("[data-test=pr-take] button")!.click();
    expect(app.sent).toEqual([{ type: "stepTake", delta: -1 }]);
  });

  it("◂ ▸ switch the take of the shown clip: when the arrange chose another clip or none, the shown one is chosen first", () => {
    const s = scene();
    const clip = s.song.tracks[0]!.clips[0]!;
    s.song.tracks[0]!.clips[0] = { ...clip, take: 2, takes: 3 };
    s.arrange = { ...s.arrange, selectedClip: null };
    show(s);
    const [, next] = [...target.querySelectorAll<HTMLButtonElement>("[data-test=pr-take] button")];
    next!.click();
    expect(app.sent).toEqual([
      { type: "selectClip", clip: clip.id },
      { type: "stepTake", delta: 1 },
    ]);
  });

  it("◂ ▸ cannot be used while counting in or recording, as the menu's 「次のテイク」「前のテイク」", () => {
    const s = scene();
    s.song.tracks[0]!.clips[0] = { ...s.song.tracks[0]!.clips[0]!, take: 2, takes: 3 };
    s.transport = { ...s.transport, state: "countIn" };
    show(s);
    const buttons = [...target.querySelectorAll<HTMLButtonElement>("[data-test=pr-take] button")];
    expect(buttons.map((b) => b.disabled)).toEqual([true, true]);
  });

  it("the tool (select, draw, erase) is a screen-only state", () => {
    show(scene());
    q("[data-test=pr-tool-draw]")!.click();
    flushSync();
    expect(prView.tool).toBe("draw");
    expect(q("[data-test=pr-tool-draw]")!.classList.contains("on")).toBe(true);
    expect(app.sent).toEqual([]);
  });

  it("− ＋ zooms one step sideways", () => {
    show(scene());
    q("[data-test=pr-zoom-in]")!.click();
    expect(prView.quarterPx).toBe(57);
    q("[data-test=pr-zoom-out]")!.click();
    q("[data-test=pr-zoom-out]")!.click();
    expect(prView.quarterPx).toBe(28);
  });

  it("grid list (「1 小節」, 1/2, 1/4, 1/8, 1/16, 1/32), triplets, scale lock", () => {
    show(scene());
    expect(text(q("[data-test=pr-grid]"))).toBe("グリッド 1/16");
    q("[data-test=pr-grid]")!.click();
    flushSync();
    const menu = document.querySelector("[data-test=pr-grid-menu]")!;
    const rows = [...menu.querySelectorAll("button")];
    expect(rows.map((b) => text(b))).toEqual(["1 小節", "1/2", "1/4", "1/8", "1/16", "1/32"]);
    expect(rows[4]!.getAttribute("aria-checked")).toBe("true");
    rows[3]!.click();
    flushSync();
    expect(document.querySelector("[data-test=pr-grid-menu]")).toBeNull();
    q("[data-test=pr-triplet]")!.click();
    q("[data-test=pr-scale-lock]")!.click();
    expect(text(q("[data-test=pr-scale-lock]"))).toBe("スケール固定 C メジャー");
    expect(app.sent).toEqual([
      { type: "setGrid", division: 8, triplet: false },
      { type: "setGrid", division: 16, triplet: true },
      { type: "setMusicalScale", root: 0, mode: "major", lock: false, highlight: true },
    ]);
  });
});

describe("where there is no clip (the scene pianoRollEmpty, spec 3 and 6)", () => {
  it("the toolbar has the name of the track of 「弾くと鳴る先」 (user). Two hint sentences at the top left of the note area (「2」is Mono)", async () => {
    show(fakeScene("pianoRollEmpty")!.state);
    await settle();
    expect(text(q("[data-test=pr-info]"))).toBe("ピアノ");
    const hint = q("[data-test=pr-empty-hint]")!;
    expect(hint.closest(".area")).not.toBeNull();
    expect([...hint.children].map(text)).toEqual([
      "ここにはクリップがありません。",
      "書く道具（2）で押すと、そこから 4 小節のクリップを作って書きます。鍵盤で弾いて録っても作られます。",
    ]);
    expect(text(hint.querySelector(".m-num"))).toBe("2");
  });

  it("when the draw tool makes a clip, the hint goes and the toolbar still shows the track name", async () => {
    const s = fakeScene("pianoRollEmpty")!.state;
    show(s);
    await settle();
    expect(q("[data-test=pr-empty-hint]")).not.toBeNull();
    const made = fakeScene("pianoRoll")!.state;
    app.setState({ ...s, song: { ...s.song, tracks: made.song.tracks }, arrange: made.arrange });
    await settle();
    expect(q("[data-test=pr-empty-hint]")).toBeNull();
    expect(text(q("[data-test=pr-info]"))).toBe("ピアノ");
  });

  it("no hint when there is a clip", async () => {
    show(scene());
    await settle();
    expect(q("[data-test=pr-empty-hint]")).toBeNull();
  });
});

describe("left and right panels and CC tags", () => {
  it("one heading per panel (「▾ ノートの一覧 23」, 「▾ 選んだノート 3」). Pressing folds it to a vertical heading; pressing again opens it", () => {
    show(scene());
    expect(text(q("[data-test=pr-list-fold]"))).toBe("▾ ノートの一覧 23");
    expect(text(q("[data-test=pr-inspector-fold]"))).toBe("▾ 選んだノート 3");
    const band = q("[data-band=pianoRoll]")!;
    expect(band.textContent!.split("選んだノート").length - 1).toBe(1);
    expect(band.textContent!.split("ノートの一覧").length - 1).toBe(1);
    q("[data-test=pr-list-fold]")!.click();
    q("[data-test=pr-inspector-fold]")!.click();
    flushSync();
    expect(text(q("[data-test=pr-list-open]"))).toBe("▸ ノートの一覧 23");
    expect(text(q("[data-test=pr-inspector-open]"))).toBe("▸ 選んだノート 3");
    q("[data-test=pr-list-open]")!.click();
    flushSync();
    expect(q("[data-testid=pr-note-list]")).not.toBeNull();
    expect(prPanels).toEqual({ list: true, inspector: false });
  });

  it("without a right panel, the heading of a folded 「選んだノート」 only opens it (no intent)", () => {
    prPanels.inspector = false;
    show(scene());
    q("[data-test=pr-inspector-open]")!.click();
    flushSync();
    expect(q("[data-test=pr-inspector-fold]")).not.toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("CC tags show real counts and can be pressed (jsdom has no layout, so every tab fits with its count)", async () => {
    show(scene());
    await settle();
    const tags = [...target.querySelectorAll<HTMLElement>(".cc-row button")];
    // 「そのほかの CC」 has nothing to offer in this take.
    expect(tags.map((b) => b.getAttribute("aria-disabled"))).toEqual([null, null, null, "true"]);
    expect(tags.map((b) => text(b))[0]).toMatch(/^▸ ?サステイン ?CC 64 ・ 踏む 1$/);
    expect(tags.map((b) => text(b))[1]).toMatch(/^▸ ?ピッチベンド ?点 1$/);
  });

  it("pressing a tag opens the band with ▾, pressing again folds it. Open bands are remembered (in opening order)", async () => {
    show(scene());
    await settle();
    q("[data-test=pr-cc-pitchBend]")!.click();
    q("[data-test=pr-cc-sustain]")!.click();
    flushSync();
    expect(ccLanes.open).toEqual(["pitchBend", "sustain"]);
    expect(text(q("[data-test=pr-cc-sustain]"))).toMatch(/^▾ ?サステイン/);
    // The band order is the same as the tags (sustain, pitch bend).
    expect([...target.querySelectorAll("[data-test^=pr-lane-]:not([data-test^=pr-lane-fold])")].map((l) => l.getAttribute("data-test"))).toEqual([
      "pr-lane-sustain",
      "pr-lane-pitchBend",
    ]);
    expect(text(q("[data-test=pr-lane-fold-pitchBend]"))).toBe("▾ ピッチベンド");
    q("[data-test=pr-cc-sustain]")!.click();
    flushSync();
    expect(ccLanes.open).toEqual(["pitchBend"]);
    expect(q("[data-test=pr-lane-sustain]")).toBeNull();
  });
});

describe("the right panel in the place of 「選んだノート」 (spec 3 “Right panel in the piano roll”)", () => {
  /** The scene with these right panels open, the last one in front. */
  const withPanels = (...open: Band[]) => {
    const s = scene();
    s.workspace.layout = { ...s.workspace.layout, rightOpen: open, rightFront: open.at(-1) ?? null };
    return s;
  };

  it("while a right panel is open it is in front: 「選んだノート」 is its 24 heading and its content is not there", () => {
    show(withPanels("shelf"));
    expect(text(q("[data-test=pr-inspector-open]"))).toBe("▸ 選んだノート 3");
    expect(q("[data-test=pr-inspector-fold]")).toBeNull();
    expect(q("[data-test=inspector-position]")).toBeNull();
    expect(prPanels.inspector).toBe(true);
    // The note list stays.
    expect(q("[data-test=pr-list-fold]")).not.toBeNull();
  });

  it("pressing the heading sends one foldRightPanels and brings 「選んだノート」 to the front; P or U brings the panel back", () => {
    show(withPanels("shelf", "params"));
    q("[data-test=pr-inspector-open]")!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "foldRightPanels" }]);
    app.setState(withPanels());
    flushSync();
    expect(text(q("[data-test=pr-inspector-fold]"))).toBe("▾ 選んだノート 3");
    expect(q("[data-test=inspector-position]")).not.toBeNull();
    app.setState(withPanels("params"));
    flushSync();
    expect(q("[data-test=pr-inspector-fold]")).toBeNull();
    expect(q("[data-test=pr-inspector-open]")).not.toBeNull();
    expect(app.sent).toEqual([{ type: "foldRightPanels" }]);
  });

  it("folded by its own ▾, the heading in front of a panel still folds the panel and opens 「選んだノート」", () => {
    prPanels.inspector = false;
    show(withPanels("params"));
    q("[data-test=pr-inspector-open]")!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "foldRightPanels" }]);
    expect(prPanels.inspector).toBe(true);
    app.setState(withPanels());
    flushSync();
    expect(q("[data-test=pr-inspector-fold]")).not.toBeNull();
  });

  it("selecting notes does not change which is in front", () => {
    const s = withPanels("shelf");
    show(s);
    app.setState({ ...s, pianoRoll: { ...s.pianoRoll, selectedNotes: [{ start: 0, end: 1 }] } });
    flushSync();
    expect(text(q("[data-test=pr-inspector-open]"))).toBe("▸ 選んだノート 1");
    expect(q("[data-test=pr-inspector-fold]")).toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("the heading's count is in the accent color while notes are chosen, gray with none (mocks LA-*; user)", () => {
    const s = withPanels("shelf");
    show(s);
    const count = () => q("[data-test=pr-inspector-count]")!;
    expect(count().classList.contains("accent")).toBe(true);
    expect(count().classList.contains("m-lbl")).toBe(false);
    app.setState({ ...s, pianoRoll: { ...s.pianoRoll, selectedNotes: [] } });
    flushSync();
    expect(text(count())).toBe("0");
    expect(count().classList.contains("accent")).toBe(false);
    expect(count().classList.contains("m-lbl")).toBe(true);
  });

  it("the 4 bars (640) are counted without the right panel: at 1280 with the panel open, both side panels start open", () => {
    prPanels.list = null;
    prPanels.inspector = null;
    // The band at 1280 with the panel open: 1280 − rail 24 − panel 320 = 936; with 「選んだノート」 in front the notes get
    // 936 + 320 − keys 104 − list 216 − 240 = 696.
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(936);
    const s = withPanels("params");
    expect(s.workspace.layout.rightWidth).toBe(320);
    show(s);
    expect(prPanels).toEqual({ list: true, inspector: true });
    unmount(mounted!);
    mounted = null;
    // The same band with no panel open has 376 for the notes: both start folded, as before.
    prPanels.list = null;
    prPanels.inspector = null;
    show(withPanels());
    expect(prPanels).toEqual({ list: false, inspector: false });
  });
});
