// The mixer strip of a frozen track (spec 3 M7; core refuses every step that changes its baked sound): its inserts are not
// added, removed, moved, bypassed, replaced or compared, and its sound is not replaced; those parts are shown disabled and send
// nothing. What core lets through stays: choosing an insert, the fader, M and S. A track whose baked sound only stands in is
// not frozen.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, FreezeState, InsertRef, TrackView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { insertMenu } from "../../../src/features/mixer/insertMenu";
import { contextMenu, type MenuEntry, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  vi.useRealTimers();
});

const TRACK = 14;
const FIRST: InsertRef = { strip: { kind: "track", id: TRACK }, slot: 0 };
function freeze(track: TrackView, state: FreezeState): void {
  track.freeze = { state, percent: null, standIn: state === "standIn" ? "overload" : null, blocked: null, packed: false };
}
/** The scene mixer: track 14 has an effect in its first slot, chosen, and a chain is kept on the PC. */
function scene(state: FreezeState = "frozen"): AppState {
  const s = structuredClone(fakeScene("mixer")!.state);
  freeze(s.song.tracks.find((x) => x.id === TRACK)!, state);
  s.params.selected = { kind: "builtin", insert: FIRST, effect: "reverb", values: [2.4, 60, 20, 6000, 120, 100, 100], row: null, preset: null, keyChoices: null };
  s.library.templates.list = [{ id: 1, name: "いつもの", kind: "chain", effects: 1 }];
  return s;
}
function show(s: AppState): void {
  app.setState(s);
  mounted = mount(MixerStrips, { target });
  flushSync();
}
const strip = () => target.querySelector<HTMLElement>(`[data-strip="track-${TRACK}"]`)!;
function slots(): HTMLElement[] {
  const all = [...strip().querySelectorAll<HTMLElement>("[data-test=mixer-insert]")];
  all.forEach((el, i) => (el.getBoundingClientRect = () => new DOMRect(0, i * 26, 100, 24)));
  return all;
}
function pointer(el: EventTarget, type: string, y: number): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: 10, clientY: y, button: 0, buttons: type === "pointerup" ? 0 : 1 }));
  flushSync();
}
const rows = (entries: readonly MenuEntry[]) => entries.filter((e): e is MenuRow => e.kind === "row");
const usableOf = (entries: readonly MenuEntry[]) => Object.fromEntries(rows(entries).map((r) => [t(r.label), r.usable]));

describe("the inserts of a frozen track", () => {
  it("the on mark is disabled; a press sends nothing", () => {
    show(scene());
    const mark = strip().querySelector<HTMLButtonElement>("[data-test=mixer-bypass]")!;
    expect(mark.disabled).toBe(true);
    mark.click();
    expect(app.sent).toEqual([]);
  });

  it("an empty slot is disabled and opens no shelf; a filled one is still chosen", () => {
    show(scene());
    const [, empty] = slots();
    expect(empty!.classList.contains("disabled")).toBe(true);
    empty!.click();
    expect(app.sent).toEqual([]);
    const s = scene();
    s.params.selected = null;
    unmount(mounted!);
    app.reset();
    show(s);
    slots()[0]!.click();
    expect(app.sent).toEqual([{ type: "selectInsert", insert: FIRST }]);
  });

  it("a filled slot is not lifted by a drag, and nothing is moved", () => {
    show(scene());
    const [first] = slots();
    pointer(first!, "pointerdown", 10);
    pointer(first!, "pointermove", 40);
    expect(target.querySelector(".lifted")).toBeNull();
    pointer(first!, "pointerup", 40);
    expect(app.sent.filter((c) => c.type === "moveInsert")).toEqual([]);
  });

  it("Delete on the chosen slot and the key of 「とばす」 send nothing", () => {
    show(scene());
    slots()[0]!.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
    const sent: Command[] = [];
    const s = app.current.state!;
    const deps: KeyDeps = { state: () => s, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 };
    handleKeydown(new KeyboardEvent("keydown", { key: "b", code: "KeyB", cancelable: true }), deps);
    expect(app.sent).toEqual([]);
    expect(sent).toEqual([]);
  });

  it("the menu: what changes the effects cannot be pressed; keeping the chain still can", () => {
    const s = scene();
    const view = s.song.tracks.find((x) => x.id === TRACK)!.slots[0]!;
    expect(usableOf(insertMenu(FIRST, view, () => {}, { x: 0, y: 0 }, s))).toEqual({
      [t("insert.replace")]: false,
      [t("insert.moveUp")]: false,
      [t("insert.moveDown")]: false,
      [t("params.bypass")]: false,
      [t("insert.compare")]: false,
      [t("insert.keepChain")]: true,
      [t("insert.putChain")]: false,
      [t("mixer.removeEffect")]: false,
    });
    // An empty slot's menu has only 「残した並びを入れる ▸」, which cannot go in.
    expect(insertMenu({ ...FIRST, slot: 1 }, null, () => {}, { x: 0, y: 0 }, s)).toEqual([]);
  });

  it("standing in, they work as on any track", () => {
    const s = scene("standIn");
    show(s);
    expect(strip().querySelector<HTMLButtonElement>("[data-test=mixer-bypass]")!.disabled).toBe(false);
    expect(slots()[1]!.classList.contains("disabled")).toBe(false);
    const view = s.song.tracks.find((x) => x.id === TRACK)!.slots[0]!;
    expect(rows(insertMenu(FIRST, view, () => {}, { x: 0, y: 0 }, s)).find((r) => r.label === "mixer.removeEffect")!.usable).toBe(true);
  });
});

describe("the sound of a frozen track in the mixer", () => {
  it("the instrument slot cannot be pressed to replace it, nor its menu's 「音源を入れかえる…」", () => {
    show(scene());
    const frame = strip().querySelector<HTMLButtonElement>("button[data-test=mixer-frame]")!;
    expect(frame.getAttribute("aria-disabled")).toBe("true");
    frame.click();
    expect(app.sent).toEqual([]);
    frame.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    flushSync();
    expect(rows(contextMenu.open!.entries).find((r) => r.label === "track.replaceSound")!.usable).toBe(false);
  });

  it("M and S still work", () => {
    show(scene());
    for (const test of ["mixer-mute", "mixer-solo"]) strip().querySelector<HTMLButtonElement>(`[data-test=${test}]`)?.click();
    expect(app.sent.map((c) => c.type)).toEqual(["toggleMute", "toggleSolo"]);
  });
});
