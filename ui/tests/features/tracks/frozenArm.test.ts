// The ● of a frozen track (spec 3 M7: keys played on it make no sound; the owner's reading): shown disabled and never lit, in the
// track head, the mixer strip, the track's menu, the 「トラック」 menu and the key set for 「録音待機」; a press sends nothing.
// Its sound is not replaced either (core refuses it).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { keysInRows } from "../../../src/parts/keysIn";
import { contextMenu, type MenuEntry, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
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
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

/** Six keys tracks; 「1 ピアノ」 is selected, the keys target, and frozen. */
function band(): FakeState {
  const s = structuredClone(fakeScene("tracks6")!.state as FakeState);
  const [piano] = s.song.tracks;
  s.song.playTarget = piano!.id;
  s.song.keysTarget = piano!.id;
  piano!.freeze = { state: "frozen", percent: null, standIn: null, blocked: null, packed: false };
  return s;
}
const rows = (entries: MenuEntry[]) => entries.filter((e): e is MenuRow => e.kind === "row");
const listRows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const arms = () => [...target.querySelectorAll<HTMLButtonElement>('[data-test="track-arm"]')];

describe("the ● of a frozen track", () => {
  it("in the track head: disabled and not lit, though the view names it the keys target; a press sends nothing", () => {
    app.setState(band());
    mounted = mount(TrackHeads, { target });
    flushSync();
    const [frozen, other] = arms();
    expect(frozen!.classList.contains("on")).toBe(false);
    expect(frozen!.classList.contains("live")).toBe(false);
    expect(frozen!.getAttribute("aria-disabled")).toBe("true");
    expect(frozen!.getAttribute("aria-pressed")).toBeNull();
    frozen!.click();
    frozen!.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    expect(app.sent).toEqual([]);
    expect(other!.classList.contains("live")).toBe(true);
    other!.click();
    expect(app.sent).toEqual([{ type: "selectTrack", track: band().song.tracks[1]!.id, fromArm: true }]);
  });

  it("set by hand and being made: still not lit", () => {
    const s = band();
    s.song.tracks[0]!.freeze!.state = "preparing";
    s.song.tracks[0]!.keysIn = { ...s.song.tracks[0]!.keysIn!, byHand: true };
    app.setState(s);
    mounted = mount(TrackHeads, { target });
    flushSync();
    expect(arms()[0]!.classList.contains("on")).toBe(false);
    expect(arms()[0]!.getAttribute("aria-disabled")).toBe("true");
  });

  it("in the mixer strip: disabled and not lit, though the view names it the keys target; a press sends nothing", () => {
    app.setState(band());
    mounted = mount(MixerStrips, { target });
    flushSync();
    const [frozen, other] = [...target.querySelectorAll<HTMLButtonElement>('[data-strip^="track-"] [data-test="mixer-arm"]')];
    expect(frozen!.classList.contains("on")).toBe(false);
    expect(frozen!.classList.contains("live")).toBe(false);
    expect(frozen!.getAttribute("aria-disabled")).toBe("true");
    expect(frozen!.getAttribute("aria-pressed")).toBeNull();
    frozen!.click();
    expect(app.sent).toEqual([]);
    expect(other!.classList.contains("live")).toBe(true);
    other!.click();
    expect(app.sent).toEqual([{ type: "selectTrack", track: band().song.tracks[1]!.id, fromArm: true }]);
  });

  it("the track head's 「音源を入れかえる…」 cannot be pressed", () => {
    app.setState(band());
    mounted = mount(TrackHeads, { target });
    flushSync();
    const name = target.querySelector<HTMLElement>('[data-test="track-instrument"]')!;
    name.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    flushSync();
    const row = rows(contextMenu.open!.entries).find((r) => r.label === "track.replaceSound")!;
    expect(row.usable).toBe(false);
    contextMenu.open = null;
  });

  it("in the track's menu: 「録音待機」 and 「ほかのトラックといっしょに録る」 cannot be pressed and are not checked", () => {
    const s = band();
    const piano = s.song.tracks[0]!;
    piano.keysIn = { ...piano.keysIn!, byHand: true };
    const menu = rows(trackContextMenu(s, piano, true, () => {}, (k) => k));
    const at = menu.findIndex((r) => r.label === "menu.arm");
    expect(menu.slice(at, at + 2).map((r) => [t(r.label), r.usable, r.checked ?? false])).toEqual([
      ["録音待機", false, false],
      ["ほかのトラックといっしょに録る", false, false],
    ]);
    expect(rows(keysInRows(s.song.tracks[1]!, s.keyboards.list, false, () => {}))[0]!.usable).toBe(true);
  });

  it("「トラック ▸ 録音待機」 and its set key do nothing while the selected track is frozen; on another track they send", () => {
    const s = band();
    s.workspace.shortcuts = [{ id: "menu.arm", key: "Mod+Alt+R" }];
    const sent: Command[] = [];
    const row = () => listRows(topMenus(s, depsOf(s, sent), "other").find((m) => m.label === t("menu.track"))!.entries).find((r) => r.label === t("menu.arm"))!;
    expect(row().usable).toBe(false);
    expect(row().checked).toBe(false);
    const press = () => handleKeydown(new KeyboardEvent("keydown", { key: "r", code: "KeyR", ctrlKey: true, altKey: true, cancelable: true }), depsOf(s, sent));
    press();
    expect(sent).toEqual([]);
    s.song.playTarget = s.song.tracks[1]!.id;
    expect(row().usable).toBe(true);
    press();
    expect(sent).toEqual([{ type: "selectTrack", track: s.song.tracks[1]!.id, fromArm: true }]);
  });
});
