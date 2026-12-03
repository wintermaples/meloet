// The operations of a clip's right-click menu done to the chosen clips (features/arrange/ops.ts): when each can be used, and
// what it sends or opens.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, AudioClipView, ClipView, Command } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import "../../../src/shell/ops";
import { op, opCtx } from "../../../src/commands/registry";
import { paletteOperations } from "../../../src/commands/palette";
import type { KeyDeps } from "../../../src/commands/keydown";
import { compBand } from "../../../src/state/compState.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const depsOf = (state: AppState, sent: Command[] = []): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), playTick: () => 0, nav: { platform: "Linux" } });

/** A song whose first clip is chosen; `audio`: that clip is an audio clip with `takes` takes. */
function stateOf(how: { audio?: boolean; takes?: number; comped?: boolean; change?: (s: AppState) => void } = {}): { state: AppState; clip: ClipView } {
  const s = structuredClone(fakeScene("arrangeSelect")!.state);
  const clip = s.song.tracks.flatMap((x) => x.clips)[0]!;
  if (how.audio) {
    clip.audio = { takes: Array.from({ length: how.takes ?? 1 }, (_, i) => ({ takeId: 900 + i })) } as unknown as AudioClipView;
    if (how.comped) clip.comp = [{ take: 900 }] as unknown as ClipView["comp"];
  }
  s.arrange = { ...s.arrange, selectedClips: [clip.id], selectedClip: clip.id };
  how.change?.(s);
  return { state: s, clip };
}

function run(id: string, state: AppState): { usable: boolean; sent: Command[] } {
  const sent: Command[] = [];
  const c = opCtx(state, depsOf(state, sent), "other");
  const o = op(id);
  const usable = o.usable(c);
  if (usable) o.run!(c);
  return { usable, sent };
}

beforeEach(() => {
  app.reset();
  compBand.clip = null;
});

describe("the operations of a clip's menu on the chosen clip", () => {
  it("「ピアノロールでひらく」 opens the piano roll band for a keys clip, and leaves an open band open", () => {
    const { state } = stateOf();
    expect(run("arrange.openInPianoRoll", state)).toEqual({ usable: true, sent: [{ type: "toggleBand", band: "pianoRoll" }] });
    state.workspace.layout.lower = [...state.workspace.layout.lower, { band: "pianoRoll" } as (typeof state.workspace.layout.lower)[number]];
    expect(run("arrange.openInPianoRoll", state)).toEqual({ usable: true, sent: [] });
    expect(run("arrange.openInPianoRoll", stateOf({ audio: true }).state).usable).toBe(false);
    expect(run("arrange.openInPianoRoll", stateOf({ change: (s) => (s.arrange.selectedClip = null) }).state).usable).toBe(false);
  });

  it("「いいとこ取り」 opens and closes the comping band of an audio clip with two takes or more", () => {
    expect(run("menu.comp", stateOf({ audio: true, takes: 1 }).state).usable).toBe(false);
    expect(run("menu.comp", stateOf().state).usable).toBe(false);
    const { state, clip } = stateOf({ audio: true, takes: 2 });
    const c = opCtx(state, depsOf(state), "other");
    expect([op("menu.comp").checked!(c), op("menu.comp").hint!(c)]).toEqual([false, undefined]);
    run("menu.comp", state);
    expect(compBand.clip).toBe(clip.id);
    expect(op("menu.comp").checked!(opCtx(state, depsOf(state), "other"))).toBe(true);
    run("menu.comp", state);
    expect(compBand.clip).toBeNull();
    const one = stateOf({ audio: true, takes: 1 }).state;
    expect(op("menu.comp").hint!(opCtx(one, depsOf(one), "other"))).toBe("comp.needsTakes");
  });

  it("「テイク表」 opens the take table of the chosen audio clip, and closes it when it is that clip's", () => {
    const { state, clip } = stateOf({ audio: true, takes: 2 });
    expect(run("takeTable.open", state)).toEqual({ usable: true, sent: [{ type: "openTakeTable", clip: clip.id }] });
    state.workspace.takeTable = { clip: clip.id } as AppState["workspace"]["takeTable"];
    expect(run("takeTable.open", state)).toEqual({ usable: true, sent: [{ type: "closeTakeTable" }] });
    expect(run("takeTable.open", stateOf({ audio: true, takes: 1 }).state).usable).toBe(false);
  });

  it("「ノリを取り出す」 sends extractGroove for the chosen clip; not while recording", () => {
    const { state, clip } = stateOf();
    expect(run("menu.extractGroove", state)).toEqual({ usable: true, sent: [{ type: "extractGroove", clip: clip.id }] });
    expect(run("menu.extractGroove", stateOf({ change: (s) => (s.transport.state = "recording") }).state).usable).toBe(false);
  });

  it("「音色にする ▸」 makes a sampler of the chosen audio clip, one row per layout; not with 「いいとこ取り」", () => {
    const { state, clip } = stateOf({ audio: true });
    const sent: Command[] = [];
    const rows = op("menu.makeSampler").items!(opCtx(state, depsOf(state, sent), "other"));
    expect(rows.map((r) => r.kind === "row" && [r.label, r.usable])).toEqual([
      ["鍵盤に並べる", true],
      ["音の頭で切る", true],
      ["拍で切る", true],
    ]);
    rows.forEach((r) => r.kind === "row" && r.run!());
    expect(sent).toEqual(["keys", "onsets", "beats"].map((layout) => ({ type: "makeSampler", clip: clip.id, layout })));
    const comped = stateOf({ audio: true, takes: 2, comped: true }).state;
    expect(op("menu.makeSampler").usable(opCtx(comped, depsOf(comped), "other"))).toBe(false);
    const keys = stateOf().state;
    expect(op("menu.makeSampler").usable(opCtx(keys, depsOf(keys), "other"))).toBe(false);
  });

  it("are in the command palette under 「選んだクリップ」", () => {
    const { state } = stateOf({ audio: true, takes: 2 });
    const ids = ["arrange.openInPianoRoll", "menu.comp", "takeTable.open", "menu.extractGroove", "menu.makeSampler/0", "menu.makeSampler/1", "menu.makeSampler/2"];
    const rows = paletteOperations(state, depsOf(state), "other").filter((r) => ids.includes(r.id));
    expect(rows.map((r) => [r.id, r.label, r.where])).toEqual([
      ["arrange.openInPianoRoll", "ピアノロールでひらく", "選んだクリップ"],
      ["menu.comp", "いいとこ取り", "選んだクリップ"],
      ["takeTable.open", "テイク表", "選んだクリップ"],
      ["menu.extractGroove", "ノリを取り出す", "選んだクリップ"],
      ["menu.makeSampler/0", "音色にする ▸ 鍵盤に並べる", "選んだクリップ"],
      ["menu.makeSampler/1", "音色にする ▸ 音の頭で切る", "選んだクリップ"],
      ["menu.makeSampler/2", "音色にする ▸ 拍で切る", "選んだクリップ"],
    ]);
  });
});
