// After Enter (or a button that decides) in the shelf has done what the shelf was opened for, the keys go back to the song (Space plays and stops
// again); a press in the shelf gives them back to it (7-readings, "Keys after Enter in the shelf").
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import RightRail from "../../../src/shell/RightRail.svelte";
import { shelfUi } from "../../../src/features/shelf/shelfUi.svelte";
import { handleKeydown, handlePointerdown, type KeyDeps } from "../../../src/commands/keydown";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  Object.assign(shelfUi, { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "", keys: false, view: "instruments" });
});

function show(state: AppState): void {
  app.setState(state);
  mounted = mount(RightRail, { target });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const deps: KeyDeps = { state: () => app.current.state, send: (c) => void app.send(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 };
const space = { key: " ", code: "Space" };
function press(key: string | { key: string; code: string }): Command[] {
  const init = typeof key === "string" ? { key } : key;
  const from = app.sent.length;
  handleKeydown(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }), deps);
  flushSync();
  return app.sent.slice(from);
}
const withState = (s: AppState, edit: (s: AppState) => void): AppState => {
  edit(s);
  app.setState({ ...s });
  flushSync();
  return s;
};

describe("new track: P, choose a row, Enter", () => {
  it("Space plays, R records and Space stops the song; a press in the shelf gives it the keys again and Space is the sample", () => {
    const closed = scene("tracks6");
    closed.transport.canPlay = true;
    app.setState(closed);
    expect(press("p")).toEqual([{ type: "openShelf", mode: { kind: "newTrack" } }]);

    const s = scene("shelfNewTrack");
    s.transport.canPlay = true;
    show(s);
    expect(shelfUi.keys).toBe(true);
    q("[data-row=synthBass]")!.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "shelfSelectSound", sound: { kind: "builtin", instrument: "synthBass" } });
    withState(s, (x) => (x.shelf = { ...x.shelf, selectedSound: { kind: "builtin", instrument: "synthBass" } }));

    // In the shelf before Enter, Space is the sample.
    expect(press(space)).toEqual([{ type: "playSampleOf", sound: { kind: "builtin", instrument: "synthBass" } }]);
    expect(press("Enter")).toEqual([{ type: "shelfConfirm" }]);
    expect(shelfUi.keys).toBe(false);
    expect(q("[data-test=shelf]")).not.toBeNull();

    expect(press(space)).toEqual([{ type: "playStop" }]);
    expect(press("r")).toEqual([{ type: "record" }]);
    withState(s, (x) => (x.transport = { ...x.transport, state: "recording" }));
    expect(press(space)).toEqual([{ type: "playStop" }]);
    withState(s, (x) => (x.transport = { ...x.transport, state: "stopped" }));

    handlePointerdown(deps, q("[data-row=synthBass]"));
    expect(shelfUi.keys).toBe(true);
    expect(press(space)).toEqual([{ type: "playSampleOf", sound: { kind: "builtin", instrument: "synthBass" } }]);
  });

  it("Enter in the search box: the box lets the focus go, so Space plays the song", () => {
    const s = scene("shelfAudition");
    s.transport.canPlay = true;
    show(s);
    const box = q("[data-test=shelf-search]") as HTMLInputElement;
    box.focus();
    expect(press("Enter")).toEqual([{ type: "shelfConfirm" }]);
    expect(document.activeElement).not.toBe(box);
    expect(press(space)).toEqual([{ type: "playStop" }]);
  });

  it("an Enter that puts nothing in (no row chosen) leaves the keys in the shelf", () => {
    show(scene("shelfNewTrack"));
    expect(press("Enter")).toEqual([]);
    expect(shelfUi.keys).toBe(true);
  });
});

describe("the other kinds of shelf", () => {
  it("replacing a track's instrument: Enter gives the keys back to the song", () => {
    const s = scene("shelfReplace");
    s.transport.canPlay = true;
    show(s);
    expect(shelfUi.keys).toBe(true);
    expect(press("Enter")).toEqual([{ type: "shelfConfirm" }]);
    expect(shelfUi.keys).toBe(false);
    expect(press(space)).toEqual([{ type: "playStop" }]);
  });

  it("putting an effect in a slot: Enter gives the keys back, and the shelf going back to 「新しいトラック」 does not take them again", () => {
    const s = scene("shelfEffects");
    s.transport.canPlay = true;
    show(s);
    expect(shelfUi.keys).toBe(true);
    expect(press("Enter")).toEqual([{ type: "shelfConfirm" }]);
    expect(shelfUi.keys).toBe(false);
    withState(s, (x) => (x.shelf = { ...x.shelf, mode: { kind: "newTrack" }, chosenEffect: null }));
    expect(q("[data-test=shelf]")).not.toBeNull();
    expect(shelfUi.keys).toBe(false);
    expect(press(space)).toEqual([{ type: "playStop" }]);
  });

  it("placing a material: Enter gives the keys back to the song", () => {
    const s = scene("shelfMaterials");
    s.transport.canPlay = true;
    show(s);
    expect(shelfUi.view).toBe("materials");
    expect(shelfUi.keys).toBe(true);
    expect(press("Enter")).toEqual([{ type: "placeMaterial", material: 14, at: null }]);
    expect(shelfUi.keys).toBe(false);
    expect(press(space)).toEqual([{ type: "playStop" }]);
  });
});

describe("the buttons that decide, as Enter does", () => {
  // The button's press gives the keys to the shelf first (as any press in it), then its decision takes them back.
  function decideBy(button: string, row: string, after: Command[]): void {
    const b = q(`[data-test=${button}]`)!;
    handlePointerdown(deps, b);
    expect(shelfUi.keys).toBe(true);
    b.click();
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "shelfConfirm" });
    expect(shelfUi.keys).toBe(false);
    expect(press(space)).toEqual([{ type: "playStop" }]);
    handlePointerdown(deps, q(`[data-row=${row}], [data-effect=${row}]`));
    expect(shelfUi.keys).toBe(true);
    expect(press(space)).toEqual(after);
  }

  it("「トラック 5 を作る」 (new track)", () => {
    const s = scene("shelfAudition");
    s.transport.canPlay = true;
    show(s);
    decideBy("shelf-confirm", "synthBass", [{ type: "playSampleOf", sound: { kind: "builtin", instrument: "synthBass" } }]);
  });

  it("「入れかえる」 (the track's instrument)", () => {
    const s = scene("shelfReplace");
    s.transport.canPlay = true;
    show(s);
    decideBy("shelf-confirm", "electricPiano", [{ type: "playSampleOf", sound: { kind: "builtin", instrument: "electricPiano" } }]);
  });

  it("「入れる」 (an effect in the slot)", () => {
    const s = scene("shelfEffects");
    s.transport.canPlay = true;
    show(s);
    // An effect row has no sample: Space in the shelf does nothing there.
    decideBy("shelf-insert-confirm", "compressor", []);
  });

  it("a row's ▶ does not decide: the keys stay in the shelf", () => {
    show(scene("shelfAudition"));
    const play = q("[data-row=organ] [data-test=shelf-sample]")!;
    handlePointerdown(deps, play);
    play.click();
    flushSync();
    expect(shelfUi.keys).toBe(true);
  });
});
