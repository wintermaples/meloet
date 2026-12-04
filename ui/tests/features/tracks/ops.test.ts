// The operations of a track's right-click menus done to the selected track (features/tracks/ops.ts): when each can be used,
// and what it sends or opens.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import "../../../src/shell/ops";
import { op, opCtx } from "../../../src/commands/registry";
import { paletteOperations } from "../../../src/commands/palette";
import type { KeyDeps } from "../../../src/commands/keydown";
import { templateBox } from "../../../src/features/tracks/templates.svelte";
import { favoriteBox } from "../../../src/features/plugins/favorites.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

function stateOf(change: (s: AppState) => void = () => {}): AppState {
  const s = structuredClone(fakeScene("empty")!.state);
  change(s);
  return s;
}

/** Runs `id` once on `state` when it can be used; what it sent. */
function run(id: string, state: AppState): { usable: boolean; sent: Command[] } {
  const sent: Command[] = [];
  const deps: KeyDeps = { state: () => state, send: (c) => void sent.push(c), playTick: () => 0, nav: { platform: "Linux" } };
  const c = opCtx(state, deps, "other");
  const o = op(id);
  const usable = o.usable(c);
  if (usable) o.run!(c);
  return { usable, sent };
}

const selected = (s: AppState) => s.song.tracks.find((x) => x.id === s.song.playTarget)!;
const toPlugin = (s: AppState, state: "ready" | "missing" = "ready") =>
  Object.assign(selected(s), { sound: { ...selected(s).sound, kind: "plugin", name: "Surge XT", state } });

beforeEach(() => {
  app.reset();
  templateBox.open = null;
  favoriteBox.open = null;
});

describe("the operations of a track's menus on the selected track", () => {
  it("「雛形として残す…」 opens the template box for the selected track; nothing with no track selected", () => {
    const state = stateOf();
    expect(run("tracks.keepTemplate", state).usable).toBe(true);
    expect(templateBox.open?.from).toEqual({ kind: "track", track: state.song.playTarget });
    expect(templateBox.open?.start).toBe(selected(state).name);
    templateBox.open = null;
    expect(run("tracks.keepTemplate", stateOf((s) => (s.song.playTarget = null))).usable).toBe(false);
    expect(templateBox.open).toBeNull();
  });

  it("「音源を入れかえる…」 opens the shelf to replace the selected keys track's sound; not while recording", () => {
    const state = stateOf();
    expect(run("track.replaceSound", state)).toEqual({ usable: true, sent: [{ type: "openShelf", mode: { kind: "replace", track: state.song.playTarget } }] });
    expect(run("track.replaceSound", stateOf((s) => (s.transport.state = "recording"))).usable).toBe(false);
    expect(run("track.replaceSound", stateOf((s) => (s.song.playTarget = null))).usable).toBe(false);
  });

  it("「音源を入れかえる…」 cannot be used on a frozen track: core takes no new sound for it", () => {
    const frozen = (state: "frozen" | "preparing" | "standIn") =>
      stateOf((s) => (selected(s).freeze = { state, percent: null, standIn: state === "standIn" ? "overload" : null, blocked: null, packed: false }));
    expect(run("track.replaceSound", frozen("frozen"))).toEqual({ usable: false, sent: [] });
    expect(run("track.replaceSound", frozen("preparing")).usable).toBe(false);
    expect(run("track.replaceSound", frozen("standIn")).usable).toBe(true);
  });

  it("「設定ごとお気に入りに…」 keeps the selected track's plugin instrument; not a built-in sound or a plugin not found", () => {
    expect(run("favorite.keep", stateOf()).usable).toBe(false);
    const state = stateOf((s) => toPlugin(s));
    expect(run("favorite.keep", state).usable).toBe(true);
    expect(favoriteBox.open).toMatchObject({ kind: "keep", slot: { kind: "instrument", track: state.song.playTarget }, plugin: "Surge XT" });
    expect(run("favorite.keep", stateOf((s) => toPlugin(s, "missing"))).usable).toBe(false);
  });

  it("are in the command palette under 「選んだトラック」", () => {
    const state = stateOf();
    const deps: KeyDeps = { state: () => state, send: () => {}, playTick: () => 0, nav: { platform: "Linux" } };
    const rows = paletteOperations(state, deps, "other").filter((r) => ["tracks.keepTemplate", "track.replaceSound", "favorite.keep"].includes(r.id));
    expect(rows.map((r) => [r.id, r.label, r.where])).toEqual([
      ["tracks.keepTemplate", "雛形として残す…", "選んだトラック"],
      ["track.replaceSound", "音源を入れかえる…", "選んだトラック"],
      ["favorite.keep", "設定ごとお気に入りに…", "選んだトラック"],
    ]);
  });
});
