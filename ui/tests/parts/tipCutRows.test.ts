// Every text that can be cut shows its whole text in the tip box (owner, user): text cut off with no 「…」
// (data-cut-off), text the code shortened with 「…」 (data-cut-whole), a drum row's own tip, names inside a disabled row,
// and the notes over audio clips that let the pointer through.
// jsdom has no layout, so the tests set scrollWidth / clientWidth and boxes by hand.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TakeNotes } from "../../src/bridge";
import EndpointRow from "../../src/features/settings/EndpointRow.svelte";
import StatusLine from "../../src/features/status/StatusLine.svelte";
import { selectedKeysFull } from "../../src/model/drums";
import { TIP_DELAY_MS, cutTextOf, findCutText, hideTip, tipAround, tipView, tipVisible, watchCutText } from "../../src/parts/tipState.svelte";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const shownTake = vi.hoisted(() => ({ take: null as TakeNotes | null }));
vi.mock("../../src/state/shown.svelte", async () => {
  const fake = await import("../support/fake-app.svelte");
  return {
    shown: {
      get clip() {
        return null;
      },
      get track() {
        return null;
      },
      get take() {
        return shownTake.take;
      },
      get origin() {
        return null;
      },
      get takeClip() {
        return null;
      },
      get marks() {
        return shownTake.take ? (fake.current.state?.pianoRoll ?? null) : null;
      },
    },
    followShownTake: () => {},
  };
});

const LONG = "コンガ（高 ・ ミュート）のとても長い名前";

function sized(el: HTMLElement, cut: boolean): HTMLElement {
  Object.defineProperty(el, "clientWidth", { configurable: true, get: () => 100 });
  Object.defineProperty(el, "scrollWidth", { configurable: true, get: () => (cut ? 180 : 100) });
  return el;
}

function span(text: string, attrs: Record<string, string>, cut: boolean): HTMLElement {
  const el = document.createElement("span");
  el.textContent = text;
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  document.body.append(sized(el, cut));
  return el;
}

const rect = (left: number, top: number, w: number, h: number) =>
  ({ left, top, right: left + w, bottom: top + h, width: w, height: h, x: left, y: top, toJSON: () => ({}) }) as DOMRect;

const move = (el: Element, x = 0, y = 0) => el.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x, clientY: y }));

describe("cut texts the page-wide watcher finds", () => {
  let off: () => void;
  beforeEach(() => {
    vi.useFakeTimers();
    off = watchCutText();
  });
  afterEach(() => {
    off();
    hideTip();
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  it("text cut off with no 「…」 (data-cut-off) shows its whole text, only while cut", () => {
    const el = span(LONG, { "data-cut-off": "" }, true);
    move(el);
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value).toMatchObject({ term: null, body: LONG });
    hideTip();
    move(span(LONG, { "data-cut-off": "" }, false));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipVisible()).toBe(false);
  });

  it("an inner piece of a cut-off text (a term inside a drum name) finds the whole text of its container", () => {
    const el = span("", { "data-cut-off": "" }, true);
    el.innerHTML = "<b>コンガ</b>（高 ・ ミュート）のとても長い名前";
    expect(findCutText(el.querySelector("b"))?.text).toBe(LONG);
  });

  it("text the code shortened with 「…」 (data-cut-whole) shows the whole text, with no measuring", () => {
    const whole = "選択 7 ノート ・ C3 E3 G3 C4 E4 G4 C5";
    const el = span("選択 7 ノート ・ C3 E3 G3 C4 …", { "data-cut-whole": whole }, false);
    move(el);
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value).toMatchObject({ term: null, body: whole });
  });

  it("an empty data-cut-whole is no cut", () => {
    expect(cutTextOf(span("C3 E3", { "data-cut-whole": "" }, false))).toBeNull();
  });

  it("a note over an audio clip (pointer-events: none) is found by place when cut", () => {
    const root = document.createElement("div");
    root.setAttribute("data-tip-through-root", "");
    const note = document.createElement("span");
    note.setAttribute("data-tip-through", "");
    note.textContent = "音のファイルが見つかりません";
    note.getBoundingClientRect = () => rect(10, 10, 40, 16);
    sized(note, true);
    root.append(note);
    document.body.append(root);
    move(root, 20, 15);
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value?.body).toBe("音のファイルが見つかりません");
  });
});

describe("a drum row name (use:tipAround: the note name)", () => {
  afterEach(() => {
    hideTip();
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  function row(cut: boolean): HTMLElement {
    vi.useFakeTimers();
    const el = span(LONG, { "data-cut-off": "" }, cut);
    tipAround(el, "D#4");
    el.dispatchEvent(new PointerEvent("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    return el;
  }

  it("not cut: the note name alone", () => {
    row(false);
    expect(tipView.value).toMatchObject({ term: null, body: "D#4" });
  });

  it("cut: the whole name first, then the note name", () => {
    row(true);
    expect(tipView.value).toMatchObject({ term: LONG, body: "D#4" });
  });
});

describe("names in a disabled output or input row", () => {
  let mounted: Record<string, unknown> | null = null;
  let off: () => void;
  beforeEach(() => {
    vi.useFakeTimers();
    off = watchCutText();
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    off();
    hideTip();
    document.body.innerHTML = "";
    vi.useRealTimers();
  });

  it("the pointer goes through the disabled button, and the cut name is found by place", () => {
    const target = document.createElement("div");
    document.body.append(target);
    const look = { name: "リアマイクロフォン（とても長い名前）", side: "Ryzen HD Audio Controller", sideIsDevice: true, link: null };
    mounted = mount(EndpointRow, { target, props: { look: look as never, selected: false, disabled: true, size: "settings" } });
    flushSync();
    const row = target.querySelector<HTMLElement>('[data-test="endpoint-row"]')!;
    expect(row.hasAttribute("data-tip-through-root")).toBe(true);
    expect(row.querySelector<HTMLButtonElement>("button.pick")!.disabled).toBe(true);
    const name = row.querySelector<HTMLElement>(".ep-name")!;
    const side = row.querySelector<HTMLElement>(".friendly")!;
    expect(name.hasAttribute("data-tip-through")).toBe(true);
    expect(side.hasAttribute("data-tip-through")).toBe(true);
    name.getBoundingClientRect = () => rect(20, 0, 100, 24);
    side.getBoundingClientRect = () => rect(130, 0, 100, 24);
    sized(name, true);
    sized(side, false);
    move(row, 50, 10);
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value?.body).toBe(look.name);
    move(row, 150, 10);
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipVisible()).toBe(false);
  });
});

describe("the status line's selected notes (「…」 after 4 names)", () => {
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
    shownTake.take = null;
    target.remove();
  });

  const KEYS = [48, 52, 55, 60, 64, 67, 72];

  function take(keys: number[]): TakeNotes {
    const n = keys.length;
    return {
      id: 9,
      length: 7_680,
      origin: 0,
      starts: Uint32Array.from(keys.map((_, i) => i * 480)),
      lengths: new Uint32Array(n).fill(480),
      keys: Uint8Array.from(keys),
      velocities: new Uint8Array(n).fill(96),
      froms: new Uint32Array(n),
    } as unknown as TakeNotes;
  }

  function show(withTake: boolean): HTMLElement {
    shownTake.take = withTake ? take(KEYS) : null;
    app.setState(
      app.stateWith((s) => {
        s.pianoRoll.selectedNotes = [{ start: 0, end: KEYS.length }];
        s.status.message = {
          id: "summary",
          loopBars: null,
          nothingSelected: false,
          notes: {
            count: KEYS.length,
            keys: KEYS.slice(0, 4),
            quantized: false,
            names: KEYS.slice(0, 5).map((key) => ({ key, count: 1 })),
          },
        };
      }),
    );
    mounted = mount(StatusLine, { target });
    flushSync();
    return target.querySelector<HTMLElement>("footer.status .message")!;
  }

  it("the message keeps its 「…」 and holds the sentence with every name", () => {
    const message = show(true);
    expect(message.textContent!.replace(/\s+/g, " ").trim()).toMatch(/…$/);
    const whole = message.getAttribute("data-cut-whole")!;
    expect(whole).not.toMatch(/…/);
    expect(whole).toContain(selectedKeysFull(KEYS, false)!);
    expect(cutTextOf(message)).toBe(whole);
  });

  it("without the take at hand, no whole text is made up", () => {
    expect(show(false).hasAttribute("data-cut-whole")).toBe(false);
  });
});
