// The 「歌詞」 lane of the arrange, its boxes and drag, the strip under the input meter, and the fake's side.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { LYRIC_CHARS_MAX, type AppState, type Command } from "../../../src/bridge";
import { createFakeTransport, FakeBands, fakeScene, fakeState } from "../../../scenes";
import { fakeLyricText } from "../../../scenes";
import Arrange from "../../../src/features/arrange/Arrange.svelte";
import LyricsStrip from "../../../src/features/timeline/LyricsStrip.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import { cancelDrag, dragReading } from "../../../src/state/drag.svelte";
import { timelineKeyCommand } from "../../../src/features/timeline/keys";
import { lastPick } from "../../../src/state/pick";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const BAR = 4 * TPQ;
const scene = (): AppState => fakeScene("r13V1")!.state;

const WIDTH = 1000;
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => WIDTH }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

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
  contextMenu.open = null;
  dragReading.text = null;
  vi.useRealTimers();
});

function show(state: AppState, component: Component<any> = Arrange): void {
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
function pointer(el: HTMLElement, type: string, clientX: number, clientY = 10): void {
  el.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0 }));
  flushSync();
}
function type(field: HTMLInputElement | HTMLTextAreaElement, value: string, key?: string, more: KeyboardEventInit = {}): void {
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  if (key) field.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more }));
  flushSync();
}
const lyricCommands = () => app.sent.filter((c) => ["addLyric", "setLyric", "moveLyric", "pasteLyrics"].includes(c.type));

describe("the lyrics lane (spec 3 V1)", () => {
  it("is under the ruler with its head, the lines at their ticks, the chosen one marked", () => {
    show(scene());
    expect(text(q('[data-test="lyrics-head"]'))).toBe("歌詞");
    expect(qa('[data-test="lyric-line"]').map(text)).toEqual(["きみのこえがとどくまで", "あしたのそらへ", "ほら いま", "はしりだそう"]);
    expect(qa('[data-test="lyric-line"]').map((l) => l.style.left)).toEqual(["0px", "128px", "256px", "384px"]);
    // A line's box reaches to the next line: 2 bars here.
    expect(qa('[data-test="lyric-line"]')[0]!.style.maxWidth).toBe("128px");
    expect(qa(".line.selected").map(text)).toEqual(["あしたのそらへ"]);
    // The lane is right under the ruler, above the marker row.
    const row = q('[data-test="lyrics-row"]')!;
    expect(row.previousElementSibling!.classList.contains("ruler")).toBe(true);
    expect(row.nextElementSibling!.getAttribute("data-test")).toBe("marker-row");
  });

  it("is not there in a song with no lines and the setting off", () => {
    const s = fakeScene("r13V1")!;
    s.state.timeline.lyrics = [];
    s.state.workspace.layout = s.bands.layout({ lyricsLane: false, lyricsStrip: false });
    show(s.state);
    expect(q('[data-test="lyrics-row"]')).toBeNull();
    expect(q('[data-test="lyrics-head"]')).toBeNull();
  });

  it("pressing a line chooses it; moving it goes to the grid, one intent on release; Esc puts it back", () => {
    show(scene());
    const lines = qa('[data-test="lyric-line"]');
    const row = q('[data-test="lyrics-row"]')!;
    pointer(lines[2]!, "pointerdown", 256);
    expect(app.sent.at(-1)).toEqual({ type: "selectTimeline", target: { kind: "lyric", id: 903 } });
    expect(lastPick.kind).toBe("timeline");
    pointer(row, "pointerup", 256);
    expect(lyricCommands()).toEqual([]);

    pointer(lines[1]!, "pointerdown", 128);
    pointer(row, "pointermove", 128 + 66);
    expect(text(q('[data-test="lyric-reading"]'))).toBe("4. 1. 0000");
    expect(dragReading.text).toBe("4. 1. 0000");
    expect(q(".from")).not.toBeNull();
    expect(lyricCommands()).toEqual([]);
    pointer(row, "pointerup", 128 + 66);
    expect(lyricCommands()).toEqual([{ type: "moveLyric", id: 902, tick: 3 * BAR }]);
    expect(dragReading.text).toBeNull();

    pointer(lines[3]!, "pointerdown", 384);
    pointer(row, "pointermove", 384 + 100);
    expect(cancelDrag()).toBe(true);
    flushSync();
    pointer(row, "pointerup", 384 + 100);
    expect(lyricCommands()).toHaveLength(1);
  });

  it("double-clicking an empty place opens a box at that bar's head: Enter sends, Esc and an empty text send nothing", () => {
    show(scene());
    const row = q('[data-test="lyrics-row"]')!;
    pointer(row, "dblclick", 5 * 64 + 40);
    let field = q('[data-test="lyric-field"]') as HTMLInputElement;
    expect(field.parentElement!.style.left).toBe("320px");
    type(field, "   ", "Enter");
    expect(q('[data-test="lyric-field"]')).toBeNull();
    pointer(row, "dblclick", 5 * 64 + 40);
    field = q('[data-test="lyric-field"]') as HTMLInputElement;
    type(field, "かぜのなかで", "Escape");
    expect(q('[data-test="lyric-field"]')).toBeNull();
    expect(lyricCommands()).toEqual([]);
    pointer(row, "dblclick", 5 * 64 + 40);
    type(q('[data-test="lyric-field"]') as HTMLInputElement, "かぜのなかで", "Enter");
    expect(lyricCommands()).toEqual([{ type: "addLyric", tick: 5 * BAR, text: "かぜのなかで" }]);
  });

  it("the box stops at as many characters as Rust keeps, also for characters of two UTF-16 units", () => {
    show(scene());
    const row = q('[data-test="lyrics-row"]')!;
    pointer(row, "dblclick", 5 * 64 + 40);
    const field = q('[data-test="lyric-field"]') as HTMLInputElement;
    expect(field.hasAttribute("maxlength")).toBe(false);
    type(field, "𠮷".repeat(LYRIC_CHARS_MAX + 5), "Enter");
    expect(lyricCommands()).toEqual([{ type: "addLyric", tick: 5 * BAR, text: "𠮷".repeat(LYRIC_CHARS_MAX) }]);
  });

  it("double-clicking a line, or an empty place of a bar whose head has one, opens its text", () => {
    show(scene());
    const row = q('[data-test="lyrics-row"]')!;
    pointer(row, "dblclick", 4 * 64 + 50);
    const field = q('[data-test="lyric-field"]') as HTMLInputElement;
    expect(field.value).toBe("ほら いま");
    type(field, "ほら いま きこえる", "Enter");
    expect(lyricCommands()).toEqual([{ type: "setLyric", id: 903, text: "ほら いま きこえる" }]);
    qa('[data-test="lyric-line"]')[0]!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    expect((q('[data-test="lyric-field"]') as HTMLInputElement).value).toBe("きみのこえがとどくまで");
  });

  it("nothing opens or moves while recording", () => {
    const s = scene();
    s.transport.state = "recording";
    show(s);
    const row = q('[data-test="lyrics-row"]')!;
    pointer(row, "dblclick", 5 * 64 + 40);
    expect(q('[data-test="lyric-field"]')).toBeNull();
    pointer(qa('[data-test="lyric-line"]')[1]!, "pointerdown", 128);
    pointer(row, "pointermove", 128 + 66);
    pointer(row, "pointerup", 128 + 66);
    expect(lyricCommands()).toEqual([]);
  });

  it("right click: 「歌詞を貼る…」 on an empty place; on a line also 「歌詞を直す」 and 「消す」 Delete", () => {
    show(scene());
    const row = q('[data-test="lyrics-row"]')!;
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5 * 64 + 10 }));
    flushSync();
    const rows = () => contextMenu.open!.entries.filter((e): e is MenuRow => e.kind === "row");
    expect(rows().map((r) => r.label)).toEqual(["menu.pasteLyrics"]);
    const line = qa('[data-test="lyric-line"]')[3]!;
    line.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 390 }));
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "selectTimeline", target: { kind: "lyric", id: 904 } });
    expect(rows().map((r) => [r.label, r.key ?? null])).toEqual([
      ["menu.editLyric", null],
      ["menu.pasteLyrics", null],
      ["menu.delete", "Delete"],
    ]);
    rows()[2]!.run();
    expect(app.sent.at(-1)).toEqual({ type: "deleteTimeline", target: { kind: "lyric", id: 904 } });
  });

  it("the paste box: the reading counts the lines that are not empty, 「貼る」 sends one intent with the whole text, Esc nothing", () => {
    show(scene());
    const row = q('[data-test="lyrics-row"]')!;
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 8 * 64 + 10 }));
    flushSync();
    contextMenu.open!.entries.find((e): e is MenuRow => e.kind === "row")!.run();
    flushSync();
    const field = q('[data-test="lyrics-paste-field"]') as HTMLTextAreaElement;
    expect(field).not.toBeNull();
    type(field, "かぜのなかで\n\n  \nうたをうたう\nどこまでも");
    expect(dragReading.text).toBe("3 行を 9 小節目から並べます");
    q('[data-test="lyrics-paste-ok"]')!.click();
    flushSync();
    expect(lyricCommands()).toEqual([{ type: "pasteLyrics", tick: 8 * BAR + 10 * (BAR / 64), text: "かぜのなかで\n\n  \nうたをうたう\nどこまでも" }]);
    expect(q('[data-test="lyrics-paste"]')).toBeNull();
    expect(dragReading.text).toBeNull();

    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 8 * 64 + 10 }));
    flushSync();
    contextMenu.open!.entries.find((e): e is MenuRow => e.kind === "row")!.run();
    flushSync();
    type(q('[data-test="lyrics-paste-field"]') as HTMLTextAreaElement, "a", "Escape");
    expect(q('[data-test="lyrics-paste"]')).toBeNull();
    expect(lyricCommands()).toHaveLength(1);
  });

  it("Delete removes the chosen line (when it was picked last)", () => {
    const tl = scene().timeline;
    const k = { key: "Delete", ctrl: false, meta: false, alt: false, shift: false };
    lastPick.kind = "timeline";
    expect(timelineKeyCommand(k, { typing: false, busy: false, toArrange: true }, tl)).toEqual({
      type: "deleteTimeline",
      target: { kind: "lyric", id: 902 },
    });
  });
});

describe("the strip under the input meter", () => {
  function showAt(tick: number): void {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    app.setTelemetry(app.telemetryWith({ position: { tick, ticksPerUs: 0, state: "playing", countInBeatsLeft: 0, lap: 0 } }));
    show(scene(), LyricsStrip);
    vi.advanceTimersByTime(40);
    flushSync();
  }
  const lit = () => qa('[data-test="lyrics-line"] .lit').map(text).join("");

  it("shows the line being sung, lit one character at a time, and the next one small", () => {
    showAt(3 * BAR);
    expect(text(q('[data-test="lyrics-line"]'))).toBe("あしたのそらへ");
    // Half of the line's 2 bars: 7 characters, the 4th lights at 3/7.
    expect(lit()).toBe("あしたの");
    expect(text(q('[data-test="lyrics-next"]'))).toBe("つぎ：ほら いま");
  });

  it("before the first line, the first one with nothing lit; after the last one, nothing", () => {
    const s = scene();
    s.timeline.lyrics = s.timeline.lyrics.map((l) => ({ ...l, tick: l.tick + 4 * BAR }));
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    app.setTelemetry(app.telemetryWith({ position: { tick: BAR, ticksPerUs: 0, state: "playing", countInBeatsLeft: 0, lap: 0 } }));
    show(s, LyricsStrip);
    vi.advanceTimersByTime(40);
    flushSync();
    expect(text(q('[data-test="lyrics-line"]'))).toBe("きみのこえがとどくまで");
    expect(lit()).toBe("");
    app.setTelemetry(app.telemetryWith({ position: { tick: 20 * BAR, ticksPerUs: 0, state: "playing", countInBeatsLeft: 0, lap: 0 } }));
    vi.advanceTimersByTime(40);
    flushSync();
    expect(q('[data-test="lyrics-line"]')).toBeNull();
    expect(q('[data-test="lyrics-next"]')).toBeNull();
  });
});

describe("the fake's side", () => {
  it("keeps a text as Rust does", () => {
    expect(fakeLyricText("  a\tb ")).toBe("a b");
    expect(fakeLyricText(" ")).toBeNull();
    expect(Array.from(fakeLyricText("あ".repeat(90))!)).toHaveLength(80);
  });

  it("the layout: the lane while there are lines or the setting; the strip only while playing, its 24 out of the arrange", () => {
    const bands = new FakeBands(800);
    const plain = bands.layout();
    const lane = bands.layout({ lyricsLane: true, lyricsStrip: false });
    const strip = bands.layout({ lyricsLane: true, lyricsStrip: true });
    expect([plain.lyricsLane, lane.lyricsLane, strip.lyricsStrip]).toEqual([false, true, true]);
    expect(strip.arrangeHeight).toBe(plain.arrangeHeight - 24);
    bands.toggle("pianoRoll");
    const roll = bands.layout({ lyricsLane: true, lyricsStrip: true });
    expect(roll.lyricsStrip).toBe(true);
    // The lane is a row of the arrange, which keeps its track row above the piano roll (spec 3 (3b)).
    expect(roll.lower[0]!.height).toBe(bands.layout({ lyricsLane: true, lyricsStrip: false }).lower[0]!.height - 24);
  });

  it("answers the intents as Rust does: steps, the setting, the strip while playing", async () => {
    const s = fakeState();
    s.transport.canPlay = true;
    const fake = createFakeTransport(s);
    let state = (await fake.snapshot()).state;
    const go = async (command: Command) => {
      await fake.send(command);
      state = (await fake.snapshot()).state;
    };
    await fake.subscribe(
      () => {},
      () => {},
    );
    expect(state.workspace.layout.lyricsLane).toBe(false);
    await go({ type: "setLyricsLane", on: true });
    expect([state.workspace.lyricsLane, state.workspace.layout.lyricsLane]).toEqual([true, true]);
    await go({ type: "setLyricsLane", on: false });
    await go({ type: "addLyric", tick: BAR + 5, text: " いち " });
    expect(state.timeline.lyrics.map((l) => [l.tick, l.text])).toEqual([[BAR, "いち"]]);
    expect(state.workspace.layout.lyricsLane).toBe(true);
    expect(state.timeline.selected?.kind).toBe("lyric");
    await go({ type: "pasteLyrics", tick: 0, text: "a\n\nb\nc" });
    expect(state.timeline.lyrics.map((l) => [l.tick, l.text])).toEqual([
      [0, "a"],
      [BAR, "b"],
      [2 * BAR, "c"],
    ]);
    expect(state.song.undoCount).toBe(2);
    expect(state.workspace.layout.lyricsStrip).toBe(false);
  });
});
