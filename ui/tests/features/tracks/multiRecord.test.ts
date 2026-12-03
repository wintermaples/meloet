// Several tracks recorded at once. The ● of the keys tracks (the keys target's until one is set by hand, a switch each
// from then on), 「受ける鍵盤」 of a keys track, the track head, the menus, the status line and the fake's side.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, StatusMessage } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { reduceKeysIn } from "../../../scenes/fakeR14R1";
import { alsoKeysClips, armCommand, armOn, armsByHand, keyboardLabel, keyboardsToTake, keysFromRows, keysFromText, keysInRows, showsKeysFrom } from "../../../src/parts/keysIn";
import type { MenuEntry, MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import type { KeyDeps } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import { enTexts } from "../../../src/text/en";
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

// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
/** The band's six keys tracks, 「1 ピアノ」 selected. */
function band(): FakeState {
  const s = scene("tracks6");
  s.song.playTarget = s.song.tracks[0]!.id;
  s.song.keysTarget = s.song.tracks[0]!.id;
  return s;
}
const rows = (entries: MenuEntry[]) => entries.filter((e): e is MenuRow => e.kind === "row");
const listRows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
/** The fake after `command`, as the screen would have it. */
function after(state: FakeState, command: Command): FakeState {
  const next = structuredClone(state);
  for (const change of reduceKeysIn(state, command) ?? []) Object.assign(next, { [change.section]: change.value });
  return next;
}
const lit = (s: FakeState) => s.song.tracks.filter((x) => armOn(s.song, x)).map((x) => x.number);

describe("the ● of the keys tracks", () => {
  it("is the keys target's and a press selects the track, until one is set by hand", () => {
    const s = band();
    const [piano, second] = s.song.tracks;
    expect(armsByHand(s.song)).toBe(false);
    expect(lit(s)).toEqual([1]);
    expect(armCommand(s.song, second!, false)).toEqual({ type: "selectTrack", track: second!.id, fromArm: true });
    // With Shift it is set by hand.
    expect(armCommand(s.song, second!, true)).toEqual({ type: "toggleKeysArm", track: second!.id });
    expect(showsKeysFrom(piano!)).toBe(false);
  });

  it("the first one set by hand keeps the keys target's, and from then on every ● is a switch", () => {
    let s = band();
    const [piano, second, third] = s.song.tracks;
    s = after(s, { type: "toggleKeysArm", track: third!.id });
    expect(lit(s)).toEqual([1, 3]);
    expect(s.song.tracks[0]!.keysIn).toEqual({ armed: true, byHand: true, from: null, fromName: null, fromReady: true });
    expect(armCommand(s.song, second!, false)).toEqual({ type: "toggleKeysArm", track: second!.id });
    // Selecting another track moves none.
    s.song.playTarget = second!.id;
    s.song.keysTarget = second!.id;
    expect(lit(s)).toEqual([1, 3]);
    s = after(s, { type: "toggleKeysArm", track: piano!.id });
    expect(lit(s)).toEqual([3]);
    // The last one taken away: the ● is the keys target's again.
    s = after(s, { type: "toggleKeysArm", track: third!.id });
    expect(armsByHand(s.song)).toBe(false);
    expect(lit(s)).toEqual([2]);
    expect(s.song.undoCount).toBe(band().song.undoCount);
  });

  it("a vocal track's stays a switch of its own, and nothing changes while recording", () => {
    const s = scene("r14R1");
    const vocal = s.song.tracks.find((x) => x.kind.kind === "vocal")!;
    expect(armCommand(s.song, vocal, false)).toEqual({ type: "toggleVocalArm", track: vocal.id });
    expect(armCommand(s.song, vocal, true)).toEqual({ type: "toggleVocalArm", track: vocal.id });
    expect(lit(s)).toEqual([1, 3, 6]);
    const busy = scene("r14R1Rec");
    expect(reduceKeysIn(busy, { type: "toggleKeysArm", track: busy.song.tracks[1]!.id })).toEqual([]);
    expect(reduceKeysIn(busy, { type: "setKeysFrom", track: busy.song.tracks[0]!.id, keyboard: null })).toEqual([]);
    expect(reduceKeysIn(s, { type: "toggleKeysArm", track: vocal.id })).toEqual([]);
  });

  it("a ninth one is refused with a line", () => {
    let s = band();
    const base = s.song.tracks[0]!;
    s.song.tracks = Array.from({ length: 10 }, (_, i) => ({ ...structuredClone(base), id: 500 + i, number: i + 1 }));
    s.song.keysTarget = 500;
    for (let i = 1; i < 8; i++) s = after(s, { type: "toggleKeysArm", track: 500 + i });
    expect(lit(s)).toHaveLength(8);
    const message: StatusMessage = { id: "tooManyArmedKeys", max: 8 };
    expect(reduceKeysIn(s, { type: "toggleKeysArm", track: 509 })).toEqual([{ section: "status", value: { message } }]);
  });
});

describe("「受ける鍵盤」 of a keys track", () => {
  it("lists every keyboard plugged in, not the PC keyboard, and sends one intent", () => {
    const s = scene("r14R1");
    const [piano, other] = s.song.tracks;
    const list = s.keyboards.list;
    const sent: Command[] = [];
    const found = rows(keysFromRows(piano!, list, false, (c) => void sent.push(c)));
    expect(found.map((r) => [r.text ?? t(r.label), r.checked, r.usable])).toEqual([
      ["すべての鍵盤", false, true],
      ["Keystation 49 MK3", true, true],
      ["microKEY2-37", false, true],
    ]);
    found[1]!.run();
    expect(sent).toEqual([]);
    found[2]!.run();
    found[0]!.run();
    expect(sent).toEqual([
      { type: "setKeysFrom", track: piano!.id, keyboard: list[1]!.id },
      { type: "setKeysFrom", track: piano!.id, keyboard: null },
    ]);
    const typed = { id: "typed", name: "パソコンのキーボード", portName: "", address: "" };
    expect(keyboardsToTake([...list, typed])).toEqual(list);
    // A keyboard that is not plugged in stays in the list, checked, and cannot be pressed.
    const missing = rows(keysFromRows(other!, list, false, () => {}));
    expect(missing.map((r) => [r.text ?? t(r.label), r.checked, r.usable]).at(-1)).toEqual(["KeyLab 61（つながっていません）", true, false]);
    expect(rows(keysFromRows(piano!, list, true, () => {})).every((r) => !r.usable)).toBe(true);
  });

  it("the head names the keyboard once it matters, and two keyboards of one name are told apart", () => {
    const s = scene("r14R1");
    const [piano, other, third, fourth] = s.song.tracks;
    const list = s.keyboards.list;
    expect([piano, other, third, fourth].map((x) => showsKeysFrom(x!))).toEqual([true, true, true, false]);
    expect([piano, other, third].map((x) => keysFromText(x!, list))).toEqual(["Keystation 49 MK3", "KeyLab 61", "microKEY2-37"]);
    expect(other!.keysIn!.fromReady).toBe(false);
    const twin = { ...list[0]!, id: "kb-9", address: "40:0" };
    expect(keyboardLabel(list[0]!, [...list, twin])).toBe("Keystation 49 MK3（24:0）");
    expect(keyboardLabel(list[1]!, [...list, twin])).toBe("microKEY2-37");
    // A track with its ● set by hand that takes every keyboard says so.
    const all = after(band(), { type: "toggleKeysArm", track: band().song.tracks[2]!.id });
    expect(keysFromText(all.song.tracks[2]!, all.keyboards.list)).toBe("すべての鍵盤");
  });

  it("is kept by the fake with the keyboard's name, and marks the song as changed", () => {
    const s = scene("r14R1");
    const fourth = s.song.tracks[3]!;
    const next = after(s, { type: "setKeysFrom", track: fourth.id, keyboard: "kb-2" });
    expect(next.song.tracks[3]!.keysIn).toEqual({ armed: false, byHand: false, from: "kb-2", fromName: "microKEY2-37", fromReady: true });
    expect(next.song.file).toBe("changed");
    expect(lit(next)).toEqual([1, 3, 6]);
    expect(reduceKeysIn(next, { type: "setKeysFrom", track: fourth.id, keyboard: "kb-2" })).toEqual([]);
  });
});

describe("the track heads", () => {
  it("show each lit ● and the keyboard of the tracks that have one; Shift and a press sets a ● by hand", () => {
    const s = scene("r14R1");
    show(TrackHeads, s);
    const arms = [...target.querySelectorAll<HTMLElement>('[data-test="track-arm"]')];
    expect(arms.map((a) => a.getAttribute("aria-pressed"))).toEqual(["true", "false", "true", "false", "false", "true"]);
    const from = [...target.querySelectorAll<HTMLElement>('[data-test="track-keys-from"]')];
    expect(from.map(text)).toEqual(["Keystation 49 MK3 ▾", "KeyLab 61 ▾", "microKEY2-37 ▾"]);
    expect(from.map((f) => f.classList.contains("missing"))).toEqual([false, true, false]);
    arms[1]!.click();
    expect(app.sent.at(-1)).toEqual({ type: "toggleKeysArm", track: s.song.tracks[1]!.id });

    const plain = band();
    show(TrackHeads, plain);
    expect(target.querySelector('[data-test="track-keys-from"]')).toBeNull();
    const second = target.querySelectorAll<HTMLElement>('[data-test="track-arm"]')[1]!;
    second.click();
    expect(app.sent.at(-1)).toEqual({ type: "selectTrack", track: plain.song.tracks[1]!.id, fromArm: true });
    second.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    expect(app.sent.at(-1)).toEqual({ type: "toggleKeysArm", track: plain.song.tracks[1]!.id });
  });
});

describe("the menus", () => {
  it("a keys track's list has 「ほかのトラックといっしょに録る」 and 「受ける鍵盤 ▸」 after 「録音待機」; a vocal track's has not", () => {
    const s = scene("r14R1");
    const sent: Command[] = [];
    const [piano, other] = s.song.tracks;
    const menu = rows(trackContextMenu(s, other!, false, (c) => void sent.push(c), (k) => k));
    const at = menu.findIndex((r) => r.label === "menu.arm");
    expect(menu.slice(at, at + 3).map((r) => [t(r.label), r.checked ?? null])).toEqual([
      ["録音待機", false],
      ["ほかのトラックといっしょに録る", false],
      ["受ける鍵盤", null],
    ]);
    expect(rows(menu[at + 2]!.sub!).map((r) => r.text ?? t(r.label))).toEqual(["すべての鍵盤", "Keystation 49 MK3", "microKEY2-37", "KeyLab 61（つながっていません）"]);
    menu[at]!.run();
    menu[at + 1]!.run();
    expect(sent).toEqual([
      { type: "toggleKeysArm", track: other!.id },
      { type: "toggleKeysArm", track: other!.id },
    ]);
    expect(rows(keysInRows(piano!, s.keyboards.list, false, () => {}))[0]!.checked).toBe(true);
    const vocal = s.song.tracks.find((x) => x.kind.kind === "vocal")!;
    expect(keysInRows(vocal, s.keyboards.list, false, () => {})).toEqual([]);
    const busy = scene("r14R1Rec");
    expect(rows(keysInRows(busy.song.tracks[0]!, busy.keyboards.list, true, () => {})).every((r) => !r.usable)).toBe(true);
  });

  it("「トラック ▸ 録音待機」 is the switch of the selected track once a ● was set by hand", () => {
    const s = scene("r14R1");
    const sent: Command[] = [];
    const track = listRows(topMenus(s, depsOf(s, sent), "other").find((m) => m.label === t("menu.track"))!.entries);
    const at = track.findIndex((r) => r.label === t("menu.arm"));
    expect(track[at]!.checked).toBe(true);
    track[at]!.run!();
    expect(sent).toEqual([{ type: "toggleKeysArm", track: s.song.keysTarget }]);
  });
});

describe("the status line and the arrange", () => {
  it("says how many tracks are recorded to, and that a ninth ● is not set", () => {
    const s = scene("r14R1Rec");
    show(StatusLine, s);
    expect(text(target.querySelector('[data-test="status-left"]') ?? target)).toContain("3 本に録っています ・ 止めるには Space");
    s.status.message = { id: "tooManyArmedKeys", max: 8 };
    show(StatusLine, s);
    expect(text(target)).toContain("いっしょに録れる鍵盤のトラックは 8 本までです。");
  });

  it("the other keys tracks are drawn as clips being recorded, with no waveform", () => {
    const s = scene("r14R1Rec");
    const third = s.song.tracks[2]!.id;
    expect(s.transport.recording?.track).toBe(s.song.keysTarget);
    expect(alsoKeysClips(s.transport.recordingKeys)).toEqual([{ track: third, from: s.transport.recording!.from, take: 1, clip: null, audio: 0, sampleRate: 0, firstFrame: null }]);
  });

  it("every text has its English", () => {
    for (const key of ["menu.armAlso", "menu.keysFrom", "keysIn.all", "keysIn.keyboard", "keysIn.missing", "keysIn.choose", "msg.tooManyArmedKeys", "msg.recordingTracks"] as const) {
      expect(enTexts[key], key).toBeTruthy();
    }
  });
});
