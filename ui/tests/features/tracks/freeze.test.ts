// 「フリーズ」. The ❄ of the track heads as Rust's `TrackView.freeze` says it (lit, standing in, being made, disabled),
// what a press sends, the words of the status line and the steps, and the fake's copy of the rules.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, FreezeView, TrackView } from "../../../src/bridge";
import { createFakeTransport, fakeScene, type FakeState } from "../../../scenes/fake";
import { freezeButton } from "../../../src/features/tracks/freeze";
import TrackHeads from "../../../src/features/tracks/TrackHeads.svelte";
import { stepNameText, t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (): AppState => fakeScene("r14M7")!.state;
const view = (over: Partial<FreezeView>): FreezeView => ({ state: "off", percent: null, standIn: null, blocked: null, packed: false, ...over });
const track = (freeze: FreezeView | null): TrackView => ({ ...scene().song.tracks[0]!, id: 7, freeze });

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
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
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(TrackHeads, { target });
  flushSync();
}
const buttons = () => [...target.querySelectorAll<HTMLElement>('[data-test="track-freeze"]')];

describe("the ❄ as a button", () => {
  it("a vocal track has none", () => {
    expect(freezeButton(track(null), false)).toBeNull();
  });

  it("off: a press freezes; while counting in or recording it sends nothing", () => {
    const off = freezeButton(track(view({})), false)!;
    expect(off).toMatchObject({ on: false, standIn: false, preparing: false, tip: t("freeze.tip.off") });
    expect(off.command).toEqual({ type: "setFrozen", track: 7, on: true });
    expect(freezeButton(track(view({})), true)!.command).toBeNull();
  });

  it("a track that cannot be frozen says why and sends nothing", () => {
    for (const blocked of ["nothing", "keyed"] as const) {
      const b = freezeButton(track(view({ blocked })), false)!;
      expect(b.command).toBeNull();
      expect(b.tip).toBe(t(`freeze.blocked.${blocked}`));
    }
  });

  it("frozen and being made are lit, and a press thaws", () => {
    const frozen = freezeButton(track(view({ state: "frozen" })), false)!;
    expect(frozen).toMatchObject({ on: true, preparing: false, tip: t("freeze.tip.frozen") });
    expect(frozen.command).toEqual({ type: "setFrozen", track: 7, on: false });
    const made = freezeButton(track(view({ state: "preparing", percent: 40 })), false)!;
    expect(made).toMatchObject({ on: true, preparing: true, tip: t("freeze.tip.preparing", { percent: 40 }) });
    expect(made.tip).toContain("40%");
    expect(made.command).toEqual({ type: "setFrozen", track: 7, on: false });
    expect(freezeButton(track(view({ state: "preparing" })), false)!.tip).toBe(t("freeze.tip.waiting"));
  });

  it("standing in is not lit, says why, and a press brings the plugins back, also while recording", () => {
    const pc = freezeButton(track(view({ state: "standIn", standIn: "overload" })), true)!;
    expect(pc).toMatchObject({ on: false, standIn: true, tip: t("freeze.tip.standInOverload") });
    expect(pc.command).toEqual({ type: "endStandIn", track: 7 });
    const plugin = freezeButton(track(view({ state: "standIn", standIn: "pluginDown" })), false)!;
    expect(plugin.tip).toBe(t("freeze.tip.standInPlugin"));
  });
});

describe("the track heads", () => {
  it("show a ❄ on every keys track, lit, standing in or disabled as Rust says", () => {
    const state = scene();
    show(state);
    const keys = state.song.tracks.filter((x) => x.kind.kind === "keys");
    const all = buttons();
    expect(all.length).toBe(keys.length);
    expect(all.every((b) => b.textContent === "❄" && b.getAttribute("aria-label") === t("arrange.freeze"))).toBe(true);
    const [frozen, made, standIn] = all;
    expect(frozen!.classList.contains("on")).toBe(true);
    expect(frozen!.getAttribute("aria-pressed")).toBe("true");
    expect(made!.classList.contains("on")).toBe(true);
    expect(made!.getAttribute("aria-busy")).toBe("true");
    expect(standIn!.classList.contains("stand-in")).toBe(true);
    expect(standIn!.classList.contains("on")).toBe(false);
    // A track with no clip: shown, and disabled.
    const blocked = keys.findIndex((x) => x.freeze?.blocked === "nothing");
    if (blocked >= 0) expect(all[blocked]!.getAttribute("aria-disabled")).toBe("true");
  });

  it("a press sends what the button says", () => {
    const state = scene();
    show(state);
    const [frozen, , standIn] = buttons();
    const [first, , third] = state.song.tracks;
    frozen!.click();
    standIn!.click();
    expect(app.sent).toEqual([
      { type: "setFrozen", track: first!.id, on: false },
      { type: "endStandIn", track: third!.id },
    ] satisfies Command[]);
  });
});

describe("the words", () => {
  it("the steps", () => {
    expect(stepNameText("freeze")).toBe("フリーズ");
    expect(stepNameText("unfreeze")).toBe("フリーズをとく");
  });

  it("the status line of the scene says what stands in", () => {
    expect(scene().status.message).toEqual({ id: "stoodIn", count: 1, why: "overload" });
    expect(t("msg.stoodInOverload", { count: 1 })).toContain("1 本");
    expect(t("msg.frozenTrack", { track: "2 ベース" })).toContain("2 ベース はフリーズ中");
  });
});

describe("the fake", () => {
  async function fake(): Promise<{ state: () => AppState; send: (c: Command) => Promise<void> }> {
    const transport = createFakeTransport(scene() as FakeState);
    let state = (await transport.snapshot()).state;
    const send = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    return { state: () => state, send };
  }

  it("thaws, freezes again, ends a stand-in and refuses a track with no clip", async () => {
    const f = await fake();
    const [first, , third] = f.state().song.tracks;
    await f.send({ type: "setFrozen", track: first!.id, on: false });
    expect(f.state().song.tracks[0]!.freeze!.state).toBe("off");
    await f.send({ type: "setFrozen", track: first!.id, on: true });
    expect(f.state().song.tracks[0]!.freeze!.state).toBe("frozen");
    await f.send({ type: "endStandIn", track: third!.id });
    expect(f.state().song.tracks[2]!.freeze!.state).toBe("off");
    const empty = f.state().song.tracks.find((x) => x.freeze?.blocked === "nothing");
    if (empty) {
      await f.send({ type: "setFrozen", track: empty.id, on: true });
      expect(f.state().status.message).toEqual({ id: "freezeBlocked", why: "nothing" });
    }
    const vocal = f.state().song.tracks.find((x) => x.kind.kind === "vocal")!;
    expect(vocal.freeze).toBeNull();
  });
});
