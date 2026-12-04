// 「何の音で下げるか」 at the head of the parameters of a compressor or a gate on a track, its list, and the fake's
// copy of Rust's rules.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, SelectedInsert } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes";
import RightRail from "../../../src/shell/RightRail.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state;
const builtin = (s: AppState) => s.params.selected as SelectedInsert;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  contextMenu.open = null;
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", () => 0);
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  vi.unstubAllGlobals();
});
function show(state: AppState): void {
  app.setState(state);
  mounted = mount(RightRail, { target });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(`[data-test="${sel}"]`);
const rows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");

describe("「何の音で下げるか」 in the params panel", () => {
  it("is the first row of a compressor on a track, and says the track it hears", () => {
    show(scene("r13P2"));
    const list = q("params-list")!;
    const first = list.querySelector('[data-test="param-key"], [data-test="param-row"]');
    expect(first?.getAttribute("data-test")).toBe("param-key");
    expect(text(first!.querySelector("span"))).toBe("何の音で下げるか");
    expect(text(q("param-key-button"))).toBe("3 ドラム ▾");
    expect(q("param-key-button")!.classList.contains("on")).toBe(true);
  });

  it("its list: this track, then every other track; one whose sound comes from this track is disabled", () => {
    show(scene("r13P2"));
    q("param-key-button")!.click();
    flushSync();
    expect(rows().map((r) => r.text ?? "このトラック")).toEqual(["このトラック", "1 ピアノ", "3 ドラム", "4 パッド", "5 シンセ"]);
    expect(rows().map((r) => r.checked)).toEqual([false, false, true, false, false]);
    expect(rows().map((r) => r.usable)).toEqual([true, true, true, false, true]);
    rows()[1]!.run();
    const s = app.current.state!;
    expect(app.sent.at(-1)).toEqual({ type: "setKey", insert: builtin(s).insert, source: s.song.tracks[0]!.id });
    rows()[0]!.run();
    expect(app.sent.at(-1)).toEqual({ type: "setKey", insert: builtin(s).insert, source: null });
  });

  it("is not there for a reverb or a return, and cannot be pressed while recording", () => {
    show(scene("mixer"));
    expect(q("param-key")).toBeNull();
    unmount(mounted!);
    const s = scene("r13P2");
    s.transport.state = "recording";
    show(s);
    expect((q("param-key-button") as HTMLButtonElement).disabled).toBe(true);
  });

  it("the gate of a track has it too, with 「このトラック」", () => {
    show(scene("paramsGate"));
    expect(text(q("param-key-button"))).toBe("このトラック ▾");
    expect(q("param-key-button")!.classList.contains("on")).toBe(false);
  });
});

describe("the fake takes SetKey as Rust", () => {
  it("one step; nothing for a track that would make a loop or for the track itself", async () => {
    const t = createFakeTransport(scene("r13P2"));
    await t.subscribe(
      () => {},
      () => {},
    );
    const now = async () => (await t.snapshot()).state as AppState;
    const send = (command: Command) => t.send(command);
    let s = await now();
    const insert = builtin(s).insert;
    const [piano, bass, , pad] = s.song.tracks;
    const undo = s.song.undoCount;
    await send({ type: "setKey", insert, source: piano!.id });
    s = await now();
    expect(s.song.tracks[1]!.slots[0]!.key).toBe(piano!.id);
    expect(s.song.undoCount).toBe(undo + 1);
    await send({ type: "setKey", insert, source: pad!.id });
    await send({ type: "setKey", insert, source: bass!.id });
    s = await now();
    expect(s.song.tracks[1]!.slots[0]!.key).toBe(piano!.id);
    expect(s.song.undoCount).toBe(undo + 1);
  });
});
