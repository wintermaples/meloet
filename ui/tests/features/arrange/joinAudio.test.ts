// Joining audio clips (spec 3 "Joining clips", user): 「つなげる」 of an audio clip's menu, Mod J and
// 「編集 ▸ クリップをつなげる」 are usable for two or more audio clips of one vocal track, and the status line says 「つなげています…」
// while Rust writes the joined file.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ClipView, TrackView } from "../../../src/bridge";
import { fakeAudioClip, fakeVocalClip } from "../../../scenes/fakeAudio";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import { joinable, joinTarget } from "../../../src/model/clipEdits";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { handleKeydown, keyActionUsable, type KeyDeps } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../../src/bridge")>()),
  audioPeaks: () => new Promise(() => {}),
  moreAudioPeaks: () => new Promise(() => {}),
  peekAudioPeaks: () => null,
}));

const BAR = 4 * TPQ;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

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
  contextMenu.open = null;
  target.remove();
});

// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}

const rows = () => (contextMenu.open?.entries ?? []).filter((e): e is MenuRow => e.kind === "row");
const row = (label: string) => rows().find((r) => r.label === label)!;
const AUDIO = { id: 7, file: "歌.wav", sampleRate: 48000, bits: 24, channels: 1, frames: 8 * 48000 };
const vocalClip = (id: number, fromBar: number, toBar: number): ClipView => fakeVocalClip(id, "歌", (fromBar - 1) * BAR, (toBar - 1) * BAR, fakeAudioClip(AUDIO));

/**
 * Row 1 「ピアノ」: a keys clip, bars 1–5. Row 2 「歌」 (vocal): bars 1–3, 4–5 (a gap before it) and 5–7. Row 3 「歌 2」 (vocal):
 * bars 1–3. Rows are 64 high, a bar is 64 wide.
 */
const song = (selected: number[], edit: (s: AppState) => void = () => {}) =>
  app.stateWith((s) => {
    const base = s.song.tracks[0]!;
    const vocal = (id: number, name: string, clips: ClipView[]): TrackView => ({
      ...base,
      id,
      number: id,
      name,
      kind: { kind: "vocal", input: "mono1", inputReady: true, armed: false, monitor: false },
      clips,
    });
    const keys = { ...vocalClip(1, 1, 5), name: "イントロ", audio: null };
    s.song.tracks = [{ ...base, clips: [keys] }, vocal(2, "歌", [vocalClip(61, 1, 3), vocalClip(62, 4, 5), vocalClip(63, 5, 7)]), vocal(3, "歌 2", [vocalClip(71, 1, 3)])];
    s.song.playTarget = 2;
    s.arrange = { selectedClips: selected, selectedClip: selected.at(-1) ?? null, pianoRollClip: null, clipboardClips: 0, clipboardKind: null, tallTrack: null };
    edit(s);
  });

function rightClick(x: number, y: number): void {
  target.querySelector(".lanes")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2 }));
  flushSync();
}

describe("which audio clips can be joined (clipEdits.ts)", () => {
  const tracks = song([]).song.tracks;
  it("two or more neighbours of one vocal track, with a gap or not; not with one between, another track or a keys clip", () => {
    expect(joinable(tracks, [61, 62])).toBe(true);
    expect(joinable(tracks, [62, 63])).toBe(true);
    expect(joinable(tracks, [63, 61, 62])).toBe(true);
    expect(joinable(tracks, [61, 63])).toBe(false);
    expect(joinable(tracks, [61])).toBe(false);
    expect(joinable(tracks, [61, 71])).toBe(false);
    expect(joinable(tracks, [1, 61])).toBe(false);
    expect(joinTarget(song([61, 62]))).toEqual([61, 62]);
    expect(joinTarget(song([61, 71]))).toBeNull();
  });
});

describe("「つなげる」 of an audio clip's menu", () => {
  it("usable for two audio clips of one vocal track; it sends them", () => {
    show(Arrange, song([61, 62]));
    rightClick(3.5 * 64, 100);
    const join = row("menu.join");
    expect([join.usable, join.key]).toEqual([true, "Ctrl J"]);
    join.run();
    expect(app.sent).toEqual([{ type: "joinClips", clips: [61, 62] }]);
  });

  it("disabled for one clip, for clips of two tracks and while recording", () => {
    show(Arrange, song([62]));
    rightClick(3.5 * 64, 100);
    expect(row("menu.join").usable).toBe(false);
    show(Arrange, song([61, 71]));
    rightClick(64, 100);
    expect(row("menu.join").usable).toBe(false);
    show(
      Arrange,
      song([61, 62], (s) => (s.transport.state = "recording")),
    );
    rightClick(3.5 * 64, 100);
    expect(row("menu.join").usable).toBe(false);
  });
});

describe("Mod J and 「編集 ▸ クリップをつなげる」", () => {
  const deps = (state: AppState): KeyDeps => ({ state: () => state, send: app.send, nav: { platform: "Linux x86_64" }, playTick: () => 0, doc: document });
  const press = (state: AppState) => handleKeydown(new KeyboardEvent("keydown", { cancelable: true, key: "j", ctrlKey: true }), deps(state));

  it("send the chosen audio clips when they can be joined", () => {
    press(song([62, 63]));
    press(song([61, 63]));
    press(song([61, 62], (s) => (s.transport.state = "countIn")));
    expect(app.sent).toEqual([{ type: "joinClips", clips: [62, 63] }]);
    expect(keyActionUsable({ kind: "joinClips" }, deps(song([62, 63])))).toBe(true);
    expect(keyActionUsable({ kind: "joinClips" }, deps(song([61, 71])))).toBe(false);
  });
});

describe("the status line while the file is written", () => {
  const said = (edit: (s: AppState) => void) => {
    show(StatusLine, song([61, 62], edit));
    return target.querySelector("footer.status")?.textContent?.replace(/\s+/g, " ").trim() ?? "";
  };
  const joining = (s: AppState) => (s.audioWork = { ...s.audioWork, joining: true });

  it("「つなげています…」 in place of the usual summary, with no button; a message that came is said first", () => {
    const text = said((s) => {
      joining(s);
      s.status.message = { id: "summary", loopBars: null, nothingSelected: false, notes: null };
    });
    expect(text).toContain("つなげています…");
    expect(t("msg.joining")).toBe("つなげています…");
    expect([...target.querySelectorAll("footer.status button")].some((b) => b.textContent === t("button.cancel"))).toBe(false);
    expect(said(joining)).not.toContain("つなげています…");
    expect(said((s) => (s.status.message = { id: "summary", loopBars: null, nothingSelected: false, notes: null }))).not.toContain("つなげています…");
  });
});
