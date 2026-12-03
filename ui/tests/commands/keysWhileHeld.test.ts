// While a mouse button is held, only Esc (it cancels the drag), Space, Home and the PC keyboard's notes work; the other keys
// do nothing, so nothing a drag acts on changes under it. A release that was never seen does not keep the keys stopped.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeState } from "../../scenes";
import { KEY_USE } from "../../src/commands/chords";
import { attachKeys } from "../../src/commands/keydown";
import { onDragCancel } from "../../src/state/drag.svelte";
import { forgetTyped } from "../../src/features/input/typed.svelte";

describe("keys while a mouse button is held", () => {
  let state: AppState;
  let sent: Command[];
  let detach: () => void;
  let app: HTMLElement;
  let face: HTMLElement;
  const key = (key: string, code: string, init: KeyboardEventInit = {}, target: EventTarget = document) => {
    const ev = new KeyboardEvent("keydown", { key, code, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(ev);
    target.dispatchEvent(new KeyboardEvent("keyup", { key, code, bubbles: true, cancelable: true, ...init }));
    return ev;
  };
  const pointer = (target: EventTarget, type: string, init: PointerEventInit = {}) =>
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, isPrimary: true, button: type === "pointermove" ? -1 : 0, ...init }));
  const types = () => sent.map((c) => c.type);

  beforeEach(() => {
    const s = fakeState();
    state = { ...s, transport: { ...s.transport, canPlay: true }, song: { ...s.song, undoCount: 3, redoCount: 3 } };
    sent = [];
    app = document.createElement("div");
    app.className = "app";
    face = document.createElement("div");
    app.append(face);
    document.body.append(app);
    detach = attachKeys({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" }, doc: document, pianoRoll: () => null, playTick: () => 0, clockOffsetUs: () => Promise.resolve(0) });
  });
  afterEach(() => {
    detach();
    forgetTyped();
    document.body.replaceChildren();
  });

  it("Mod Z, Delete, R and Shift M send nothing, and are kept from the browser", () => {
    pointer(face, "pointerdown");
    const evs = [key("z", "KeyZ", { ctrlKey: true }), key("Delete", "Delete"), key("r", "KeyR"), key("M", "KeyM", { shiftKey: true }), key("m", "KeyM")];
    expect(sent).toEqual([]);
    expect(evs.map((e) => e.defaultPrevented)).toEqual([true, true, true, true, true]);
    pointer(face, "pointerup");
    key("z", "KeyZ", { ctrlKey: true });
    key("r", "KeyR");
    expect(types()).toEqual(["undo", "record"]);
  });

  it("Space and Home still work", () => {
    pointer(face, "pointerdown");
    key(" ", "Space");
    key("Home", "Home");
    expect(types()).toEqual(["playStop", "goToStart"]);
  });

  it("Esc cancels the drag", () => {
    let dragging = true;
    const stop = onDragCancel(() => {
      if (!dragging) return false;
      dragging = false;
      return true;
    });
    pointer(face, "pointerdown");
    expect(key("Escape", "Escape").defaultPrevented).toBe(true);
    expect(dragging).toBe(false);
    expect(sent).toEqual([]);
    stop();
  });

  it("the notes of 「キーで弾く」 still sound", () => {
    state = { ...state, keyboards: { ...state.keyboards, typedKeys: true } };
    pointer(face, "pointerdown");
    key("a", "KeyA");
    expect(sent.filter((c) => c.type === "typedKey").map((c) => (c as { down: boolean }).down)).toEqual([true, false]);
  });

  it("a move with no button down frees the keys (a release that was never seen)", () => {
    pointer(face, "pointerdown");
    key("r", "KeyR");
    pointer(face, "pointermove", { buttons: 0 });
    key("r", "KeyR");
    expect(types()).toEqual(["record"]);
  });

  it("a press in a text box does not stop the keys, and typing stays the browser's", () => {
    const input = document.createElement("input");
    app.append(input);
    input.focus();
    pointer(input, "pointerdown");
    expect(key("a", "KeyA", {}, input).defaultPrevented).toBe(false);
    expect(key("Home", "Home", {}, input).defaultPrevented).toBe(false);
    key("z", "KeyZ", { ctrlKey: true }, input);
    expect(types()).toEqual(["goToStart", "undo"]);
  });

  it("the actions that work while held are Esc, play and stop, and the start", () => {
    const working = Object.entries(KEY_USE)
      .filter(([, use]) => use.whileHeld)
      .map(([kind]) => kind)
      .sort();
    expect(working).toEqual(["back", "playStop", "toStart"]);
  });
});
