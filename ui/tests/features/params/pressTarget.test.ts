// What an action in the params panel acts on is taken when it begins: a drag, a wheel turn made a step later, a typed
// box or an open list ends on what it began on, or ends with nothing, when the chosen item changes meanwhile (undo brings
// its own selection back, the AI link changes it at any time).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, SelectedInsert } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { bandAt, wheelWidth, xOf, yOf } from "../../../src/model/eq";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import ParamsPanel from "../../../src/features/params/ParamsPanel.svelte";
import RightRail from "../../../src/shell/RightRail.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  contextMenu.open = null;
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => {
    f(0);
    return 0;
  });
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const scene = (name: string): FakeState => structuredClone(fakeScene(name)!.state) as FakeState;
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
function pointer(el: Element, type: string, clientX: number, clientY = 0): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0, buttons: type === "pointerup" ? 0 : 1 }));
  flushSync();
}
function box(el: HTMLElement, width: number, height: number): void {
  el.getBoundingClientRect = () => new DOMRect(0, 0, width, height);
}
/** The same effect, now chosen in another slot (undo brought that selection back). */
function otherInsert(s: AppState): AppState {
  const selected = { ...s.params.selected, insert: { strip: { kind: "track", id: 999 }, slot: 3 } } as AppState["params"]["selected"];
  return { ...s, params: { ...s.params, selected } };
}
const of = (type: Command["type"]) => app.sent.filter((c) => c.type === type);

describe("the built-in EQ", () => {
  function graph(): { s: AppState; sel: SelectedInsert; hit: HTMLElement } {
    const s = scene("r14M5") as AppState;
    app.setState(s);
    mounted = mount(RightRail, { target });
    flushSync();
    box(q('[data-test="eq-graph"] .graph')!, 300, 144);
    return { s, sel: s.params.selected as SelectedInsert, hit: q('[data-test="eq-hit"]')! };
  }

  it("a wheel turn is made a step on the EQ it turned, also when another EQ is chosen before the step", () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { s, sel, hit } = graph();
    const p = bandAt(sel.values, 1);
    hit.dispatchEvent(new WheelEvent("wheel", { clientX: xOf(p.freq, 300), clientY: yOf(p.gain, 144), deltaY: -100, bubbles: true, cancelable: true }));
    flushSync();
    app.setState(otherInsert(s));
    flushSync();
    vi.advanceTimersByTime(1100);
    flushSync();
    const steps = of("setEqBand").filter((c) => c.type === "setEqBand" && c.commit);
    expect(steps).toEqual([{ type: "setEqBand", insert: sel.insert, band: 1, freq: p.freq, gain: p.gain, width: wheelWidth(p.width, true), commit: true }]);
  });

  it("a point dragged while another EQ is chosen is not made a step on that EQ: the drag ends, and what was heard is taken back", () => {
    const { s, sel, hit } = graph();
    const p = bandAt(sel.values, 1);
    pointer(hit, "pointerdown", xOf(p.freq, 300), yOf(p.gain, 144));
    pointer(hit, "pointermove", xOf(p.freq, 300) + 30, yOf(p.gain, 144) - 20);
    expect(of("setEqBand").at(-1)).toMatchObject({ insert: sel.insert, commit: false });
    app.setState(otherInsert(s));
    flushSync();
    pointer(document.body, "pointerup", xOf(p.freq, 300) + 30, yOf(p.gain, 144) - 20);
    expect(of("setEqBand").filter((c) => c.type === "setEqBand" && c.commit)).toEqual([]);
    expect(of("cancelMixPreview")).toHaveLength(1);
  });
});

describe("a parameter row of a built-in effect", () => {
  it("a drag is not made a step on the insert chosen during it: the drag ends, and what was heard is taken back", () => {
    const s = scene("mixer") as AppState;
    app.setState(s);
    mounted = mount(RightRail, { target });
    flushSync();
    const slider = [...target.querySelectorAll<HTMLElement>("[data-test=param-slider]")][1]!;
    box(slider, 100, 12);
    pointer(slider, "pointerdown", 30);
    pointer(slider, "pointermove", 40);
    app.setState(otherInsert(s));
    flushSync();
    pointer(document.body, "pointerup", 50);
    const steps = of("setParam").filter((c) => c.type === "setParam" && c.commit);
    expect(steps).toEqual([]);
    expect(of("cancelMixPreview")).toHaveLength(1);
  });
});

describe("the chosen clip panel", () => {
  /** The scene stretch with a second audio clip 71 (gain −6, semitones 0) after clip 70. */
  function twoClips(): FakeState {
    const s = scene("stretch");
    const track = s.song.tracks.find((tr) => tr.id === 16)!;
    const a = track.clips.find((c) => c.id === 70)!;
    const b = structuredClone(a);
    b.id = 71;
    b.audio!.gainDb = -6;
    b.audio!.stretch!.semitones = 0;
    b.start = a.end;
    b.end = a.end + (a.end - a.start);
    track.clips.push(b);
    return s;
  }
  const choose = (s: FakeState, clip: number): AppState => {
    const next = structuredClone(s);
    if (next.params.selected?.kind === "clip") next.params.selected.clip = clip;
    return next as AppState;
  };

  it("a value typed for one clip is not sent to the clip chosen while the box is open: the box closes", () => {
    const s = twoClips();
    app.setState(s as AppState);
    mounted = mount(ParamsPanel, { target, props: { onfold: () => {} } });
    flushSync();
    q('[data-test="clip-value-gainDb"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    q('[data-test="param-input"]')!.setAttribute("value", "3");
    (q('[data-test="param-input"]') as HTMLInputElement).value = "3";
    app.setState(choose(s, 71));
    flushSync();
    q('[data-test="param-input"]')?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(q('[data-test="param-input"]')).toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("a pitch drag begun on one clip is not made a step on the clip chosen during it", () => {
    const s = twoClips();
    app.setState(s as AppState);
    mounted = mount(ParamsPanel, { target, props: { onfold: () => {} } });
    flushSync();
    const semis = q('[data-test="clip-value-semitones"]')!;
    pointer(semis, "pointerdown", 0, 100);
    pointer(semis, "pointermove", 0, 100 - 3 * 8);
    app.setState(choose(s, 71));
    flushSync();
    pointer(q('[data-test="clip-value-semitones"]')!, "pointerup", 0, 100 - 3 * 8);
    expect(of("setClipStretch")).toEqual([]);
  });
});

describe("the sound of the song's audio", () => {
  /** The scene r14E4Keys with a second track playing a copy of the sound, and the first one chosen. */
  function twoSamplers(): FakeState {
    const s = scene("r14E4Keys");
    const first = s.song.tracks.find((tr) => tr.sound.kind === "sampler")!;
    s.song.tracks.push({ ...structuredClone(first), id: 900, number: s.song.tracks.length + 1 });
    s.params = { selected: { kind: "sound", track: first.id, sound: first.sound, knobs: null } as never, clips: null };
    return s;
  }

  it("a row dragged while another track's sound is chosen is not made a step on that sound", () => {
    const s = twoSamplers();
    app.setState(s as AppState);
    mounted = mount(ParamsPanel, { target, props: { onfold: () => {} } });
    flushSync();
    const bar = q('[data-test="sampler-row-start"] [role="slider"]')!;
    box(bar, 100, 12);
    pointer(bar, "pointerdown", 30);
    pointer(bar, "pointermove", 60);
    const next = structuredClone(s);
    (next.params.selected as { track: number }).track = 900;
    app.setState(next as AppState);
    flushSync();
    pointer(document.body, "pointerup", 60);
    expect(of("setSamplerKeys")).toEqual([]);
  });
});

describe("「何の音で下げるか」", () => {
  const rows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");

  it("a row of the list opened for one effect sets that effect's key, also when another is chosen before it is pressed", () => {
    const s = scene("r13P2") as AppState;
    const sel = s.params.selected as SelectedInsert;
    app.setState(s);
    mounted = mount(RightRail, { target });
    flushSync();
    q('[data-test="param-key-button"]')!.click();
    flushSync();
    app.setState(otherInsert(s));
    flushSync();
    rows()[0]!.run();
    expect(app.sent).toEqual([{ type: "setKey", insert: sel.insert, source: null }]);
  });

  it("a row of the list does nothing once another effect is in that slot", () => {
    const s = scene("r13P2") as AppState;
    const sel = s.params.selected as SelectedInsert;
    app.setState(s);
    mounted = mount(RightRail, { target });
    flushSync();
    q('[data-test="param-key-button"]')!.click();
    flushSync();
    const next = structuredClone(s) as FakeState;
    const strip = sel.insert.strip as { kind: "track"; id: number };
    const tr = next.song.tracks.find((x) => x.id === strip.id)!;
    tr.slots[sel.insert.slot] = { ...tr.slots[sel.insert.slot]!, id: 9999 };
    app.setState(otherInsert(next as AppState));
    flushSync();
    rows()[0]!.run();
    expect(app.sent).toEqual([]);
  });
});
