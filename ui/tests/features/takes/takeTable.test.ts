// The take table (docs/architecture.md 27-33): the words of its cells, the cursor, the pieces a choice makes,
// the box and its keys, and the fake.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, CompPiece, TakeCell, TakeTableView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeTableFollows, fakeTakeOver, reduceTakeTable } from "../../../scenes";
import TakeTableBox from "../../../src/features/takes/TakeTableBox.svelte";
import * as T from "../../../src/features/takes/takeTable";
import { enTexts } from "../../../src/text/en";
import { texts } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const BAR = 4 * 1920;
/** The clip of the scene (bars 5–8) and its takes 1 to 3. */
const CLIP = 90;
const [T1, T2, T3] = [91, 92, 93];
/** Where the rows of the scene are cut. */
const CUTS = [0, BAR - 180, 2 * BAR - 240, 4 * BAR];
const SPAN = { start: 4 * BAR, end: 8 * BAR };
const pieces = (...list: [number, number][]): CompPiece[] => list.map(([from, take]) => ({ from, take }));
const table = (s: AppState): TakeTableView => s.workspace.takeTable!;
const clipOf = (s: AppState) => T.tableClip(table(s), s.song.tracks)!;

const PLAIN: TakeCell = { sung: true, off: null, offMore: 0, late: null, lateMore: 0, clipped: 0, measured: true, best: false };

describe("the words of the table", () => {
  it("the title names the track and the clip", () => {
    const s = scene("r14N1");
    expect(T.tableTitle(table(s), s.song.tracks)).toBe("テイク表 ・ 6 歌 ・ 歌 1");
  });

  it("a cell has a grade and the words of what was found", () => {
    const s = scene("r14N1");
    expect(table(s).rows.map((r) => r.cells.map(T.cellMark))).toEqual([
      ["△ 低い", "◎", "○"],
      ["○", "△ 遅い", "◎"],
      ["◎", "× 割れ", "—"],
    ]);
    expect(table(s).rows.map((r) => r.cells.map(T.cellGrade))).toEqual([
      ["marked", "best", "good"],
      ["good", "marked", "best"],
      ["best", "clipped", "none"],
    ]);
    const all: TakeCell = { ...PLAIN, off: { tick: 0, key: 64, cents: 38 }, offMore: 2, late: { tick: 0, key: 64, ms: 90 }, clipped: 1, best: true };
    expect(T.cellMark(all)).toBe("× 割れ ・ 高い ・ 遅い");
    expect(T.cellDetail(all)).toBe("E4 が 38 セント高い（ほか 2 か所） ・ 入りが 90 ms おそい ・ 音が割れた（1 か所）");
    expect(T.cellDetail(PLAIN)).toBe("");
    // The best take without a guide is not called ◎: nothing of its pitch was measured.
    expect(T.cellMark({ ...PLAIN, measured: false, best: true })).toBe("○");
    // A cell that is not sung has no marks.
    expect(T.cellMark({ ...all, sung: false })).toBe("—");
    expect(T.cellDetail({ ...all, sung: false })).toBe("");
  });

  it("a row is its lyric line, or a numbered phrase", () => {
    const row = table(scene("r14N1")).rows[1]!;
    expect(T.rowLabel(row, 1)).toBe("あしたのそらへ");
    expect(T.rowLabel({ ...row, line: null, text: "" }, 1)).toBe("フレーズ 2");
  });

  it("the line under the title says what is missing", () => {
    const ready = table(scene("r14N1"));
    expect(T.tableNote(ready)).toBeNull();
    expect(T.tableNote({ ...ready, state: "listening" })).toBe("声をしらべています");
    expect(T.tableNote({ ...ready, frozen: true })).toBe("フリーズ中は、聞くことも選ぶこともできません");
    expect(T.tableNote({ ...ready, guide: false })).toBe("お手本がないので、音の割れだけを見ています");
    expect(T.tableNote({ ...ready, lines: false, guide: false })).toBe("ここに歌詞の行がないので、無音で区切っています ・ お手本がないので、音の割れだけを見ています");
  });

  it("English follows key by key", () => {
    for (const key of Object.keys(texts).filter((k) => k.startsWith("takeTable."))) expect(enTexts[key as keyof typeof enTexts]).toBeTruthy();
  });
});

describe("the cursor and the choice", () => {
  it("starts on the take the first row plays and stops at the edges", () => {
    const view = table(scene("r14N1"));
    expect(T.firstCursor(view)).toEqual({ row: 0, column: 1 });
    expect(T.firstCursor({ ...view, rows: view.rows.map((r) => ({ ...r, chosen: null })) })).toEqual({ row: 0, column: 0 });
    const at = { row: 0, column: 1 };
    expect(T.movedCursor(view, at, "ArrowDown")).toEqual({ row: 1, column: 1 });
    expect(T.movedCursor(view, at, "ArrowRight")).toEqual({ row: 0, column: 2 });
    expect(T.movedCursor(view, at, "ArrowLeft")).toEqual({ row: 0, column: 0 });
    expect(T.movedCursor(view, at, "ArrowUp")).toBeNull();
    expect(T.movedCursor(view, { row: 2, column: 2 }, "ArrowDown")).toBeNull();
    expect(T.movedCursor(view, { row: 2, column: 2 }, "ArrowRight")).toBeNull();
    expect(T.movedCursor(view, at, "Enter")).toBeNull();
    // A cursor left outside (takes or rows went) is put inside.
    expect(T.cursorIn(view, { row: 9, column: 9 })).toEqual({ row: 2, column: 2 });
  });

  it("a cell can be heard and chosen when it is sung and the track is not frozen", () => {
    const view = table(scene("r14N1"));
    expect(T.cellAt(view, { row: 1, column: 0 })).toEqual({ row: view.rows[1], take: T1 });
    expect(T.cellAt(view, { row: 2, column: 2 })).toBeNull();
    expect(T.cellAt({ ...view, frozen: true }, { row: 1, column: 0 })).toBeNull();
  });

  it("a choice lays the row's take over what the clip plays", () => {
    const s = scene("r14N1");
    const [clip, view] = [clipOf(s), table(s)];
    expect(clip.comp).toEqual(pieces([0, T2], [CUTS[1]!, T3], [CUTS[2]!, T1]));
    expect(T.chosenPieces(clip, view.rows[0]!, T1)).toEqual(pieces([0, T1], [CUTS[1]!, T3], [CUTS[2]!, T1]));
    // Neighbours of one take become one piece.
    expect(T.chosenPieces(clip, view.rows[1]!, T1)).toEqual(pieces([0, T2], [CUTS[1]!, T1]));
    // The take the row plays already: nothing to send.
    expect(T.chosenPieces(clip, view.rows[1]!, T3)).toBeNull();
  });

  it("「おすすめで埋める」 lays the best take of every row, and is nothing when they play already", () => {
    const s = scene("r14N1");
    expect(T.filledPieces(clipOf(s), table(s))).toBeNull();
    clipOf(s).comp = [];
    expect(clipOf(s).takeId).toBe(T3);
    expect(T.filledPieces(clipOf(s), table(s))).toEqual(pieces([0, T2], [CUTS[1]!, T3], [CUTS[2]!, T1]));
    // A row without a best take keeps what it plays.
    const view = table(s);
    const noBest = { ...view, rows: view.rows.map((r, i) => (i === 1 ? { ...r, cells: r.cells.map((c) => ({ ...c, best: false })) } : r)) };
    clipOf(s).comp = pieces([0, T1], [BAR, T2]);
    expect(T.filledPieces(clipOf(s), noBest)).toEqual(pieces([0, T2], [CUTS[1]!, T1], [BAR, T2], [CUTS[2]!, T1]));
  });
});

describe("the box", () => {
  let host: HTMLElement;
  let view: ReturnType<typeof mount> | null = null;
  const q = (test: string) => document.querySelector<HTMLElement>(`[data-test="${test}"]`)!;
  const all = (test: string) => [...document.querySelectorAll<HTMLElement>(`[data-test="${test}"]`)];
  const text = (el: HTMLElement) => el.textContent!.replace(/\s+/g, " ").trim();
  const hear = (from: number, take: number): Command => ({ type: "hearTakeLine", clip: CLIP, from, take });

  function box(name = "r14N1", change: (s: AppState) => void = () => {}): void {
    const s = scene(name);
    change(s);
    app.setState(s);
    view = mount(TakeTableBox, { target: host });
    flushSync();
  }

  function key(name: string, init: KeyboardEventInit = {}): KeyboardEvent {
    const ev = new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init });
    q("take-table").dispatchEvent(ev);
    flushSync();
    return ev;
  }

  beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    app.reset();
  });
  afterEach(() => {
    if (view) void unmount(view);
    view = null;
    host.remove();
    flushSync();
  });

  it("shows the lines, the takes, the marks, the chosen takes and the cell that is heard", () => {
    box();
    expect(q("take-table-title").textContent).toBe("テイク表 ・ 6 歌 ・ 歌 1");
    expect([...document.querySelectorAll('[role="columnheader"]')].map((h) => h.textContent)).toEqual(["歌詞の行", "テイク 1", "テイク 2", "テイク 3"]);
    expect([...document.querySelectorAll('[role="rowheader"]')].map((h) => h.textContent)).toEqual(["きみのこえがとどくまで", "あしたのそらへ", "ほら いま"]);
    const cells = all("take-cell");
    expect(cells.map(text)).toEqual(["△ 低い", "◎", "○", "○", "△ 遅い", "▶ ◎", "◎", "× 割れ", "—"]);
    expect(cells.map((c) => c.classList.contains("chosen"))).toEqual([false, true, false, false, false, true, true, false, false]);
    // The cursor starts on the take the first row plays; the box has the keys.
    expect(cells.map((c) => c.classList.contains("at")).indexOf(true)).toBe(1);
    expect(document.activeElement).toBe(q("take-table"));
    expect(cells[8]!.getAttribute("aria-disabled")).toBe("true");
    expect(document.querySelector('[data-test="take-table-note"]')).toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("a cell pressed is heard; one that is not sung is not", () => {
    box();
    const cells = all("take-cell");
    cells[3]!.click();
    cells[8]!.click();
    flushSync();
    expect(app.sent).toEqual([hear(CUTS[1]!, T1)]);
    expect(all("take-cell").map((c) => c.classList.contains("at")).indexOf(true)).toBe(8);
  });

  it("the arrow keys move and hear; Enter chooses and goes on to the next row", () => {
    box();
    expect(key("ArrowLeft").defaultPrevented).toBe(true);
    expect(key("ArrowUp").defaultPrevented).toBe(true);
    expect(app.sent).toEqual([hear(0, T1)]);
    expect(key("Enter").defaultPrevented).toBe(true);
    expect(app.sent.slice(1)).toEqual<Command[]>([
      { type: "setComp", clip: CLIP, span: SPAN, pieces: pieces([0, T1], [CUTS[1]!, T3], [CUTS[2]!, T1]) },
      hear(CUTS[1]!, T1),
    ]);
    expect(all("take-cell").map((c) => c.classList.contains("at")).indexOf(true)).toBe(3);
    // Esc and Space are not the box's: the global handler closes the table and plays.
    expect(key("Escape").defaultPrevented).toBe(false);
    expect(key(" ").defaultPrevented).toBe(false);
    expect(key("ArrowDown", { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(app.sent).toHaveLength(3);
  });

  it("Enter on the take a row plays only goes on; on the last row it stays; on a cell not sung it does nothing", () => {
    box();
    key("Enter");
    expect(app.sent).toEqual([hear(CUTS[1]!, T2)]);
    key("ArrowDown");
    app.sent.length = 0;
    // The last row, take 2 (clipped): chosen, and the cursor stays.
    key("Enter");
    expect(app.sent).toEqual<Command[]>([{ type: "setComp", clip: CLIP, span: SPAN, pieces: pieces([0, T2], [CUTS[1]!, T3], [CUTS[2]!, T2]) }]);
    key("ArrowRight");
    app.sent.length = 0;
    key("Enter");
    expect(app.sent).toEqual([]);
  });

  it("a held Enter chooses once; held arrows go on moving", () => {
    box();
    key("Enter");
    const sentAfterOne = app.sent.length;
    expect(key("Enter", { repeat: true }).defaultPrevented).toBe(true);
    expect(app.sent).toHaveLength(sentAfterOne);
    key("ArrowRight", { repeat: true });
    expect(app.sent).toHaveLength(sentAfterOne + 1);
  });

  it("a second Enter before the state of the first choice is here keeps the first choice; once that state is here it builds on the state", async () => {
    box();
    app.replyWith(1);
    key("ArrowLeft");
    key("Enter");
    key("Enter");
    const comps = () => app.sent.filter((c) => c.type === "setComp").map((c) => (c as Extract<Command, { type: "setComp" }>).pieces);
    expect(comps()).toEqual([pieces([0, T1], [CUTS[1]!, T3], [CUTS[2]!, T1]), pieces([0, T1])]);
    // The state of the answers' rev came, and core had taken neither (the clip plays what it did).
    await Promise.resolve();
    await Promise.resolve();
    app.setRev(1);
    flushSync();
    key("ArrowUp");
    key("Enter");
    expect(comps().at(-1)).toEqual(pieces([0, T2], [CUTS[1]!, T1]));
  });

  it("a double click chooses without going on", () => {
    box();
    all("take-cell")[3]!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(app.sent).toEqual<Command[]>([{ type: "setComp", clip: CLIP, span: SPAN, pieces: pieces([0, T2], [CUTS[1]!, T1]) }]);
  });

  it("「おすすめで埋める」 is one setComp, and cannot be pressed when the rows play their best takes", () => {
    box();
    expect(q("take-table-fill").getAttribute("aria-disabled")).toBe("true");
    q("take-table-fill").click();
    expect(app.sent).toEqual([]);
    void unmount(view!);
    box("r14N1", (s) => (clipOf(s).comp = []));
    expect(q("take-table-fill").getAttribute("aria-disabled")).toBe("false");
    q("take-table-fill").click();
    expect(app.sent).toEqual<Command[]>([{ type: "setComp", clip: CLIP, span: SPAN, pieces: pieces([0, T2], [CUTS[1]!, T3], [CUTS[2]!, T1]) }]);
  });

  it("nothing is heard or chosen while recording; 「閉じる」 closes", () => {
    box("r14N1", (s) => {
      s.transport.state = "recording";
      clipOf(s).comp = [];
    });
    all("take-cell")[0]!.click();
    key("ArrowDown");
    key("Enter");
    q("take-table-fill").click();
    expect(app.sent).toEqual([]);
    q("take-table-close").click();
    expect(app.sent).toEqual([{ type: "closeTakeTable" }]);
  });

  it("while the voices are looked for it says so and has no rows; closed, it is not there", () => {
    box("r14N1Listening");
    expect(q("take-table-note").textContent).toBe("声をしらべています");
    expect(all("take-cell")).toEqual([]);
    expect(key("Enter").defaultPrevented).toBe(false);
    void unmount(view!);
    box("compTakes");
    expect(document.querySelector('[data-test="take-table"]')).toBeNull();
  });
});

describe("the fake", () => {
  it("opens the scene's table, marks the cell heard, and closes", () => {
    const s = scene("r14N1");
    const ws = (changes: ReturnType<typeof reduceTakeTable>) => (changes![0]!.value as AppState["workspace"]).takeTable;
    expect(ws(reduceTakeTable(s, { type: "closeTakeTable" }))).toBeNull();
    const opened = ws(reduceTakeTable({ ...s, workspace: { ...s.workspace, takeTable: null } }, { type: "openTakeTable", clip: CLIP }))!;
    expect(opened.rows.map((r) => r.chosen)).toEqual([T2, T3, T1]);
    expect(opened.heard).toBeNull();
    expect(ws(reduceTakeTable(s, { type: "hearTakeLine", clip: CLIP, from: 0, take: T1 }))!.heard).toEqual({ from: 0, take: T1 });
    // A cell that is not sung, a row the table does not have, another clip.
    expect(reduceTakeTable(s, { type: "hearTakeLine", clip: CLIP, from: CUTS[2]!, take: T3 })).toEqual([]);
    expect(reduceTakeTable(s, { type: "hearTakeLine", clip: CLIP, from: BAR, take: T1 })).toEqual([]);
    expect(reduceTakeTable(s, { type: "hearTakeLine", clip: 7, from: 0, take: T1 })).toEqual([]);
    expect(reduceTakeTable(s, { type: "openTakeTable", clip: 7 })).toEqual([]);
    expect(reduceTakeTable(s, { type: "playStop" })).toBeNull();
  });

  it("the take a row plays follows the clip's comp", () => {
    const s = scene("r14N1");
    expect(fakeTableFollows(table(s), s.song)).toBe(table(s));
    clipOf(s).comp = pieces([0, T1], [BAR, T2]);
    expect(fakeTableFollows(table(s), s.song)!.rows.map((r) => r.chosen)).toEqual([T1, null, T2]);
    clipOf(s).comp = [];
    expect(fakeTableFollows(table(s), s.song)!.rows.map((r) => r.chosen)).toEqual([T3, T3, T3]);
    expect(fakeTakeOver(clipOf(s), 100, 100)).toBeNull();
    s.song.tracks.forEach((tr) => (tr.clips = tr.clips.filter((c) => c.id !== CLIP)));
    expect(fakeTableFollows(table(s), s.song)).toBeNull();
  });
});
