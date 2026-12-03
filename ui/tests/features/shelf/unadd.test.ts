// Removing sounds added later. 「（名前）を外す」 on the right-click menu of an added file's heading in the shelf and of the
// rows under it, the dialog Rust puts up when the open song uses the file, its keys, the status line, and the fake's answers.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Change, Command, UnaddAskView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { FLUID } from "../../../scenes/fakeLibrary";
import { reduceUnadd } from "../../../scenes/fakeR14Unadd";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import Shelf from "../../../src/features/shelf/Shelf.svelte";
import { SFZ_HEADING } from "../../../src/features/shelf/shelfList";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { shelfUi } from "../../../src/features/shelf/shelfUi.svelte";
import UnaddDialog from "../../../src/features/shelf/UnaddDialog.svelte";
import { addedFileOfSound, unaddMenu } from "../../../src/features/shelf/unadd";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { dialogInFront } from "../../../src/commands/back";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  contextMenu.open = null;
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const all = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const fluid = { kind: "sf2", file: FLUID } as const;
const menuRows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");
const apply = (s: FakeState, changes: Change[]) => {
  for (const c of changes) (s as unknown as Record<string, unknown>)[c.section] = c.value;
};

describe("「（名前）を外す」", () => {
  it("names the file, sends one intent, and is disabled while Rust says not now", () => {
    const sent: Command[] = [];
    const [row] = unaddMenu(fluid, { notNow: [], ask: null }, (c) => sent.push(c)) as MenuRow[];
    expect(row!.text).toBe("FluidR3_GM.sf2 を外す");
    expect(row!.usable).toBe(true);
    row!.run();
    expect(sent).toEqual([{ type: "removeAddedFile", file: fluid }]);
    const [blocked] = unaddMenu(fluid, { notNow: [fluid], ask: null }, () => {}) as MenuRow[];
    expect(blocked!.usable).toBe(false);
  });

  it("comes from an SF2 preset's sound, and from no other", () => {
    expect(addedFileOfSound({ kind: "sf2", file: FLUID, bank: 0, program: 0 })).toEqual(fluid);
    expect(addedFileOfSound({ kind: "builtin", instrument: "grandPiano" })).toBeNull();
    expect(addedFileOfSound({ kind: "plugin", key: "lv2:x" })).toBeNull();
    expect(addedFileOfSound(null)).toBeNull();
  });

  it("is on the right-click menu of the file's heading and of its rows in the shelf", () => {
    shelfUi.view = "instruments";
    shelfUi.query = "";
    shelfUi.favoritesOnly = false;
    shelfUi.open = { [`f:${FLUID}`]: true, [`ff:guitar:${FLUID}`]: true };
    show(Shelf, scene("unaddAsk"));
    const heading = all('[data-test="shelf-heading"]').find((h) => h.dataset.group === `f:${FLUID}`)!;
    heading.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 6 }));
    expect(menuRows().map((r) => r.text)).toEqual(["FluidR3_GM.sf2 を外す"]);
    contextMenu.open = null;
    const row = all('[data-test="shelf-row"]').find((r) => r.dataset.row?.includes(FLUID));
    expect(row).toBeDefined();
    row!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(menuRows().map((r) => r.text)).toEqual(["FluidR3_GM.sf2 を外す"]);
    menuRows()[0]!.run();
    expect(app.sent).toEqual([{ type: "removeAddedFile", file: fluid }]);
    // A row of a sound that comes with meloet has no such menu.
    contextMenu.open = null;
    const builtin = all('[data-test="shelf-row"]').find((r) => r.dataset.row === "grandPiano");
    builtin?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(contextMenu.open).toBeNull();
  });
});

describe("the dialog when the song uses the file", () => {
  it("names the file and the tracks, and its buttons send intents", () => {
    show(UnaddDialog, scene("unaddAsk"));
    expect(text(q("[data-dialog-head]"))).toBe("音源を外す");
    expect(text(q(".body"))).toContain("FluidR3_GM.sf2 を meloet から外します。");
    expect(text(q('[data-test="unadd-tracks"]'))).toBe("いまの曲の 2 本のトラックが使っています：1 ギター、4 ギター 2");
    const buttons = all(".foot button");
    expect(buttons.map((b) => text(b))).toEqual(["やめる", "外す"]);
    for (const b of buttons) b.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "cancelRemoveAddedFile" }, { type: "confirmRemoveAddedFile", file: fluid }]);
  });

  it("is not there without a question", () => {
    show(UnaddDialog, scene("unaddRemoved"));
    expect(q('[data-test="unadd-ask"]')).toBeNull();
  });

  it("has the keys: Enter is 「外す」, Esc is 「やめる」, one-letter keys do nothing behind it", () => {
    const s = scene("unaddAsk");
    expect(dialogInFront(s)).toBe("unadd");
    const sent: Command[] = [];
    handleKeydown(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", cancelable: true }), depsOf(s, sent));
    handleKeydown(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", cancelable: true }), depsOf(s, sent));
    handleKeydown(new KeyboardEvent("keydown", { key: "s", code: "KeyS", cancelable: true }), depsOf(s, sent));
    expect(sent).toEqual([{ type: "confirmRemoveAddedFile", file: fluid }, { type: "cancelRemoveAddedFile" }]);
  });
});

describe("after removing", () => {
  it("the status line says it, with the tracks that sound as the sine wave", () => {
    show(StatusLine, scene("unaddRemoved"));
    expect(text(q('[data-test="status-left"]') ?? target)).toContain("FluidR3_GM.sf2 を外しました。2 本のトラックはサイン波で鳴らしています。");
    const s = scene("unaddRemoved");
    s.status.message = { id: "addedFileRemoved", name: FLUID, tracks: 0 };
    show(StatusLine, s);
    expect(text(target)).toContain("FluidR3_GM.sf2 を外しました。");
    expect(text(target)).not.toContain("サイン波");
  });

  it("the fake asks, removes on 「外す」 and the tracks stand in; a file no track uses goes at once", () => {
    const s = scene("unaddAsk");
    s.shelf.unadd.ask = null;
    apply(s, reduceUnadd(s, { type: "removeAddedFile", file: fluid })!);
    expect((s.shelf.unadd.ask as UnaddAskView | null)?.tracks).toHaveLength(2);
    expect(s.library.sf2).toHaveLength(1);
    apply(s, reduceUnadd(s, { type: "back" })!);
    expect(s.shelf.unadd.ask).toBeNull();
    apply(s, reduceUnadd(s, { type: "removeAddedFile", file: fluid })!);
    apply(s, reduceUnadd(s, { type: "confirmRemoveAddedFile", file: fluid })!);
    expect(s.library.sf2).toHaveLength(0);
    expect(s.song.tracks.filter((tr) => tr.standIn === "sf2Missing")).toHaveLength(2);
    expect(s.shelf.missing).toEqual([{ kind: "sf2", file: FLUID, tracks: 2 }]);
    expect(s.status.message).toEqual({ id: "addedFileRemoved", name: FLUID, tracks: 2 });

    const free = scene("unaddAsk");
    free.shelf.unadd.ask = null;
    for (const tr of free.song.tracks) tr.sound = { kind: "builtin", instrument: "grandPiano" };
    apply(free, reduceUnadd(free, { type: "removeAddedFile", file: fluid })!);
    expect(free.library.sf2).toHaveLength(0);
    expect(free.shelf.unadd.ask).toBeNull();
    // Not now: nothing.
    const busy = scene("unaddAsk");
    busy.shelf.unadd = { notNow: [fluid], ask: null };
    expect(reduceUnadd(busy, { type: "removeAddedFile", file: fluid })).toEqual([]);
  });
});

describe("SFZ files", () => {
  const kit = { kind: "sfz", file: "Room Kit.sfz" } as const;

  it("an SFZ file's row has 「（ファイル名）を外す」; the heading 「SFZ」 holds many files and has none", () => {
    expect(addedFileOfSound({ kind: "sfz", file: "Room Kit.sfz" })).toEqual(kit);
    const [row] = unaddMenu(kit, { notNow: [], ask: null }, () => {}) as MenuRow[];
    expect(row!.text).toBe("Room Kit.sfz を外す");
    shelfUi.view = "instruments";
    shelfUi.query = "";
    shelfUi.favoritesOnly = false;
    shelfUi.open = { [SFZ_HEADING]: true };
    show(Shelf, scene("r14X6Shelf"));
    const sfzRow = all('[data-test="shelf-row"]').find((r) => r.dataset.row?.includes("Room Kit.sfz"));
    expect(sfzRow).toBeDefined();
    sfzRow!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(menuRows().map((r) => r.text)).toEqual(["Room Kit.sfz を外す"]);
    menuRows()[0]!.run();
    expect(app.sent).toEqual([{ type: "removeAddedFile", file: kit }]);
    contextMenu.open = null;
    const heading = all('[data-test="shelf-heading"]').find((h) => h.dataset.group === SFZ_HEADING);
    heading?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(contextMenu.open).toBeNull();
  });

  it("the dialog names the SFZ file and the track", () => {
    show(UnaddDialog, scene("r14UnaddSfzAsk"));
    expect(text(q(".body"))).toContain("Room Kit.sfz を meloet から外します。");
    expect(text(q('[data-test="unadd-tracks"]'))).toBe("いまの曲の 1 本のトラックが使っています：4 Room Kit");
  });

  it("the fake removes it from the SFZ files, its star too, and the track stands in as an SFZ that is missing", () => {
    const s = scene("r14X6Shelf");
    s.shelf.favoriteSounds = [{ kind: "sfz", file: "Room Kit.sfz" }];
    apply(s, reduceUnadd(s, { type: "removeAddedFile", file: kit })!);
    expect(s.shelf.unadd.ask).toEqual({ file: kit, tracks: [s.song.tracks[3]!.id] });
    // 「外す」 for the SF2 file of the same name would not be this question.
    expect(reduceUnadd(s, { type: "confirmRemoveAddedFile", file: { kind: "sf2", file: "Room Kit.sfz" } })).toEqual([]);
    apply(s, reduceUnadd(s, { type: "confirmRemoveAddedFile", file: kit })!);
    expect(s.library.sfz.map((f) => f.file)).toEqual(["Upright.sfz"]);
    expect(s.library.sf2.length).toBeGreaterThan(0);
    expect(s.library.openedSfz).toBeNull();
    expect(s.shelf.favoriteSounds).toEqual([]);
    expect(s.song.tracks[3]!.standIn).toBe("sfzMissing");
    expect(s.shelf.missing).toEqual([{ kind: "sfz", file: "Room Kit.sfz", tracks: 1 }]);
    expect(s.status.message).toEqual({ id: "addedFileRemoved", name: "Room Kit.sfz", tracks: 1 });
  });
});
