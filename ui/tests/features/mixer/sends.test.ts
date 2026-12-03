// Sends and buses. A return strip and a send row for each return of the song, the switch that takes a send before the fader,
// 「出し先」 of tracks and folders (a way that would bring the sound back cannot be chosen), the meters of the returns after B, the words
// of the steps, and the fake's copy of Rust's rules.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { createFakeTransport, encodeTelemetry, fakeScene, type FakeState } from "../../../scenes/fake";
import { busIndex, freeBus, returnOf, SEND_BUSES, sendsOf } from "../../../src/bridge/sends";
import { decodeTelemetry } from "../../../src/bridge/telemetry";
import { MAX_RETURNS } from "../../../src/bridge/types";
import { laneAddEntries } from "../../../src/features/automation/laneAdd.svelte";
import { Levels } from "../../../src/gl/levels";
import { historyRowText } from "../../../src/features/history/stepText";
import { closeContextMenu, contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { busLetter } from "../../../src/model/mix";
import { outputRows, returnRows, sendRows } from "../../../src/features/mixer/sends";
import { stripName } from "../../../src/model/mix";
import { stepNameText, t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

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
  closeContextMenu();
  vi.unstubAllGlobals();
});
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const qa = (sel: string, within: ParentNode = target) => [...within.querySelectorAll<HTMLElement>(`[data-test="${sel}"]`)];
const strip = (name: string) => target.querySelector<HTMLElement>(`[data-strip="${name}"]`)!;
const rows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");

describe("the letters", () => {
  it("A to H, by their place", () => {
    expect(SEND_BUSES.length).toBe(MAX_RETURNS);
    expect(SEND_BUSES.map(busLetter).join("")).toBe("ABCDEFGH");
    expect(busIndex("a")).toBe(0);
    expect(busIndex("h")).toBe(7);
    expect(sendsOf(-15, null)).toEqual([-15, null, null, null, null, null, null, null]);
  });

  it("the first free letter is the next return's", () => {
    const s = scene("r14M1Mixer");
    expect(s.song.returns.map((r) => r.bus)).toEqual(["a", "b", "c", "d"]);
    expect(freeBus(s.song)).toBe("e");
    expect(returnOf(s.song, "c")?.gainDb).toBe(-6);
    expect(returnOf(s.song, "h")).toBeUndefined();
    expect(freeBus({ returns: SEND_BUSES.map((bus) => ({ ...s.song.returns[0]!, bus })) })).toBeNull();
  });
});

describe("the mixer", () => {
  it("a song with the two returns looks as before: two send rows, no 「出し先」", () => {
    show(MixerStrips, scene("mixer"));
    expect(qa("mixer-strip").map((el) => el.dataset.strip).slice(5)).toEqual(["return-a", "return-b", "master"]);
    expect(qa("mixer-send", strip("track-11")).map((el) => el.dataset.bus)).toEqual(["a", "b"]);
    expect(qa("mixer-out-row")).toEqual([]);
    expect(qa("mixer-add-return").length).toBe(1);
  });

  it("a return strip for each return, and a send row for each on every track", () => {
    show(MixerStrips, scene("r14M1Mixer"));
    expect(qa("mixer-strip").map((el) => el.dataset.strip).slice(5)).toEqual(["folder-901", "folder-902", "return-a", "return-b", "return-c", "return-d", "master"]);
    const piano = strip("track-11");
    expect(qa("mixer-send", piano).map((el) => [el.dataset.bus, el.dataset.db])).toEqual([
      ["a", "-15"],
      ["b", "-inf"],
      ["c", "-9"],
      ["d", "-12"],
    ]);
    expect(text(strip("return-c").querySelector('[data-test="mixer-frame"]'))).toBe("センド C の戻り");
    expect(text(strip("return-d").querySelector('[data-test="mixer-head"]'))).toBe("D");
    // A return, a folder and the master keep the height of the four rows.
    for (const name of ["return-a", "folder-901", "master"]) expect(strip(name).querySelectorAll(".empty-row").length).toBe(4);
  });

  it("the letter of a send is the switch: pressed, the send is taken before the fader", () => {
    show(MixerStrips, scene("r14M1Mixer"));
    const switches = qa("mixer-send-pre", strip("track-11"));
    expect(switches.map((el) => [el.dataset.bus, el.getAttribute("aria-pressed")])).toEqual([
      ["a", "false"],
      ["b", "false"],
      ["c", "false"],
      ["d", "true"],
    ]);
    expect(switches[3]!.classList.contains("pre")).toBe(true);
    expect(switches[0]!.getAttribute("aria-label")).toBe("フェーダーの前から送る");
    switches[0]!.click();
    switches[3]!.click();
    expect(app.sent).toEqual([
      { type: "setSendPre", track: 11, bus: "a", pre: true },
      { type: "setSendPre", track: 11, bus: "d", pre: false },
    ]);
  });

  it("the right-click of a send has both ways, the one in use marked, and the knob row", () => {
    const sent: Command[] = [];
    const list = sendRows(11, "d", true, (c) => sent.push(c)) as MenuRow[];
    expect(list.map((r) => [t(r.label), r.checked])).toEqual([
      ["フェーダーの後から送る", false],
      ["フェーダーの前から送る", true],
    ]);
    list[0]!.run();
    expect(sent).toEqual([{ type: "setSendPre", track: 11, bus: "d", pre: false }]);
    show(MixerStrips, scene("r14M1Mixer"));
    qa("mixer-send", strip("track-11"))[2]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(rows().map((r) => r.label)).toEqual(["mixer.sendPost", "mixer.sendPre", "knob.learn"]);
  });

  it("「＋」 adds a return; at eight it is disabled", () => {
    show(MixerStrips, scene("r14M1Mixer"));
    const add = qa("mixer-add-return")[0]!;
    expect(add.getAttribute("aria-label")).toBe("リターンを足す");
    add.click();
    expect(app.sent).toEqual([{ type: "addReturn" }]);
    const full = scene("r14M1Mixer");
    full.song.returns = SEND_BUSES.map((bus) => ({ ...full.song.returns[0]!, bus }));
    app.reset();
    show(MixerStrips, full);
    expect(qa("mixer-strip").filter((el) => el.dataset.strip?.startsWith("return-")).length).toBe(8);
    const stopped = qa("mixer-add-return")[0]!;
    expect(stopped.getAttribute("aria-disabled")).toBe("true");
    stopped.click();
    expect(app.sent).toEqual([]);
  });

  it("the heading of a return adds and takes away; A and B stay", () => {
    const s = scene("r14M1Mixer");
    const sent: Command[] = [];
    const of = (bus: "a" | "c") => returnRows(s, bus, (c) => sent.push(c)) as MenuRow[];
    expect(of("c").map((r) => [t(r.label), r.usable])).toEqual([
      ["リターンを足す", true],
      ["このリターンを消す", true],
    ]);
    expect(of("a")[1]).toMatchObject({ usable: false, hint: "A と B は消せません" });
    of("c")[1]!.run();
    expect(sent).toEqual([{ type: "removeReturn", bus: "c" }]);
    // Not while counting in or recording.
    const busy = { ...s, transport: { ...s.transport, state: "recording" as const } };
    expect(returnRows(busy, "c", () => {}).every((r) => r.kind === "row" && !r.usable)).toBe(true);
    show(MixerStrips, s);
    qa("mixer-head", strip("return-d"))[0]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect(rows().map((r) => r.label)).toEqual(["mixer.addReturn", "mixer.removeReturn"]);
  });

  it("「出し先」: a track and a folder show where they go, a return and the master keep the row empty", () => {
    show(MixerStrips, scene("r14M1Mixer"));
    const out = (name: string) => qa("mixer-out", strip(name))[0];
    expect(text(out("track-11")!)).toBe("→ リズム");
    expect(out("track-11")!.getAttribute("aria-label")).toBe("出し先 ・ リズム");
    expect(text(out("track-14")!)).toBe("→ うわもの");
    expect(text(out("folder-901")!)).toBe("→ うわもの");
    expect(text(out("folder-902")!)).toBe("→ マスター");
    for (const name of ["return-a", "master"]) {
      expect(qa("mixer-out-row", strip(name)).length).toBe(1);
      expect(out(name)).toBeUndefined();
    }
    out("folder-901")!.click();
    expect(rows().map((r) => [r.text, r.usable, r.checked])).toEqual([
      ["マスター", true, false],
      ["リズム", false, false],
      ["うわもの", true, true],
    ]);
    expect(rows()[1]!.hint).toBe("音がひとまわりして戻ってくるので選べません");
    rows()[0]!.run();
    expect(app.sent).toEqual([{ type: "setFolderOutput", folder: 901, to: { kind: "master" } }]);
  });

  it("a bus cannot go to a bus whose sound comes to it", () => {
    const s = scene("r14M1Mixer");
    // 「リズム」 goes into 「うわもの」: 「うわもの」 can go to neither.
    expect(s.song.folders.map((f) => [f.name, f.output, f.outputBlocked])).toEqual([
      ["リズム", { kind: "folder", id: 902 }, [901]],
      ["うわもの", { kind: "master" }, [901, 902]],
    ]);
    const list = outputRows(s, { kind: "master" }, [901, 902], (to) => ({ type: "setFolderOutput", folder: 902, to }), () => {}) as MenuRow[];
    expect(list.map((r) => r.usable)).toEqual([true, false, false]);
    // A track can go to any of them.
    const track = outputRows(s, { kind: "master" }, [], (to) => ({ type: "setTrackOutput", track: 11, to }), () => {}) as MenuRow[];
    expect(track.map((r) => [r.text, r.usable, r.checked])).toEqual([
      ["マスター", true, true],
      ["リズム", true, false],
      ["うわもの", true, false],
    ]);
  });

  it("a lane can be added for the send to each return of the song", () => {
    const s = scene("r14M1Mixer");
    app.setState(s);
    const names = laneAddEntries(s.song.tracks[0]!, false).flatMap((e) => (e.kind === "row" ? [e.text ?? t(e.label)] : []));
    expect(names.slice(0, 7)).toEqual(["音量", "パン", "ミュート", "センド A", "センド B", "センド C", "センド D"]);
  });
});

describe("the meters", () => {
  it("the returns after B come after the folders, and each has its channel", () => {
    const returns: [number, number][] = [[0.5, 0.5], [0.25, 0.25], [0.125, 0.0625], [1, 0]];
    const bytes = encodeTelemetry({ tracks: [[0.5, 0.5]], folders: [[0.25, 0.125]], returns, referenceSpectrum: new Array(24).fill(9) }, 1, 0, 1);
    const tel = decodeTelemetry(bytes);
    expect(Array.from(tel.returnPeaks)).toEqual([0.5, 0.5, 0.25, 0.25]);
    expect(Array.from(tel.moreReturnPeaks!)).toEqual([0.125, 0.0625, 1, 0]);
    expect(Array.from(tel.folderPeaks!)).toEqual([0.25, 0.125]);
    expect(tel.referenceSpectrum![0]).toBe(9);
    const levels = new Levels();
    levels.onTelemetry(tel, 0);
    expect([0, 1].map((i) => levels.returnChannel(i))).toEqual([2, 4]);
    // After the master, A, B (6), one track (2) and one folder (2).
    expect(levels.returnChannel(2)).toBe(10);
    expect(levels.returnChannel(3)).toBe(12);
    expect(levels.returnChannel(4)).toBe(-1);
    expect(levels.bar(levels.returnChannel(3), 0).length).toBeGreaterThan(levels.bar(levels.returnChannel(2), 0).length);
    expect(levels.bar(levels.returnChannel(2), 0).length).toBeGreaterThan(0);
  });

  it("with the two returns the message is the one of before", () => {
    const plain = encodeTelemetry({ tracks: [[0.5, 0.5]], returns: [[0.5, 0.5], [0.25, 0.25]] }, 1, 0, 1);
    expect(new Uint8Array(plain)[99]).toBe(0);
    expect(decodeTelemetry(plain).moreReturnPeaks!.length).toBe(0);
  });
});

describe("the words", () => {
  it("names a return by its letter and its top effect", () => {
    const s = scene("r14M1Mixer");
    expect(stripName(s.song, { kind: "return", bus: "a" }, s.library)).toBe("A リバーブ");
    expect(stripName(s.song, { kind: "return", bus: "c" }, s.library)).toBe("C");
    // A return that is gone.
    expect(stripName(s.song, { kind: "return", bus: "h" }, s.library)).toBe("H");
  });

  it("the steps and the status lines", () => {
    expect(["addReturn", "removeReturn", "sendBeforeFader", "sendAfterFader", "setOutput"].map((kind) => stepNameText(kind as Parameters<typeof stepNameText>[0]))).toEqual([
      "リターンを足す",
      "リターンを消す",
      "フェーダーの前から送る",
      "フェーダーの後から送る",
      "出し先を変える",
    ]);
    const s = scene("r14M1Mixer");
    const ctx = { song: s.song, library: s.library };
    const row = (name: Parameters<typeof historyRowText>[0]["name"], what: Parameters<typeof historyRowText>[0]["what"]) =>
      historyRowText({ index: 1, step: 1, name, what, place: { kind: "mixer" } }, ctx);
    const track = { number: 3, name: "ドラム" };
    expect(row({ kind: "sendBeforeFader" }, { kind: "sendOf", track, bus: "c" })).toContain("3 ドラム ・ センド C");
    expect(row({ kind: "setOutput" }, { kind: "output", strip: { kind: "track", track }, to: { kind: "folder", folder: { name: "リズム" } } })).toContain("3 ドラム → リズム");
    expect(row({ kind: "setOutput" }, { kind: "output", strip: { kind: "folder", folder: { name: "リズム" } }, to: { kind: "master" } })).toContain("リズム → マスター");
    expect(row({ kind: "addReturn" }, { kind: "strip", strip: { kind: "return", bus: "c" } })).toContain("リターンを足す");
    expect(t("msg.tooManyReturns", { max: MAX_RETURNS })).toBe("リターンは 8 本までなので、これ以上足せません");
    expect(t("msg.outputLoop")).toContain("出し先は変えませんでした");
  });
});

describe("the fake", () => {
  it("adds and takes away returns, puts sends before the fader and chooses outputs as Rust does", async () => {
    const s = scene("r14M1Mixer") as FakeState;
    const transport = createFakeTransport(s);
    let state = s as AppState;
    const run = async (c: Command) => {
      await transport.send(c);
      state = (await transport.snapshot()).state;
    };
    const steps = () => state.song.undoCount;
    const before = steps();
    await run({ type: "addReturn" });
    expect(state.song.returns.map((r) => r.bus)).toEqual(["a", "b", "c", "d", "e"]);
    expect(steps()).toBe(before + 1);
    await run({ type: "setSend", track: 11, bus: "e", db: -6, commit: true });
    await run({ type: "setSendPre", track: 11, bus: "e", pre: true });
    expect([state.song.tracks[0]!.sends[4], state.song.tracks[0]!.sendsPre[4]]).toEqual([-6, true]);
    // The return goes with what was sent to it; A stays.
    await run({ type: "removeReturn", bus: "e" });
    await run({ type: "removeReturn", bus: "a" });
    expect(state.song.returns.map((r) => r.bus)).toEqual(["a", "b", "c", "d"]);
    expect([state.song.tracks[0]!.sends[4], state.song.tracks[0]!.sendsPre[4]]).toEqual([null, false]);
    // Nothing to a return the song does not have.
    await run({ type: "setSend", track: 11, bus: "h", db: 0, commit: true });
    expect(state.song.tracks[0]!.sends[7]).toBeNull();

    // 「うわもの」 into 「リズム」 would bring the sound back: nothing. Out of the way first, it can.
    const at = steps();
    await run({ type: "setFolderOutput", folder: 902, to: { kind: "folder", id: 901 } });
    await run({ type: "setFolderOutput", folder: 901, to: { kind: "folder", id: 901 } });
    expect(steps()).toBe(at);
    await run({ type: "setFolderOutput", folder: 901, to: { kind: "master" } });
    await run({ type: "setFolderOutput", folder: 902, to: { kind: "folder", id: 901 } });
    expect(state.song.folders.map((f) => [f.output, f.outputBlocked])).toEqual([
      [{ kind: "master" }, [901, 902]],
      [{ kind: "folder", id: 901 }, [902]],
    ]);
    await run({ type: "setTrackOutput", track: 11, to: { kind: "master" } });
    expect(state.song.tracks[0]!.output).toEqual({ kind: "master" });
    // A folder that goes takes the choices that named it.
    await run({ type: "setTrackOutput", track: 11, to: { kind: "folder", id: 901 } });
    await run({ type: "ungroupFolder", folder: 901 });
    await run({ type: "setSendPre", track: 11, bus: "a", pre: true });
    expect(state.song.tracks[0]!.output).toEqual({ kind: "master" });
    expect(state.song.folders.map((f) => f.output)).toEqual([{ kind: "master" }]);
  });
});
