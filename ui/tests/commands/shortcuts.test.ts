// Keys set in 「キーの一覧」: how keys are written, which keys are free, what a set key does, the menus, the command
// palette, the dialog and the fake.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, Shortcut } from "../../src/bridge";
import { fakeState } from "../../scenes";
import { reduceShortcuts } from "../../scenes";
import KeyListDialog from "../../src/features/help/KeyListDialog.svelte";
import { closeKeyList, keyList, openKeyList } from "../../src/features/help/keyList.svelte";
import { keyNames, topMenus, type ListEntry, type ListRow } from "../../src/shell/menu/menus";
import { paletteOperations, type Operation } from "../../src/commands/palette";
import { handleKeydown, type KeyDeps } from "../../src/commands/keydown";
import { keyListGroups } from "../../src/commands/keyList";
import { checkChord, checkReset, chordOf, chordText, inputOf, worksWhileTyping } from "../../src/commands/shortcuts";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const NO = { ctrl: false, meta: false, alt: false, shift: false };

function withKeys(list: Shortcut[]): AppState {
  const s = fakeState();
  s.workspace.shortcuts = list;
  return s;
}

function depsOf(state: AppState, sent: Command[]): KeyDeps {
  return { state: () => state, send: (c) => void sent.push(c), pianoRoll: () => null, playTick: () => 0, nav: { platform: "Linux" } };
}

function opsOf(state: AppState): Operation[] {
  return paletteOperations(state, depsOf(state, []), "other");
}

const byId = (ops: readonly Operation[], id: string) => ops.find((o) => o.id === id)!;

function press(state: AppState, init: KeyboardEventInit): { sent: Command[]; ev: KeyboardEvent } {
  const sent: Command[] = [];
  const ev = new KeyboardEvent("keydown", { cancelable: true, ...init });
  handleKeydown(ev, depsOf(state, sent));
  return { sent, ev };
}

let host: HTMLElement | null = null;
let comp: ReturnType<typeof mount> | null = null;
beforeEach(() => app.reset());
afterEach(() => {
  if (comp) unmount(comp);
  comp = null;
  host?.remove();
  host = null;
  closeKeyList();
  document.body.innerHTML = "";
});

describe("how a key is written", () => {
  it("modifiers in one order, then the key; letters and digits by their place too", () => {
    expect(chordOf({ ...NO, key: "k", code: "KeyK", ctrl: true, shift: true }, "other")).toBe("Mod+Shift+K");
    expect(chordOf({ ...NO, key: "∆", code: "KeyJ", meta: true, alt: true }, "mac")).toBe("Mod+Alt+J");
    expect(chordOf({ ...NO, key: "の", code: "KeyK" }, "other")).toBe("K");
    expect(chordOf({ ...NO, key: "End", code: "Numpad1" }, "other")).toBe("1");
    expect(chordOf({ ...NO, key: "F5", code: "F5", shift: true }, "other")).toBe("Shift+F5");
    expect(chordOf({ ...NO, key: "PageDown", code: "PageDown" }, "other")).toBe("PageDown");
  });

  it("keys that cannot be set: modifiers alone, Esc, Enter, Space, Tab, arrows, marks, the other modifier", () => {
    for (const key of ["Shift", "Escape", "Enter", " ", "Tab", "ArrowUp", "Backspace", ",", "+"])
      expect(chordOf({ ...NO, key, code: "" }, "other"), key).toBeNull();
    expect(chordOf({ ...NO, key: "k", code: "KeyK", ctrl: true }, "mac")).toBeNull();
    expect(chordOf({ ...NO, key: "k", code: "KeyK", meta: true }, "other")).toBeNull();
    expect(chordOf({ ...NO, key: "k", code: "KeyK", composing: true }, "other")).toBeNull();
  });

  it("read back into a key event, and written as the menus write keys", () => {
    expect(inputOf("Mod+Shift+K", "other")).toMatchObject({ key: "K", code: "KeyK", ctrl: true, meta: false, shift: true });
    expect(inputOf("Mod+1", "mac")).toMatchObject({ key: "1", code: "Digit1", ctrl: false, meta: true });
    expect(inputOf("Shift+Mod+K", "other")).toBeNull();
    expect(inputOf("Mod+Hyper+K", "other")).toBeNull();
    expect(chordText("Mod+Alt+Shift+K", "other")).toBe("Ctrl Alt Shift K");
    expect(chordText("Mod+Alt+K", "mac")).toBe("Cmd Option K");
    expect(chordText("Shift+Home", "other")).toBe("Shift Home");
    expect(chordText("a newer key", "other")).toBe("a newer key");
  });

  it("while typing: keys with Mod (not Mod A X C V) and the F keys", () => {
    expect(worksWhileTyping("Mod+Shift+K")).toBe(true);
    expect(worksWhileTyping("F5")).toBe(true);
    expect(worksWhileTyping("Mod+C")).toBe(false);
    expect(worksWhileTyping("Mod+Shift+C")).toBe(true);
    expect(worksWhileTyping("K")).toBe(false);
    expect(worksWhileTyping("Shift+K")).toBe(false);
  });
});

describe("which keys are free (spec 7 reading: refused, and the list says who has it)", () => {
  it("a free key, a key of another operation, a fixed key, a key a set key took", () => {
    const state = withKeys([]);
    const ops = opsOf(state);
    const midi = byId(ops, "menu.importMidi");
    expect(checkChord(midi, "Mod+Shift+I", ops, [], "other")).toEqual({ ok: true, key: "Mod+Shift+I" });
    expect(checkChord(midi, "M", ops, [], "other")).toEqual({ ok: false, why: "「ミキサー」で使われています" });
    expect(checkChord(midi, "Mod+Shift+P", ops, [], "other")).toEqual({ ok: false, why: "「名前でさがして実行…」で使われています" });
    expect(checkChord(midi, "K", ops, [], "other")).toEqual({ ok: false, why: "「マーカーを足す」で使われています" });
    expect(checkChord(midi, "Mod+F", ops, [], "other")).toEqual({ ok: false, why: "「パラメータ：さがす箱へ」で使われています" });
    expect(checkChord(midi, "1", ops, [], "other")).toEqual({ ok: false, why: "「道具：選ぶ ／ 書く ／ 消す」で使われています" });
    expect(checkChord(midi, "Mod+Alt+2", ops, [], "other")).toEqual({ ok: false, why: "「拡大率」で使われています" });
    expect(checkChord(midi, null, ops, [], "other")).toEqual({ ok: false, why: "このキーは使えません" });
    const set = [{ id: "menu.fadeOut", key: "Mod+Shift+I" }];
    expect(checkChord(midi, "Mod+Shift+I", ops, set, "other").ok).toBe(false);
    expect(checkChord(midi, "Mod+Shift+I", ops, [{ id: "newer.operation", key: "Mod+Shift+I" }], "other")).toEqual({
      ok: false,
      why: "ほかの操作で使われています",
    });
  });

  it("a default key is free once its operation has another key; its own default gives the default back", () => {
    const list = [{ id: "menu.mixer", key: "Shift+X" }];
    const ops = opsOf(withKeys(list));
    expect(checkChord(byId(ops, "menu.importMidi"), "M", ops, list, "other")).toEqual({ ok: true, key: "M" });
    expect(checkChord(byId(ops, "menu.mixer"), "M", ops, list, "other")).toEqual({ ok: true, key: null });
    expect(checkChord(byId(ops, "menu.mixer"), "Shift+X", ops, list, "other")).toEqual({ ok: true, key: "Shift+X" });
  });

  it("back to the default: refused while another operation has the default key", () => {
    const list = [
      { id: "menu.mixer", key: "Shift+X" },
      { id: "menu.importMidi", key: "M" },
    ];
    const ops = opsOf(withKeys(list));
    expect(checkReset(byId(ops, "menu.mixer"), ops, list, "other")).toEqual({ ok: false, why: "「MIDI を読みこむ…」で使われています" });
    expect(checkReset(byId(ops, "menu.importMidi"), ops, list, "other")).toEqual({ ok: true, key: null });
  });

  it("rows whose default key no intent names cannot be set (they could not give the key up)", () => {
    const ops = opsOf(withKeys([]));
    for (const id of ["menu.playStart", "menu.tools/0", "keyList.addMarker", "menu.renameTrack"])
      expect(checkChord(byId(ops, id), "Mod+Shift+I", ops, [], "other").ok, id).toBe(false);
  });
});

describe("what a set key does", () => {
  it("the set key runs the operation; the default key does nothing", () => {
    const state = withKeys([{ id: "menu.mixer", key: "Shift+X" }]);
    const set = press(state, { key: "X", code: "KeyX", shiftKey: true });
    expect(set.sent).toEqual([{ type: "toggleBand", band: "mixer" }]);
    expect(set.ev.defaultPrevented).toBe(true);
    expect(press(state, { key: "m", code: "KeyM" }).sent).toEqual([]);
    expect(press(state, { key: "e", code: "KeyE" }).sent).toEqual([{ type: "toggleBand", band: "pianoRoll" }]);
  });

  it("a held set key goes on only when its intent steps", () => {
    const state = withKeys([
      { id: "menu.mixer", key: "Shift+X" },
      { id: "menu.undo", key: "F6" },
      { id: "menu.importMidi", key: "Mod+Shift+I" },
    ]);
    state.song.undoCount = 3;
    expect(press(state, { key: "X", code: "KeyX", shiftKey: true, repeat: true })).toMatchObject({ sent: [], ev: { defaultPrevented: true } });
    expect(press(state, { key: "F6", code: "F6", repeat: true }).sent).toEqual([{ type: "undo" }]);
    expect(press(state, { key: "I", code: "KeyI", ctrlKey: true, shiftKey: true, repeat: true }).sent).toEqual([]);
  });

  it("an operation with no default key gets one", () => {
    const state = withKeys([{ id: "menu.importMidi", key: "Mod+Shift+I" }]);
    expect(press(state, { key: "I", code: "KeyI", ctrlKey: true, shiftKey: true }).sent).toEqual([{ type: "importMidi" }]);
  });

  it("a Mod key moved away is still not passed to the browser", () => {
    const state = withKeys([{ id: "menu.save", key: "Mod+Alt+S" }]);
    const old = press(state, { key: "s", code: "KeyS", ctrlKey: true });
    expect(old.sent).toEqual([]);
    expect(old.ev.defaultPrevented).toBe(true);
    expect(press(state, { key: "s", code: "KeyS", ctrlKey: true, altKey: true }).sent).toEqual([{ type: "saveSong" }]);
  });

  it("Esc stays first", () => {
    const state = withKeys([{ id: "menu.mixer", key: "Shift+X" }]);
    expect(press(state, { key: "Escape", code: "Escape" }).sent).toEqual([{ type: "back" }]);
  });

  it("while typing: a one-letter set key types; a Mod set key works", () => {
    const state = withKeys([
      { id: "menu.mixer", key: "Shift+X" },
      { id: "menu.importMidi", key: "Mod+Shift+I" },
    ]);
    const input = document.createElement("input");
    document.body.append(input);
    input.focus();
    const letter = press(state, { key: "X", code: "KeyX", shiftKey: true });
    expect(letter.sent).toEqual([]);
    expect(letter.ev.defaultPrevented).toBe(false);
    expect(press(state, { key: "I", code: "KeyI", ctrlKey: true, shiftKey: true }).sent).toEqual([{ type: "importMidi" }]);
  });

  it("with a dialog in front, only the operations that work over dialogs run", () => {
    const state = withKeys([
      { id: "menu.mixer", key: "Shift+X" },
      { id: "menu.save", key: "Mod+Alt+S" },
    ]);
    openKeyList();
    const mixer = press(state, { key: "X", code: "KeyX", shiftKey: true });
    expect(mixer.sent).toEqual([]);
    expect(mixer.ev.defaultPrevented).toBe(true);
    expect(press(state, { key: "s", code: "KeyS", ctrlKey: true, altKey: true }).sent).toEqual([{ type: "saveSong" }]);
  });

  it("an id this meloet does not know does nothing, and its key's default goes on", () => {
    const state = withKeys([{ id: "newer.operation", key: "M" }]);
    expect(press(state, { key: "m", code: "KeyM" }).sent).toEqual([{ type: "toggleBand", band: "mixer" }]);
  });
});

describe("where set keys are shown", () => {
  const state = withKeys([
    { id: "menu.mixer", key: "Shift+X" },
    { id: "menu.importMidi", key: "Mod+Shift+I" },
    { id: "menu.theme/1", key: "Mod+Alt+L" },
  ]);
  const rows = (entries: readonly ListEntry[]): ListRow[] => entries.flatMap((e) => (e.kind === "row" ? [e, ...rows(e.sub ?? [])] : []));
  const menus = topMenus(state, depsOf(state, []), "other").flatMap((m) => rows(m.entries));

  it("in the menus, child rows too", () => {
    expect(menus.find((r) => r.id === "menu.mixer")!.key).toBe("Shift X");
    expect(menus.find((r) => r.id === "menu.importMidi")!.key).toBe("Ctrl Shift I");
    expect(menus.find((r) => r.label === "ライト")!.key).toBe("Ctrl Alt L");
    expect(menus.find((r) => r.id === "menu.pianoRoll")!.key).toBe("E");
  });

  it("in the command palette, with the default kept beside", () => {
    expect(byId(opsOf(state), "menu.mixer")).toMatchObject({ key: "Shift X", defaultKey: "M" });
    expect(byId(opsOf(state), "menu.importMidi")).toMatchObject({ key: "Ctrl Shift I", defaultKey: undefined });
  });

  it("in the key list: spec 4's rows, and 「そのほかの操作」 for the operations on no row", () => {
    const groups = keyListGroups(keyNames("other"), "", { ops: opsOf(state), shortcuts: state.workspace.shortcuts, platform: "other" });
    const all = groups.flatMap((g) => g.rows.map((r) => ({ group: g.group, ...r })));
    expect(all.find((r) => r.label === "ミキサー")).toMatchObject({ group: "bands", keys: "Shift X", set: true });
    expect(all.find((r) => r.label === "ピアノロール")).toMatchObject({ keys: "E" });
    expect(all.find((r) => r.label === "ピアノロール")!.set).toBeUndefined();
    expect(all.find((r) => r.label === "MIDI を読みこむ…")).toMatchObject({ group: "others", keys: "Ctrl Shift I", set: true, where: "ファイル" });
    expect(all.find((r) => r.label === "音のファイルを入れる…")).toMatchObject({ group: "others", keys: "" });
    expect(all.filter((r) => r.label === "再生 ／ 止める")[0]!.op).toBeUndefined();
    expect(groups.at(-1)!.label).toBe("そのほかの操作");
    expect(new Set(all.filter((r) => r.op).map((r) => `${r.group}:${r.op!.id}`)).size).toBe(all.filter((r) => r.op).length);
  });
});

describe("the dialog", () => {
  function show(state: AppState): void {
    app.setState(state);
    openKeyList();
    host = document.createElement("div");
    document.body.append(host);
    comp = mount(KeyListDialog, { target: host, props: { platform: "other" } });
    flushSync();
  }
  const keyOf = (id: string) => host!.querySelector<HTMLButtonElement>(`[data-test=keylist-key][data-id="${id}"]`)!;
  const keydown = (el: HTMLElement, init: KeyboardEventInit) => {
    const ev = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
    el.dispatchEvent(ev);
    flushSync();
    return ev;
  };
  const click = (el: HTMLElement) => {
    el.click();
    flushSync();
  };

  it("press the key, then the new key: sent to Rust; nothing goes to the app's keys", () => {
    show(withKeys([]));
    const heard: KeyboardEvent[] = [];
    const listen = (ev: KeyboardEvent) => void heard.push(ev);
    document.addEventListener("keydown", listen);
    const mixer = keyOf("menu.mixer");
    expect(mixer.textContent!.trim()).toBe("M");
    click(mixer);
    expect(keyList.editing).toBe("menu.mixer");
    expect(mixer.textContent!.trim()).toBe("新しいキーを押してください");
    expect(keydown(mixer, { key: "Shift", code: "ShiftLeft", shiftKey: true }).defaultPrevented).toBe(false);
    expect(keyList.editing).toBe("menu.mixer");
    const ev = keydown(mixer, { key: "X", code: "KeyX", shiftKey: true });
    expect(ev.defaultPrevented).toBe(true);
    expect(heard).toHaveLength(1);
    expect(app.sent).toEqual([{ type: "setShortcut", id: "menu.mixer", key: "Shift+X" }]);
    expect(keyList.editing).toBeNull();
    document.removeEventListener("keydown", listen);
  });

  it("Esc gives up waiting and the dialog stays open", () => {
    show(withKeys([]));
    const mixer = keyOf("menu.mixer");
    click(mixer);
    keydown(mixer, { key: "Escape", code: "Escape" });
    expect(keyList.editing).toBeNull();
    expect(keyList.open).toBe(true);
    expect(app.sent).toEqual([]);
  });

  it("a key in use: nothing sent, the row says who has it", () => {
    show(withKeys([]));
    const midi = keyOf("menu.importMidi");
    expect(midi.textContent!.trim()).toBe("キーなし");
    click(midi);
    keydown(midi, { key: "m", code: "KeyM" });
    expect(app.sent).toEqual([]);
    expect(host!.querySelector("[data-test=keylist-notice]")!.textContent).toBe("「ミキサー」で使われています");
  });

  it("「はじめに戻す」 on a set row, 「すべてはじめに戻す」 at the foot", () => {
    show(withKeys([{ id: "menu.mixer", key: "Shift+X" }]));
    expect(keyOf("menu.mixer").textContent!.trim()).toBe("Shift X");
    const resets = [...host!.querySelectorAll<HTMLButtonElement>("[data-test=keylist-reset]")];
    expect(resets.map((b) => b.textContent)).toEqual(["はじめに戻す"]);
    click(resets[0]!);
    const all = host!.querySelector<HTMLButtonElement>("[data-test=keylist-reset-all]")!;
    expect(all.disabled).toBe(false);
    click(all);
    expect(app.sent).toEqual([{ type: "setShortcut", id: "menu.mixer", key: null }, { type: "resetShortcuts" }]);
  });

  it("「すべてはじめに戻す」 is disabled while no key is set", () => {
    show(withKeys([]));
    expect(host!.querySelector<HTMLButtonElement>("[data-test=keylist-reset-all]")!.disabled).toBe(true);
  });
});

describe("the fake keeps them as Rust does", () => {
  it("one key to one id, back to the default, all back", () => {
    const state = fakeState() as unknown as Parameters<typeof reduceShortcuts>[0];
    const apply = (c: Command) => {
      const changes = reduceShortcuts(state, c)!;
      for (const ch of changes) if (ch.section === "workspace") state.workspace = ch.value;
      return changes.length;
    };
    expect(apply({ type: "setShortcut", id: "menu.mixer", key: "Shift+X" })).toBe(1);
    expect(apply({ type: "setShortcut", id: "menu.loop", key: "Shift+X" })).toBe(0);
    expect(apply({ type: "setShortcut", id: "menu.mixer", key: null })).toBe(1);
    expect(apply({ type: "setShortcut", id: "menu.loop", key: "Shift+X" })).toBe(1);
    expect(apply({ type: "resetShortcuts" })).toBe(1);
    expect(state.workspace.shortcuts).toEqual([]);
    expect(reduceShortcuts(state, { type: "undo" })).toBeNull();
  });
});
