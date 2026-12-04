// The dialog in front takes the keys (commands/back.ts): the parts behind it (output chooser, shelf) wait, and plain Enter and
// Esc go to that dialog. A key a part already took (defaultPrevented) is not used again.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeScene, fakeState } from "../../scenes";
import { about, closeAbout, openAbout } from "../../src/state/about.svelte";
import { closeKeyList, keyList, openKeyList } from "../../src/features/help/keyList.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../src/shell/menu/menus";
import { shelfUi } from "../../src/features/shelf/shelfUi.svelte";
import { handleKeydown, runKeyAction, type KeyDeps } from "../../src/commands/keydown";
import { DIALOGS, dialogInFront, openDialogs } from "../../src/commands/back";
import { closePalette, palette } from "../../src/state/palette.svelte";
import { FAKE_MIDI_ASK } from "../../scenes";

const scene = (name: string) => fakeScene(name)!.state;
const row = (entries: ListEntry[], label: string) => entries.find((e): e is ListRow => e.kind === "row" && e.label === label)!;

describe("keys while a dialog is in front", () => {
  let state: AppState;
  let sent: Command[];
  let deps: KeyDeps;
  const press = (key: string, init: KeyboardEventInit = {}) => {
    const ev = new KeyboardEvent("keydown", { key, cancelable: true, ...init });
    handleKeydown(ev, deps);
    return ev;
  };

  beforeEach(() => {
    state = fakeState();
    sent = [];
    deps = { state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" } };
  });
  afterEach(() => {
    shelfUi.keys = false;
    closeAbout();
    closeKeyList();
  });

  it("with the output chooser behind the sound settings, ↓ and Enter belong to the settings", () => {
    state.workspace = { ...state.workspace, chooser: { highlighted: null }, settings: { draftOutput: null, advancedOpen: false } };
    press("ArrowDown");
    press("Enter");
    expect(sent).toEqual([{ type: "settingsApply" }]);
  });

  it("with the output chooser behind a song dialog, Enter answers the dialog", () => {
    state.workspace = { ...state.workspace, chooser: { highlighted: null }, songDialog: { id: 1, kind: "unsaved", title: "はじめての曲", previous: false } };
    press("Enter");
    expect(sent.map((c) => c.type)).toEqual(["answerSongDialog"]);
  });

  it("the shelf behind the export dialog or 「書き出しました」 does not take Enter or ↓", () => {
    const s = scene("exportDialog");
    state = { ...s, workspace: { ...s.workspace, layout: { ...s.workspace.layout, rightFront: "shelf", rightOpen: ["shelf"] } } };
    shelfUi.keys = true;
    press("ArrowDown");
    press("Enter");
    expect(sent).toEqual([{ type: "startExport" }]);
    const done = scene("exportDone");
    state = { ...done, workspace: { ...done.workspace, layout: { ...done.workspace.layout, rightFront: "shelf", rightOpen: ["shelf"] } } };
    sent.length = 0;
    press("Enter");
    expect(sent).toEqual([{ type: "closeExport" }]);
  });

  it("Esc in the latency dialog stops measuring, or closes it; Enter does not apply the settings under it", () => {
    state = scene("latency");
    press("Enter");
    expect(sent).toEqual([]);
    press("Escape");
    expect(sent).toEqual([{ type: "stopLatencyMeasure" }]);
    state.workspace.latencyDialog = { measure: { state: "done", measuredMs: 12.4 } };
    sent.length = 0;
    press("Escape");
    expect(sent).toEqual([{ type: "closeLatencyMeasure" }]);
  });

  it("the key list and About cannot be opened over the export dialog or 「書き出しました」", () => {
    for (const name of ["exportDialog", "exportDone"]) {
      const s = scene(name);
      const help = topMenus(s, { ...deps, state: () => s }, "other")[6]!.entries;
      expect([row(help, "キーの一覧").usable, row(help, "meloet について").usable], name).toEqual([false, false]);
    }
  });

  it("Enter in the key list or About over the export dialog does not export", () => {
    state = scene("exportDialog");
    openKeyList();
    press("Enter");
    closeKeyList();
    openAbout();
    press("Enter");
    expect(sent).toEqual([]);
    expect([keyList.open, about.open]).toEqual([false, true]);
  });

  it("UI-SHELL #2 (later): on 「くわしい設定」 Enter is the bright button 「閉じる」, Esc goes back one", () => {
    state.workspace = { ...state.workspace, settings: { draftOutput: null, advancedOpen: true } };
    press("Enter");
    press("Escape");
    expect(sent).toEqual([{ type: "settingsCancel" }, { type: "back" }]);
  });

  it("FIX-fix-ui-keys #1: behind a dialog the keys for the parts behind it do nothing; play, save and undo still work", () => {
    const behind: [string, KeyboardEventInit][] = [
      ["l", { code: "KeyL" }],
      ["c", { code: "KeyC" }],
      ["k", { code: "KeyK" }],
      ["Delete", {}],
      ["M", { code: "KeyM", shiftKey: true }],
      ["a", { code: "KeyA", ctrlKey: true }],
    ];
    const still: [string, KeyboardEventInit, Command["type"]][] = [
      [" ", { code: "Space" }, "playStop"],
      ["Home", {}, "goToStart"],
      ["s", { code: "KeyS", ctrlKey: true }, "saveSong"],
      ["z", { code: "KeyZ", ctrlKey: true }, "undo"],
    ];
    state = scene("tracks6");
    for (const [key, init] of behind) {
      sent.length = 0;
      press(key, init);
      expect(sent.length, `${key} with no dialog`).toBe(1);
    }
    const dialogs: [string, (s: AppState) => void][] = [
      ["settings", (s) => (s.workspace.settings = { draftOutput: null, advancedOpen: false })],
      ["song", (s) => (s.workspace.songDialog = { id: 1, kind: "unsaved", title: "はじめての曲", previous: false })],
      ["latency", (s) => (s.workspace.latencyDialog = { measure: { state: "done", measuredMs: 12.4 } })],
      ["about", () => openAbout()],
    ];
    for (const [name, open] of dialogs) {
      state = scene("tracks6");
      open(state);
      sent.length = 0;
      for (const [key, init] of behind) {
        const ev = press(key, init);
        expect(ev.defaultPrevented, `${name}: ${key}`).toBe(init.ctrlKey === true);
      }
      expect(sent, name).toEqual([]);
      for (const [key, init, type] of still) {
        sent.length = 0;
        press(key, init);
        expect(sent.map((c) => c.type), `${name}: ${key}`).toEqual([type]);
      }
      closeAbout();
    }
  });

  it("a key a part already took is not used again", () => {
    state = scene("exportDialog");
    const ev = new KeyboardEvent("keydown", { key: "Enter", cancelable: true });
    ev.preventDefault();
    handleKeydown(ev, deps);
    expect(sent).toEqual([]);
  });
});

describe("one list of the dialogs", () => {
  let state: AppState;
  let sent: Command[];
  let deps: KeyDeps;
  const press = (key: string, init: KeyboardEventInit = {}) => {
    const ev = new KeyboardEvent("keydown", { key, cancelable: true, ...init });
    handleKeydown(ev, deps);
    return ev;
  };
  const withRecord = (s: AppState): AppState => ({ ...s, aiHelp: scene("r14N7").aiHelp });
  const helpRows = (s: AppState) => topMenus(s, { ...deps, state: () => s }, "other")[6]!.entries;
  const fileRows = (s: AppState) => topMenus(s, { ...deps, state: () => s }, "other")[0]!.entries;

  beforeEach(() => {
    state = fakeState();
    sent = [];
    deps = { state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" } };
  });
  afterEach(() => {
    closeAbout();
    closeKeyList();
    closePalette();
    document.body.replaceChildren();
  });

  it("lists the open dialogs, the one that has the keys first", () => {
    state = withRecord(scene("unaddAsk"));
    state.workspace = { ...state.workspace, songDialog: { id: 1, kind: "unsaved", title: "曲", previous: false }, settings: { draftOutput: null, advancedOpen: false } };
    openAbout();
    expect(openDialogs(state)).toEqual(["about", "aiRecord", "unadd", "song", "settings"]);
    expect(dialogInFront(state)).toBe("about");
    expect(DIALOGS.indexOf("aiRecord")).toBe(DIALOGS.indexOf("keyList") + 1);
  });

  it("「AI の手伝いの記録」 holds the keys: Delete and M do nothing behind it, Enter closes it", () => {
    const s = scene("r14N7");
    const clip = s.song.tracks.flatMap((t) => t.clips)[0]!.id;
    state = { ...s, arrange: { ...s.arrange, selectedClips: [clip], selectedClip: clip } };
    expect(dialogInFront(state)).toBe("aiRecord");
    press("Delete");
    press("m", { code: "KeyM" });
    press("P", { code: "KeyP", ctrlKey: true, shiftKey: true });
    expect(sent).toEqual([]);
    expect(palette.open).toBe(false);
    press("Enter");
    expect(sent).toEqual([{ type: "closeAiRecord" }]);
  });

  it("the palette does not open over a dialog, from the menu bar either", () => {
    state.workspace = { ...state.workspace, settings: { draftOutput: null, advancedOpen: false } };
    const view = topMenus(state, deps, "other")[2]!.entries;
    const r = view.find((e) => e.kind === "row" && e.id === "menu.palette") as ListRow;
    expect(r.usable).toBe(false);
    expect(runKeyAction({ kind: "palette" }, deps)).toBe(false);
    expect(palette.open).toBe(false);
  });

  it("the key list, About and the AI record do not open over any other dialog", () => {
    const opens: [string, AppState][] = [
      ["midiAsk", { ...state, workspace: { ...state.workspace, midiAsk: FAKE_MIDI_ASK } }],
      ["unadd", scene("unaddAsk")],
      ["aiRecord", withRecord(state)],
    ];
    for (const [name, s] of opens) {
      const help = helpRows(s);
      expect([row(help, "キーの一覧").usable, row(help, "meloet について").usable], name).toEqual([false, false]);
      expect(row(fileRows(s), "AI の手伝いの記録…").usable, name).toBe(false);
    }
    expect(row(fileRows(state), "AI の手伝いの記録…").usable).toBe(true);
  });

  it("Enter on a focused button inside the dialog in front is left to the button", () => {
    state.workspace = { ...state.workspace, songDialog: { id: 1, kind: "unsaved", title: "曲", previous: false } };
    document.body.innerHTML =
      '<button id="behind">x</button><div data-dialog="song"><button id="cancel">やめる</button><span id="box" role="checkbox" tabindex="0"></span><input id="name"></div>';
    for (const id of ["cancel", "box"]) {
      document.getElementById(id)!.focus();
      expect(press("Enter").defaultPrevented, id).toBe(false);
    }
    expect(sent).toEqual([]);
    // A focus left behind the dialog, or in a text box of it, does not count: the bright button.
    for (const id of ["behind", "name"]) {
      document.getElementById(id)!.focus();
      expect(press("Enter").defaultPrevented, id).toBe(true);
    }
    expect(sent.map((c) => c.type)).toEqual(["answerSongDialog", "answerSongDialog"]);
  });
});
