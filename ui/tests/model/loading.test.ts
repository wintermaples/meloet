// What is still loading (model/loading.ts): the song's plugins whose state is loading, the wait for the startup commands,
// the words of a startup command's state and the typed wait.
import { describe, expect, it } from "vitest";
import { fakeScene } from "../../scenes";
import type { AppState, InsertView } from "../../src/bridge";
import { loadingPlugins, readWaitS, somethingLoading, startupStateText, startupWaitLeft } from "../../src/model/loading";

const scene = (name: string): AppState => structuredClone(fakeScene(name)!.state);
const plugin = (name: string, state: "ready" | "loading" | "stopped" | "missing"): InsertView => ({
  id: name.length,
  effect: { kind: "plugin", key: `lv2:${name}`, name, format: "lv2", state },
  bypassed: false,
  key: null,
});

describe("the song's plugins still loading", () => {
  it("a track's instrument plugin that is loading", () => {
    const s = scene("startupCommands");
    const surge = s.song.tracks.find((t) => t.name === "Surge XT")!;
    expect(loadingPlugins(s.song)).toEqual([{ name: "Surge XT", slot: { kind: "instrument", track: surge.id } }]);
  });

  it("inserts of tracks, returns, the master and folders, in that order; ready, stopped and missing ones are not loading", () => {
    const s = scene("startupCommands");
    const surge = s.song.tracks.find((t) => t.name === "Surge XT")!;
    if (surge.sound.kind === "plugin") surge.sound.state = "ready";
    const piano = s.song.tracks[0]!;
    piano.slots = [plugin("Old Ready", "ready"), plugin("ZamComp", "loading"), plugin("Gone", "missing"), plugin("Stuck", "stopped")];
    s.song.returns[0]!.slots = [null, null, plugin("Dragonfly", "loading"), null];
    s.song.master.slots = [plugin("Limiter X", "loading"), null, null, null];
    s.song.folders = [{ id: 9, name: "リズム", tracks: [], folded: false, muted: false, soloed: false, gainDb: 0, pan: 0, slots: [null, plugin("Bus Glue", "loading"), null, null], output: { kind: "master" }, outputBlocked: [] } as never];
    expect(loadingPlugins(s.song)).toEqual([
      { name: "ZamComp", slot: { kind: "insert", insert: { strip: { kind: "track", id: piano.id }, slot: 1 } } },
      { name: "Dragonfly", slot: { kind: "insert", insert: { strip: { kind: "return", bus: s.song.returns[0]!.bus }, slot: 2 } } },
      { name: "Limiter X", slot: { kind: "insert", insert: { strip: { kind: "master" }, slot: 0 } } },
      { name: "Bus Glue", slot: { kind: "insert", insert: { strip: { kind: "folder", id: 9 }, slot: 1 } } },
    ]);
  });

  it("something is going on: a plugin loading, a running scan, or a wait; a new song has none of them", () => {
    const quiet = scene("empty");
    expect(somethingLoading(quiet.song, quiet.plugins)).toBe(false);
    const scanning = scene("empty");
    scanning.plugins.scan = { state: "running", done: 1, total: 4 };
    expect(somethingLoading(scanning.song, scanning.plugins)).toBe(true);
    const waiting = scene("empty");
    waiting.plugins.startupWaitUntilUs = 5_000_000;
    expect(somethingLoading(waiting.song, waiting.plugins)).toBe(true);
    const s = scene("startupCommands");
    s.plugins.scan = { state: "idle" };
    expect(somethingLoading(s.song, s.plugins)).toBe(true);
  });
});

describe("the wait for the startup commands", () => {
  it("seconds left, rounded up, never below 0; null when nothing waits", () => {
    const p = scene("startupWait").plugins;
    expect(startupWaitLeft(p, 0)).toBe(8);
    expect(startupWaitLeft(p, 100_000)).toBe(8);
    expect(startupWaitLeft(p, 1_000_000)).toBe(7);
    expect(startupWaitLeft(p, 7_999_999)).toBe(1);
    expect(startupWaitLeft(p, 9_000_000)).toBe(0);
    expect(startupWaitLeft(scene("startupCommands").plugins, 0)).toBeNull();
  });
});

describe("a startup command's state and the typed wait", () => {
  it("the words of each state", () => {
    expect(startupStateText({ kind: "notStarted" })).toBe("まだ動かしていません");
    expect(startupStateText({ kind: "running" })).toBe("動いています");
    expect(startupStateText({ kind: "ended", code: 1 })).toBe("終わりました（コード 1）");
    expect(startupStateText({ kind: "ended", code: null })).toBe("終わりました");
    expect(startupStateText({ kind: "startFailed", reason: "No such file or directory" })).toBe("動かせませんでした ・ No such file or directory");
    expect(startupStateText({ kind: "unsupported" })).toBe("この PC では動かせません");
  });

  it("whole seconds, with 「秒」 or full-width digits too; out of range is read (the field decides the end); anything else is not", () => {
    expect([readWaitS("10"), readWaitS(" 5 秒"), readWaitS("１２"), readWaitS("500")]).toEqual([10, 5, 12, 500]);
    expect([readWaitS(""), readWaitS("1.5"), readWaitS("-3"), readWaitS("abc")]).toEqual([null, null, null, null]);
  });
});
