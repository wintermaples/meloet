// 「ノートを加工する」 of the piano roll's right panel.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, NoteShape, TakeNotes } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { decodeTake } from "../../../src/bridge/take";
import {
  readTool,
  stepTool,
  toolCommand,
} from "../../../src/features/pianoroll/bulkTools";
import NoteInspector from "../../../src/features/pianoroll/NoteInspector.svelte";
import { inspectorFolds } from "../../../src/features/pianoroll/band.svelte";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock(
  "../../../src/state/shown.svelte",
  () => import("../../support/fake-shown.svelte"),
);

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  inspectorFolds.shapeNotes = true;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  inspectorFolds.shapeNotes = false;
  target.remove();
});

const q = <T extends HTMLElement = HTMLElement>(sel: string) =>
  target.querySelector<T>(sel);
const text = (el: Element | null) =>
  el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

async function scene(edit?: (s: AppState) => void): Promise<TakeNotes> {
  const s = fakeScene("pianoRoll")!.state;
  edit?.(s);
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  mounted = mount(NoteInspector as Component<any>, { target, props: {} });
  flushSync();
  return take;
}

function type(
  sel: string,
  value: string,
  key?: string,
  shiftKey = false,
): void {
  const input = q<HTMLInputElement>(sel)!;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  if (key)
    input.dispatchEvent(
      new KeyboardEvent("keydown", {
        key,
        shiftKey,
        bubbles: true,
        cancelable: true,
      }),
    );
  flushSync();
}

describe("the pure parts", () => {
  it("reads and puts values at the ends", () => {
    expect(readTool("strum", "30")).toEqual({ value: 30, clamped: null });
    expect(readTool("strum", "1")).toEqual({
      value: 5,
      clamped: { field: "strum", value: "5", range: null },
    });
    expect(readTool("strum", "999")).toEqual({
      value: 200,
      clamped: { field: "strum", value: "200", range: null },
    });
    expect(readTool("jitter", "60")).toEqual({
      value: 50,
      clamped: { field: "jitter", value: "50", range: null },
    });
    expect(readTool("jitter", "x")).toBeNull();
    expect(stepTool("strum", "195", 10)).toBe("200");
    expect(stepTool("jitter", "x", 1)).toBe("11");
  });

  it("makes the intents", () => {
    expect(toolCommand("strumTop", 5, [1, 2], [30], 0)).toEqual({
      type: "shapeNotes",
      take: 5,
      notes: [1, 2],
      shape: { kind: "strum", ms: 30, from: "top" },
    });
    expect(toolCommand("strumBottom", 5, [1], [40], 0)).toEqual({
      type: "shapeNotes",
      take: 5,
      notes: [1],
      shape: { kind: "strum", ms: 40, from: "bottom" },
    });
    expect(toolCommand("jitter", 5, [1], [10], 77)).toEqual({
      type: "shapeNotes",
      take: 5,
      notes: [1],
      shape: { kind: "jitter", ms: 10, seed: 77 },
    });
  });
});

describe("the rows", () => {
  it("show the words, the marks and the first values", async () => {
    await scene();
    const row = (test: string) =>
      text(q(`[data-test="${test}"]`)!.closest(".bulk-row"));
    expect(text(q('[data-test="inspector-shape-notes"]'))).toBe(
      "▾ ノートを加工する",
    );
    expect(row("inspector-strum-field")).toBe("ストラム ms");
    expect(row("inspector-strum-top")).toBe("上から 下から");
    expect(row("inspector-jitter")).toBe("ゆれ ± ms かける");
    expect(row("inspector-transpose-1")).toBe("移調 −12−1+1+12");
    expect(row("inspector-mirror")).toBe("形 上下を反対に 後ろから");
    expect(
      q<HTMLInputElement>('[data-test="inspector-strum-field"]')!.value,
    ).toBe("30");
    expect(
      q<HTMLInputElement>('[data-test="inspector-jitter-field"]')!.value,
    ).toBe("10");
  });

  it("each button sends one intent for the selected notes", async () => {
    const take = await scene();
    const notes = [14, 15, 16];
    q('[data-test="inspector-strum-top"]')!.click();
    q('[data-test="inspector-strum-bottom"]')!.click();
    type('[data-test="inspector-strum-field"]', "50", "Enter");
    q('[data-test="inspector-jitter"]')!.click();
    q('[data-test="inspector-jitter"]')!.click();
    for (const n of [-12, -1, 1, 12])
      q(`[data-test="inspector-transpose-${n}"]`)!.click();
    q('[data-test="inspector-mirror"]')!.click();
    q('[data-test="inspector-reverse"]')!.click();
    const sent = app.sent as Extract<Command, { type: "shapeNotes" }>[];
    for (const c of sent)
      expect(c).toMatchObject({ type: "shapeNotes", take: take.id, notes });
    const got: NoteShape[] = sent.map((c) => c.shape);
    expect(got.slice(0, 3)).toEqual([
      { kind: "strum", ms: 30, from: "top" },
      { kind: "strum", ms: 30, from: "bottom" },
      { kind: "strum", ms: 50, from: "top" },
    ]);
    const [a, b] = got.slice(3, 5) as Extract<NoteShape, { kind: "jitter" }>[];
    expect(a).toMatchObject({ kind: "jitter", ms: 10 });
    expect(b).toMatchObject({ kind: "jitter", ms: 10 });
    expect(b!.seed).not.toBe(a!.seed);
    expect(got.slice(5)).toEqual([
      { kind: "transpose", semitones: -12 },
      { kind: "transpose", semitones: -1 },
      { kind: "transpose", semitones: 1 },
      { kind: "transpose", semitones: 12 },
      { kind: "mirror" },
      { kind: "reverse" },
    ]);
  });

  it("puts values at the ends and says so; a broken one is said; ↑ ↓ and Esc", async () => {
    const take = await scene();
    type('[data-test="inspector-jitter-field"]', "80", "Enter");
    expect(app.sent).toEqual([
      {
        type: "shapeNotes",
        take: take.id,
        notes: [14, 15, 16],
        shape: { kind: "jitter", ms: 50, seed: expect.any(Number) },
      },
      { type: "clampValue", field: "jitter", value: "50", range: null },
    ]);
    app.sent.length = 0;
    type('[data-test="inspector-strum-field"]', "あ", "Enter");
    expect(
      q('[data-test="inspector-strum-field"]')!.classList.contains("broken"),
    ).toBe(true);
    expect(app.sent).toEqual([
      { type: "rejectValue", field: "strum", kept: "30", range: null },
    ]);
    app.sent.length = 0;
    const sel = '[data-test="inspector-strum-field"]';
    type(sel, "30", "ArrowUp");
    expect(q<HTMLInputElement>(sel)!.value).toBe("31");
    type(sel, "31", "ArrowDown", true);
    expect(q<HTMLInputElement>(sel)!.value).toBe("21");
    type(sel, "21", "Escape");
    expect(q<HTMLInputElement>(sel)!.value).toBe("30");
    expect(app.sent).toEqual([]);
  });

  it("are disabled with no notes selected", async () => {
    await scene((s) => (s.pianoRoll.selectedNotes = []));
    expect(
      q<HTMLInputElement>('[data-test="inspector-strum-field"]')!.disabled,
    ).toBe(true);
    expect(
      q<HTMLInputElement>('[data-test="inspector-jitter-field"]')!.disabled,
    ).toBe(true);
    for (const test of [
      "inspector-strum-top",
      "inspector-strum-bottom",
      "inspector-jitter",
      "inspector-transpose-12",
      "inspector-mirror",
      "inspector-reverse",
    ]) {
      expect(q(`[data-test="${test}"]`)!.getAttribute("aria-disabled")).toBe(
        "true",
      );
      q(`[data-test="${test}"]`)!.click();
    }
    expect(app.sent).toEqual([]);
  });
});
