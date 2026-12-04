// A held key does its action once, unless the action steps (arrows, undo, zoom, the next take …). Text boxes keep their own
// repeat: the handler does not take keys that are not its.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeState } from "../../scenes";
import { KEY_USE } from "../../src/commands/chords";
import { attachKeys, handleKeydown, type KeyDeps } from "../../src/commands/keydown";

describe("key repeat", () => {
  let state: AppState;
  let sent: Command[];
  let deps: KeyDeps;
  const press = (key: string, init: KeyboardEventInit = {}) => {
    const ev = new KeyboardEvent("keydown", { key, cancelable: true, ...init });
    handleKeydown(ev, deps);
    return ev;
  };

  beforeEach(() => {
    const s = fakeState();
    state = { ...s, transport: { ...s.transport, canPlay: true }, song: { ...s.song, undoCount: 3, redoCount: 3 } };
    sent = [];
    deps = { state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" }, pianoRoll: () => null, playTick: () => 0 };
  });

  it("held Space, R and M send their toggles once", () => {
    press(" ", { code: "Space" });
    const again = press(" ", { code: "Space", repeat: true });
    press("r", { code: "KeyR" });
    press("r", { code: "KeyR", repeat: true });
    press("m", { code: "KeyM" });
    press("m", { code: "KeyM", repeat: true });
    expect(sent.map((c) => c.type)).toEqual(["playStop", "record", "toggleBand"]);
    // Space held still never presses the focused button.
    expect(again.defaultPrevented).toBe(true);
  });

  it("held Mod Z and Mod Shift Z step on", () => {
    press("z", { code: "KeyZ", ctrlKey: true });
    press("z", { code: "KeyZ", ctrlKey: true, repeat: true });
    press("Z", { code: "KeyZ", ctrlKey: true, shiftKey: true, repeat: true });
    expect(sent.map((c) => c.type)).toEqual(["undo", "undo", "redo"]);
  });

  it("held Esc goes back one place only", () => {
    state = { ...state, workspace: { ...state.workspace, settings: { draftOutput: null, advancedOpen: false } } };
    press("Escape");
    const again = press("Escape", { repeat: true });
    expect(sent).toEqual([{ type: "back" }]);
    expect(again.defaultPrevented).toBe(true);
  });

  it("held Enter answers a dialog once", () => {
    state = { ...state, workspace: { ...state.workspace, songDialog: { id: 1, kind: "unsaved", title: "曲", previous: false } } };
    press("Enter");
    press("Enter", { repeat: true });
    expect(sent.map((c) => c.type)).toEqual(["answerSongDialog"]);
  });

  it("held K adds one marker", () => {
    press("k", { code: "KeyK" });
    press("k", { code: "KeyK", repeat: true });
    expect(sent.map((c) => c.type)).toEqual(["addMarker"]);
  });

  it("the actions that repeat are the steps", () => {
    const repeating = Object.entries(KEY_USE)
      .filter(([, use]) => use.repeats)
      .map(([kind]) => kind)
      .sort();
    expect(repeating).toEqual(["chooserDown", "chooserUp", "historyStep", "nudge", "redo", "shelfStep", "stepTake", "undo", "zoom"]);
  });
});

describe("key repeat through the document", () => {
  let state: AppState;
  let sent: Command[];
  let detach: () => void;
  const fire = (type: "keydown" | "keyup", key: string, code: string, init: KeyboardEventInit = {}, target: EventTarget = document) => {
    const ev = new KeyboardEvent(type, { key, code, bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(ev);
    return ev;
  };

  beforeEach(() => {
    const s = fakeState();
    state = { ...s, transport: { ...s.transport, canPlay: true } };
    sent = [];
    detach = attachKeys({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" }, doc: document });
  });
  afterEach(() => {
    detach();
    document.body.replaceChildren();
  });

  it("a key pressed again with no release is held, even when the event does not say repeat", () => {
    fire("keydown", " ", "Space");
    // Another key pressed and let go while Space is held: the next Space comes without `repeat`.
    fire("keydown", "a", "KeyA");
    fire("keyup", "a", "KeyA");
    fire("keydown", " ", "Space");
    expect(sent.map((c) => c.type)).toEqual(["playStop", "goArrange"]);
    fire("keyup", " ", "Space");
    fire("keydown", " ", "Space");
    expect(sent.map((c) => c.type)).toEqual(["playStop", "goArrange", "playStop"]);
  });

  it("leaving the window lets the held keys go", () => {
    fire("keydown", " ", "Space");
    window.dispatchEvent(new Event("blur"));
    fire("keydown", " ", "Space");
    expect(sent.map((c) => c.type)).toEqual(["playStop", "playStop"]);
  });

  it("Backspace, arrows and Home held in a text box are left to the box", () => {
    const input = document.createElement("input");
    document.body.append(input);
    input.focus();
    for (const [key, code] of [["Backspace", "Backspace"], ["ArrowLeft", "ArrowLeft"], ["Home", "Home"]]) {
      expect(fire("keydown", key!, code!, {}, input).defaultPrevented, key).toBe(false);
      expect(fire("keydown", key!, code!, { repeat: true }, input).defaultPrevented, key).toBe(false);
      fire("keyup", key!, code!, {}, input);
    }
  });
});
