// Keyboard knobs on the screen: 「鍵盤のつまみで動かす」 of the right-click menus, Esc while a knob is awaited,
// 「つまみ：3 つ ▾」 and its list at the right end of the input meter, the wording of a tie, and where the list fits.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, KnobTieName } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { knobTieText } from "../../../src/features/history/stepText";
import KnobTies from "../../../src/features/input/KnobTies.svelte";
import { insertKnob, knobEsc, learnRow, openLearnMenu, pluginKnob } from "../../../src/features/input/learnMenu";
import { closeContextMenu, contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { closeMenu, menuVisible } from "../../../src/parts/menu/openMenu";
import { t } from "../../../src/text";
import { enTexts } from "../../../src/text/en";
import { stepNames } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state);
const busy = (s: AppState): AppState => ({ ...s, transport: { ...s.transport, state: "recording" } });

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
  closeContextMenu();
  if (menuVisible()) closeMenu();
  flushSync();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}

describe("the wording", () => {
  it("quotes the spec and names a tie as 「CC 21 → 2 歌 の音量」", () => {
    expect(t("knob.learn")).toBe("鍵盤のつまみで動かす");
    expect(t("msg.knobLearning")).toBe("鍵盤のつまみを回してください（Esc でやめる）");
    expect(t("knob.count", { count: 3 })).toBe("つまみ：3 つ");
    expect(t("knob.remove")).toBe("外す");
    expect([stepNames.assignKnob.text, stepNames.removeKnob.text]).toEqual(["つまみを割り当てる", "つまみを外す"]);
    const s = scene("r13P5");
    const ctx = { song: s.song, library: s.library };
    const tie: KnobTieName = { channel: 0, cc: 21, strip: { kind: "track", track: { number: 2, name: "歌" } }, what: { kind: "volume" } };
    expect(knobTieText(tie, ctx)).toBe("CC 21 → 2 歌 の音量");
    expect(knobTieText({ ...tie, channel: 1, strip: { kind: "master" } }, ctx)).toBe("CC 21（チャンネル 2） → マスター の音量");
    expect(knobTieText({ ...tie, what: { kind: "send", bus: "a" } }, ctx)).toBe("CC 21 → 2 歌 のセンド A");
    for (const key of ["knob.learn", "msg.knobLearning", "msg.knobTied", "knob.count", "knob.tie", "knob.cc", "knob.ccChannel", "knob.remove"] as const) {
      expect(enTexts[key], key).toBeTruthy();
    }
  });
});

describe("「鍵盤のつまみで動かす」", () => {
  it("is the row of the menu and sends LearnKnob, not while recording", () => {
    const s = scene("r13P5");
    const sent: Command[] = [];
    const target = { kind: "gain", strip: { kind: "master" } } as const;
    const row = learnRow(s, target, (c) => sent.push(c)) as MenuRow;
    expect([t(row.label), row.usable]).toEqual(["鍵盤のつまみで動かす", true]);
    row.run();
    expect(sent).toEqual([{ type: "learnKnob", target }]);
    expect((learnRow(busy(s), target, () => {}) as MenuRow).usable).toBe(false);
  });

  it("opens on a right-click with that row alone", () => {
    app.setState(scene("r13P5"));
    const e = new MouseEvent("contextmenu", { cancelable: true, clientX: 10, clientY: 20 });
    openLearnMenu(e, { kind: "pan", strip: { kind: "track", id: 11 } });
    expect(e.defaultPrevented).toBe(true);
    expect(contextMenu.open?.entries.map((r) => (r.kind === "row" ? t(r.label) : "---"))).toEqual(["鍵盤のつまみで動かす"]);
    closeContextMenu();
    openLearnMenu(new MouseEvent("contextmenu"), null);
    expect(contextMenu.open).toBeNull();
  });

  it("names an insert's parameter by the insert's id, and a plugin's by its place", () => {
    const s = scene("r13P5");
    const reverb = s.song.returns[0].slots[0]!.id;
    const slot = { strip: { kind: "return", bus: "a" }, slot: 0 } as const;
    expect(insertKnob(s, slot, 6)).toEqual({ kind: "insert", strip: slot.strip, insert: reverb, param: 6 });
    expect(insertKnob(s, { ...slot, slot: 3 }, 6)).toBeNull();
    expect(pluginKnob(s, { kind: "instrument", track: 11 }, 9001)).toEqual({ kind: "instrument", track: 11, param: 9001 });
    expect(pluginKnob(s, { kind: "insert", insert: slot }, 2)).toEqual({ kind: "insert", strip: slot.strip, insert: reverb, param: 2 });
  });

  it("is put away by Esc while a knob is awaited", () => {
    const sent: Command[] = [];
    expect(knobEsc(scene("r13P5"), (c) => sent.push(c))).toBe(false);
    expect(knobEsc(scene("r13P5Learning"), (c) => sent.push(c))).toBe(true);
    expect(sent).toEqual([{ type: "cancelKnobLearn" }]);
  });
});

describe("「つまみ：3 つ ▾」", () => {
  it("shows only while the song has knobs, and lists them with 「外す」", () => {
    const s = scene("r13P5");
    show(KnobTies, { ...s, song: { ...s.song, knobTies: [] } });
    expect(target.querySelector('[data-test="knob-ties"]')).toBeNull();
    show(KnobTies, s);
    const button = target.querySelector<HTMLButtonElement>('[data-test="knob-ties"]')!;
    expect(button.textContent).toBe("つまみ：3 つ ▾");
    button.click();
    flushSync();
    const rows = [...document.querySelectorAll('[data-test="knob-row"]')].map((r) => r.querySelector(".name")!.textContent);
    expect(rows).toEqual(["CC 21 → 2 ベース の音量", "CC 22 → A リバーブ のリバーブの「ミックス」", "CC 7（チャンネル 2） → マスター の音量"]);
    document.querySelectorAll<HTMLButtonElement>('[data-test="knob-remove"]')[1]!.click();
    expect(app.sent.at(-1)).toEqual({ type: "removeKnobTie", channel: 0, cc: 22 });
    closeMenu();
    flushSync();
    expect(document.querySelector('[data-test="knob-list"]')).toBeNull();
  });

  it("does not untie while recording", () => {
    show(KnobTies, busy(scene("r13P5")));
    target.querySelector<HTMLButtonElement>('[data-test="knob-ties"]')!.click();
    flushSync();
    const remove = document.querySelector<HTMLButtonElement>('[data-test="knob-remove"]')!;
    expect(remove.getAttribute("aria-disabled")).toBe("true");
    remove.click();
    expect(app.sent).toEqual([]);
  });
});

describe("the fake", () => {
  it("waits for a knob, stops waiting on Esc, and unties as one step", async () => {
    const f = createFakeTransport(fakeScene("r13P5")!.state);
    const send = async (c: Command) => {
      await f.send(c);
      return (await f.snapshot()).state as AppState;
    };
    let now = await send({ type: "learnKnob", target: { kind: "gain", strip: { kind: "master" } } });
    expect(now.keyboards.knobLearning).toEqual({ kind: "gain", strip: { kind: "master" } });
    expect(now.status.message).toEqual({ id: "knobLearning" });
    now = await send({ type: "cancelKnobLearn" });
    expect(now.keyboards.knobLearning).toBeNull();
    const steps = now.song.undoCount;
    now = await send({ type: "removeKnobTie", channel: 0, cc: 21 });
    expect(now.song.knobTies.map((k) => k.name.cc)).toEqual([22, 7]);
    expect(now.song.undoCount).toBe(steps + 1);
  });
});
