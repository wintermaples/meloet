// Macros made from the history (spec 3). Picking rows, the heading row while picking, the
// menu rows, the palette's rows (which can take a key), the texts and the fake.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, HistoryRow, StatusMessage } from "../../../src/bridge";
import { MACRO_NAME_MAX, MACRO_STEPS_MAX } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeMacro, reduceMacros } from "../../../scenes";
import HistoryHead from "../../../src/features/history/HistoryHead.svelte";
import { endMacroPick, isPicked, macroPick, pickedWith, startMacroPick, stillPicked, toggleMacroRow, type Picked } from "../../../src/state/macroPick.svelte";
import { keepMacroCommand, macroDeleteRows, macroName, macroRunRows, noMacroText } from "../../../src/features/history/macros";
import { stepNameText } from "../../../src/features/history/stepText";
import { topMenus, type ListRow } from "../../../src/shell/menu/menus";
import { paletteOperations } from "../../../src/commands/palette";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import type { KeyDeps } from "../../../src/commands/keydown";
import { keyListGroups } from "../../../src/commands/keyList";
import { keyNames } from "../../../src/shell/menu/menus";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state as FakeState;
const rowsOf = (name: string) => fakeScene(name)!.history;
function depsOf(state: AppState, sent: Command[] = []): KeyDeps {
  return { state: () => state, send: (c) => void sent.push(c), pianoRoll: () => null, playTick: () => 0 };
}
const row = (index: number, noMacro?: HistoryRow["noMacro"]): HistoryRow => ({
  index,
  step: index + 100,
  name: { kind: "moveNotes" },
  what: { kind: "notes", count: 1 },
  place: null,
  ...(noMacro ? { noMacro } : {}),
});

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
  endMacroPick();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

describe("picking rows", () => {
  it("a row is picked and let go; the picked rows stay in the history's order", () => {
    let picked: Picked[] = [];
    picked = pickedWith(picked, row(7));
    picked = pickedWith(picked, row(3));
    picked = pickedWith(picked, row(5));
    expect(picked.map((p) => p.index)).toEqual([3, 5, 7]);
    picked = pickedWith(picked, row(5));
    expect(picked).toEqual([
      { index: 3, step: 103 },
      { index: 7, step: 107 },
    ]);
  });

  it("a pick follows its step, not its row number: a new step in the same row is not picked, and a pick whose step is gone is dropped", () => {
    const picked = pickedWith(pickedWith([], row(10)), row(11));
    // Undo twice and a new step: row 11 now holds another step.
    const now: HistoryRow = { ...row(11), step: 300 };
    expect(isPicked(picked, now)).toBe(false);
    expect(isPicked(picked, row(10))).toBe(true);
    expect(pickedWith(picked, now).map((p) => p.step)).toEqual([110, 111, 300]);
    const rows = new Map([
      [10, row(10)],
      [11, now],
    ]);
    expect(stillPicked(picked, 11, (i) => rows.get(i))).toEqual([{ index: 10, step: 110 }]);
    // Rows not fetched are kept; rows past the end are gone.
    expect(stillPicked(picked, 11, () => undefined)).toBe(picked);
    expect(stillPicked(picked, 10, () => undefined)).toEqual([{ index: 10, step: 110 }]);
  });

  it("a row that cannot be part of a macro is not picked, and says why", () => {
    expect(pickedWith([], row(4, "noRecord"))).toEqual([]);
    expect(pickedWith([], row(4, "onlyHere"))).toEqual([]);
    expect(noMacroText(row(4, "noRecord"))).toBe("型にできません（画面の操作ではない手）");
    expect(noMacroText(row(4, "onlyHere"))).toBe("型にできません（この曲の場所や物への手）");
    expect(noMacroText(row(4))).toBeNull();
  });

  it("no more rows than a macro holds", () => {
    let picked: Picked[] = [];
    for (let i = 1; i <= MACRO_STEPS_MAX + 3; i++) picked = pickedWith(picked, row(i));
    expect(picked).toHaveLength(MACRO_STEPS_MAX);
    // A picked one can still be let go.
    expect(pickedWith(picked, row(1))).toHaveLength(MACRO_STEPS_MAX - 1);
  });

  it("the name is trimmed and cut as Rust keeps it; 「残す」 sends the steps' numbers and the name", () => {
    expect(macroName("  重ねる  ")).toBe("重ねる");
    expect(macroName(" \t ")).toBeNull();
    expect([...macroName("あ".repeat(MACRO_NAME_MAX + 4))!].length).toBe(MACRO_NAME_MAX);
    const picked = pickedWith(pickedWith([], row(7)), row(3));
    expect(keepMacroCommand(picked, " 重ねる ")).toEqual({ type: "keepMacro", steps: [103, 107], name: "重ねる" });
    expect(keepMacroCommand(picked, "  ")).toBeNull();
    expect(keepMacroCommand([], "重ねる")).toBeNull();
  });

  it("starting and ending let go of what was picked and typed", () => {
    startMacroPick();
    toggleMacroRow(row(2));
    toggleMacroRow(null);
    macroPick.name = "a";
    expect(macroPick.picked).toHaveLength(1);
    expect(endMacroPick()).toBe(true);
    expect([macroPick.on, macroPick.picked.length, macroPick.name]).toEqual([false, 0, ""]);
    expect(endMacroPick()).toBe(false);
  });
});

describe("the heading row of the history band", () => {
  it("「型にする」 turns it into the picker's row; with rows and a name, 「残す」 or Enter sends keepMacro and ends", () => {
    show(HistoryHead, scene("r14F5"));
    expect(text(q("[data-test=history-make-macro]"))).toBe("型にする");
    q("[data-test=history-make-macro]")!.click();
    flushSync();
    expect(q("[data-test=history-head]")).toBeNull();
    expect(text(q("[data-test=history-macro-pick]"))).toBe("型にする手をえらんでください（0 個）");
    const keep = q("[data-test=history-macro-keep]")!;
    expect(keep.getAttribute("aria-disabled")).toBe("true");
    keep.click();
    expect(app.sent).toEqual([]);
    toggleMacroRow(row(13));
    toggleMacroRow(row(14));
    flushSync();
    expect(text(q("[data-test=history-macro-pick]"))).toBe("型にする手をえらんでください（2 個）");
    expect(keep.getAttribute("aria-disabled")).toBe("true");
    const field = q("[data-test=history-macro-name]") as HTMLInputElement;
    expect(field.placeholder).toBe("型の名前");
    field.value = "寄せて下げる";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(keep.getAttribute("aria-disabled")).toBe("false");
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "keepMacro", steps: [113, 114], name: "寄せて下げる" }]);
    expect(macroPick.on).toBe(false);
    expect(q("[data-test=history-head]")).not.toBeNull();
  });

  it("「やめる」 and Esc in the field end the picking and send nothing", () => {
    show(HistoryHead, scene("r14F5"));
    q("[data-test=history-make-macro]")!.click();
    flushSync();
    q("[data-test=history-macro-cancel]")!.click();
    flushSync();
    expect(macroPick.on).toBe(false);
    q("[data-test=history-make-macro]")!.click();
    flushSync();
    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    q("[data-test=history-macro-name]")!.dispatchEvent(esc);
    flushSync();
    expect(macroPick.on).toBe(false);
    expect(esc.defaultPrevented).toBe(true);
    expect(app.sent).toEqual([]);
  });

  it("with no steps there is nothing to make a macro of", () => {
    show(HistoryHead, scene("historyEmpty"));
    const make = q("[data-test=history-make-macro]")!;
    expect(make.getAttribute("aria-disabled")).toBe("true");
    make.click();
    expect(macroPick.on).toBe(false);
  });
});

describe("menu rows and operations", () => {
  const editRows = (state: AppState, sent: Command[] = []) =>
    topMenus(state, depsOf(state, sent), "other")[1]!.entries.filter((e): e is ListRow => e.kind === "row");

  it("「型を行う ▸」 lists the macros and sends runMacro; not while recording", () => {
    const state = scene("r14F5");
    const sent: Command[] = [];
    const run = macroRunRows(state, false, (c) => void sent.push(c)) as ListRow[];
    expect(run.map((r) => [r.label, r.usable])).toEqual([
      ["上に重ねて弱く", true],
      ["歌の下ごしらえ", true],
    ]);
    run[1]!.run!();
    expect(sent).toEqual([{ type: "runMacro", name: "歌の下ごしらえ" }]);
    expect((macroRunRows(state, true, () => {}) as ListRow[]).every((r) => !r.usable)).toBe(true);
    const menu = editRows(state).find((r) => r.id === "menu.macros")!;
    expect(menu.label).toBe("型を行う");
    expect(menu.sub).toHaveLength(2);
  });

  it("「型を消す ▸」 sends deleteMacro; with none kept both lists say 「まだありません」", () => {
    const state = scene("r14F5");
    const sent: Command[] = [];
    (macroDeleteRows(state, (c) => void sent.push(c)) as ListRow[])[0]!.run!();
    expect(sent).toEqual([{ type: "deleteMacro", name: "上に重ねて弱く" }]);
    const none = scene("historyList");
    for (const list of [macroRunRows(none, false, () => {}), macroDeleteRows(none, () => {})]) {
      expect(list).toEqual([{ kind: "row", label: "まだありません", usable: false }]);
    }
  });

  it("「履歴から型にする…」 turns the picking on, and opens the history band when it is closed", () => {
    const open = scene("r14F5");
    const sent: Command[] = [];
    editRows(open, sent).find((r) => r.id === "menu.makeMacro")!.run!();
    expect(macroPick.on).toBe(true);
    expect(sent).toEqual([]);
    endMacroPick();
    const closed = scene("r14F5");
    closed.workspace.layout.lower = [];
    editRows(closed, sent).find((r) => r.id === "menu.makeMacro")!.run!();
    expect(sent).toEqual([{ type: "toggleBand", band: "history" }]);
    expect(macroPick.on).toBe(true);
    const empty = scene("historyEmpty");
    expect(editRows(empty).find((r) => r.id === "menu.makeMacro")!.usable).toBe(false);
  });

  it("each macro is an operation of the palette by its name, found by it, and can take a key", () => {
    const state = scene("r14F5");
    const sent: Command[] = [];
    const ops = paletteOperations(state, depsOf(state, sent), "other");
    const op = ops.find((o) => o.id === "macro:上に重ねて弱く")!;
    expect(op).toMatchObject({ label: "型「上に重ねて弱く」を行う", where: "型", usable: true });
    expect(op.key).toBeUndefined();
    expect(op.names.some((n) => n.startsWith("上に重ねて"))).toBe(true);
    op.run();
    expect(sent).toEqual([{ type: "runMacro", name: "上に重ねて弱く" }]);
    // The rows of the child lists are not operations by their place.
    expect(ops.some((o) => o.id.startsWith("menu.macros/") || o.id.startsWith("menu.deleteMacro/"))).toBe(false);
    const groups = keyListGroups(keyNames("other"), "", { ops, shortcuts: [], platform: "other" });
    const others = groups.find((g) => g.group === "others")!;
    expect(others.rows.some((r) => r.op?.id === "macro:歌の下ごしらえ")).toBe(true);
  });
});

describe("texts", () => {
  it("the row of a run names the macro", () => {
    expect(stepNameText({ kind: "runMacro", name: "上に重ねて弱く", count: 2 })).toBe("型「上に重ねて弱く」を行う（2 個）");
    expect(rowsOf("r14F5")[11]!.name.kind).toBe("runMacro");
  });

  it.each<[StatusMessage, string]>([
    [{ id: "macroKept", name: "重ねる", steps: 2 }, "2 個の手を、型「重ねる」として残しました"],
    [{ id: "macroNotKept", reason: null }, "型にできませんでした。えらんだ手が、もう履歴にありません"],
    [{ id: "macroNotKept", reason: "noRecord" }, "型にできませんでした。画面の操作ではない手が入っています"],
    [{ id: "macroNotKept", reason: "onlyHere" }, "型にできませんでした。この曲の場所や物への手が入っています"],
    [{ id: "macroNameTaken", name: "重ねる" }, "「重ねる」という型は、もうあります。別の名前にしてください"],
    [{ id: "macroRan", name: "重ねる", steps: 2, done: 2 }, "型「重ねる」を行いました（2 個）"],
    [{ id: "macroRan", name: "重ねる", steps: 3, done: 1 }, "型「重ねる」を行いました。3 個のうち 2 個は、何も変えませんでした"],
    [{ id: "macroDidNothing", name: "重ねる", steps: 2 }, "型「重ねる」は、何も変えませんでした"],
    [{ id: "macroNeeds", name: "重ねる", on: "notes" }, "型「重ねる」を行うには、ノートをえらんでください"],
    [{ id: "macroNeeds", name: "写す", on: "clips" }, "型「写す」を行うには、クリップをえらんでください"],
    [{ id: "macroNeeds", name: "歌", on: "track" }, "型「歌」を行うには、トラックをえらんでください"],
    [{ id: "macroStopped", name: "歌", at: 3, steps: 4 }, "型「歌」の 3 個目ができなかったので、何もしませんでした"],
  ])("the status line: %o", (message, said) => {
    const s = scene("historyList");
    s.status.message = message;
    show(StatusLine, s);
    expect(text(q(".status"))).toContain(said);
  });
});

describe("the fake", () => {
  it("keeps, refuses a taken name, runs and deletes", () => {
    const s = scene("historyList");
    expect(reduceMacros(s, { type: "undo" })).toBeNull();
    const kept = reduceMacros(s, { type: "keepMacro", steps: [13, 14, 13], name: " 寄せる " })!;
    expect(kept).toEqual([
      { section: "library", value: { ...s.library, macros: { list: [{ name: "寄せる", steps: 2, needs: [] }] } } },
      { section: "status", value: { message: { id: "macroKept", name: "寄せる", steps: 2 } } },
    ]);
    fakeMacro(s, "寄せる", 2, ["notes"]);
    expect(reduceMacros(s, { type: "keepMacro", steps: [13], name: "寄せる" })).toEqual([
      { section: "status", value: { message: { id: "macroNameTaken", name: "寄せる" } } },
    ]);
    expect(reduceMacros(s, { type: "keepMacro", steps: [], name: "空" })).toEqual([{ section: "status", value: { message: { id: "macroNotKept", reason: null } } }]);
    expect(reduceMacros(s, { type: "keepMacro", steps: [13], name: "  " })).toEqual([]);
    expect(reduceMacros(s, { type: "runMacro", name: "寄せる" })).toEqual([
      { section: "status", value: { message: { id: "macroRan", name: "寄せる", steps: 2, done: 2 } } },
    ]);
    expect(reduceMacros(s, { type: "runMacro", name: "ない" })).toEqual([]);
    const gone = reduceMacros(s, { type: "deleteMacro", name: "寄せる" })!;
    expect(gone).toEqual([{ section: "library", value: { ...s.library, macros: { list: [] } } }]);
  });
});
