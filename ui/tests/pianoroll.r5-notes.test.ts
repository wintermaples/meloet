// 「選んだノート」 and the list in version 5 (docs/history/design-notes.ja.md C-6 50, 51, 58, 67): match length, apply / apply again,
// Shift 12 in the sound field, the opened 「CC の一覧」.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, TakeNotes } from "../src/bridge";
import { CONTROL_CC, CONTROL_PITCH_BEND, decodeTake } from "../src/bridge/take";
import { createFakeTransport, fakeScene } from "../src/bridge/fake";
import CcListPanel from "../src/components/pianoroll/CcListPanel.svelte";
import { ccGroups, ccLines, ccRow, commitControl, controlFieldSpec, controlName, controlOf, neighborPoint } from "../src/components/pianoroll/ccFields";
import NoteInspector from "../src/components/pianoroll/NoteInspector.svelte";
import { noteFieldSpec, readField, stepField } from "../src/components/pianoroll/noteFields";
import { ccList, inspectorFolds } from "../src/components/pianoroll/view.svelte";
import StatusLine from "../src/components/StatusLine.svelte";
import * as app from "./fake-app.svelte";
import * as shown from "./fake-shown.svelte";
import { TICKS_PER_QUARTER as TPQ } from "../src/time/ticks";

vi.mock("../src/state/app.svelte", () => import("./fake-app.svelte"));
vi.mock("../src/components/pianoroll/shown.svelte", () => import("./fake-shown.svelte"));

const METER = { num: 4, den: 4 };

const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientHeight");
beforeAll(() => Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => 200 }));
afterAll(() => had && Object.defineProperty(proto, "clientHeight", had));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  inspectorFolds.sameLength = false;
  inspectorFolds.velocityAll = false;
  ccList.folded = [];
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const key = (el: Element, k: string, init: KeyboardEventInit = {}) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...init }));
function typeInto(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

async function scene(name: string, edit?: (s: AppState) => void, editTake?: (t: TakeNotes) => void): Promise<{ s: AppState; take: TakeNotes }> {
  const s = fakeScene(name)!.state;
  edit?.(s);
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  editTake?.(take);
  app.setState(s);
  shown.setShown({ clip, track, take });
  return { s, take };
}

function show(component: Component): void {
  mounted = mount(component, { target });
  flushSync();
}

describe("match length (C-6 51)", () => {
  it("starts folded with ▸ gray.8; pressing gives ▾ and the change-all row. Empty when they differ. matchLength with Enter or the button", async () => {
    const { take } = await scene("pianoRoll");
    show(NoteInspector);
    const head = q('[data-test="inspector-same-length"]')!;
    expect(text(head)).toBe("▸ 長さをそろえる");
    expect(head.firstElementChild!.classList.contains("m-lbl")).toBe(true);
    expect(q('[data-test="inspector-same-length-field"]')).toBeNull();
    head.click();
    flushSync();
    expect(text(head)).toBe("▾ 長さをそろえる");
    expect(head.firstElementChild!.classList.contains("m-hi")).toBe(true);
    const row = q(".bulk-row")!;
    expect(text(row)).toBe("長さ そろえる");
    const input = q<HTMLInputElement>('[data-test="inspector-same-length-field"]')!;
    const button = q('[data-test="inspector-match-length"]')!;
    expect(input.value).toBe("");
    expect(button.getAttribute("aria-disabled")).toBe("false");

    typeInto(input, "0.0960");
    key(input, "Enter");
    expect(app.sent).toEqual([{ type: "matchLength", take: take.id, notes: [14, 15, 16], value: TPQ / 2 }]);
    expect(input.value).toBe("0.0960");
    app.sent.length = 0;

    // the tick of beat . tick is 0 to 1919 (4/4). Like the other fields, it goes to the nearest end and the status line says so.
    typeInto(input, "1.9999");
    button.click();
    expect(app.sent).toEqual([
      { type: "matchLength", take: take.id, notes: [14, 15, 16], value: 2 * TPQ - 1 },
      { type: "clampValue", field: "tick", value: "1.1919", range: "0〜1919" },
    ]);
    app.sent.length = 0;

    typeInto(input, "あ");
    expect(input.classList.contains("broken")).toBe(true);
    button.click();
    expect(app.sent).toEqual([{ type: "rejectValue", field: "length", kept: "ばらばら", range: expect.any(String) }]);
  });

  it("the value when all are the same. ↑ ↓ change the lowest shown digit. Does not extend past the clip. Disabled when nothing is selected", async () => {
    const { take } = await scene("pianoRoll", (s) => (s.pianoRoll.selectedNotes = [{ start: 14, end: 15 }]));
    inspectorFolds.sameLength = true;
    show(NoteInspector);
    const input = q<HTMLInputElement>('[data-test="inspector-same-length-field"]')!;
    expect(input.value).toBe("0.1440");
    key(input, "ArrowUp");
    flushSync();
    expect(input.value).toBe("0.1441");
    key(input, "ArrowDown", { shiftKey: true });
    flushSync();
    expect(input.value).toBe("0.1431");
    typeInto(input, "9999");
    key(input, "Enter");
    const sent = app.sent[0] as { type: string; value: number };
    expect(sent.type).toBe("matchLength");
    expect(app.sent[1]).toMatchObject({ type: "clampValue", field: "length" });
    const clip = shown.shown.clip!;
    expect(clip.start + clip.takeOffset + take.starts[14]! + sent.value).toBe(clip.end);
    unmount(mounted!);
    mounted = null;
    app.sent.length = 0;

    await scene("pianoRoll", (s) => (s.pianoRoll.selectedNotes = []));
    show(NoteInspector);
    const off = q<HTMLInputElement>('[data-test="inspector-same-length-field"]')!;
    expect(off.disabled).toBe(true);
    expect(q(".bulk-row .bulk-label")!.classList.contains("off")).toBe(true);
    q('[data-test="inspector-match-length"]')!.click();
    expect(app.sent).toEqual([]);
  });

  it("status line 「3 ノートの長さを 0.0960 にそろえました。」 (the form of spec 6 「まとめてそろえた」)", async () => {
    await scene("lengthMatched");
    show(StatusLine);
    expect(text(q(".message"))).toBe("3 ノートの長さを 0.0960 にそろえました。");
  });

  it("UI-SHELL #4 (later): the length is counted in the time signature at the selected notes, not the song start's", async () => {
    await scene("lengthMatched", (s) => {
      s.timeline.meterChanges = [{ bar: 1, meterNum: 6, meterDen: 8 }];
      s.pianoRoll.selectedNotes = [{ start: 14, end: 17 }];
    });
    const clip = shown.shown.clip!;
    expect(clip.start + clip.takeOffset + shown.shown.take!.starts[14]!).toBeGreaterThanOrEqual(4 * TPQ);
    show(StatusLine);
    expect(text(q(".message"))).toBe("3 ノートの長さを 1.0000 にそろえました。");
  });
});

describe("sizes of the change-all row (C-6 67)", () => {
  it("the length and velocity rows are the same part (text, input box, align). Sizes are checked in pictures", async () => {
    await scene("pianoRoll");
    inspectorFolds.sameLength = true;
    inspectorFolds.velocityAll = true;
    show(NoteInspector);
    // The rows of P3 (round 12) sit among them; pianoroll.p3-tools.test.ts checks those.
    const rows = qa(".bulk-row").filter((r) => r.querySelector('[data-test="inspector-same-length-field"], [data-test="inspector-velocity-all-field"]'));
    expect(rows.map(text)).toEqual(["長さ そろえる", "ベロシティ そろえる"]);
    for (const r of rows) {
      expect(r.querySelector(".bulk-label")).not.toBeNull();
      expect(r.querySelector("input.bulk-field")).not.toBeNull();
    }
  });
});

describe("apply and apply again (C-6 58)", () => {
  it("a take not applied yet shows 「かける」, and going back to the original position is disabled. After applying, 「かけなおす」", async () => {
    await scene("pianoRoll", undefined, (take) => (take.origin = 0));
    show(NoteInspector);
    const buttons = qa('[data-test="quantize-apply"], [data-test="quantize-restore"]');
    expect(buttons.map(text)).toEqual(["かけるQ", "もとの位置へ戻す"]);
    expect(buttons.map((b) => b.getAttribute("aria-disabled"))).toEqual(["false", "true"]);
    unmount(mounted!);
    mounted = null;
    await scene("pianoRoll");
    show(NoteInspector);
    expect(qa('[data-test="quantize-apply"], [data-test="quantize-restore"]').map(text)).toEqual(["かけなおすQ", "もとの位置へ戻す"]);
  });
});

describe("Shift ↑ ↓ in the sound field is 12 semitones (C-6 58)", () => {
  it("12 for sound, 10 for the other fields", async () => {
    const { take } = await scene("pianoRoll");
    const clip = shown.shown.clip!;
    const keySpec = noteFieldSpec("key", take, clip, [14], METER)!;
    expect(keySpec.shift).toBe(12);
    expect(stepField(keySpec, 60, keySpec.shift)).toBe(72);
    for (const name of ["position", "length", "velocity"] as const) expect(noteFieldSpec(name, take, clip, [14], METER)!.shift).toBe(10);
  });
});

// ---- CC list (C-6 50, mock R5-Lists) ----

/** A take with 4 control points (sustain down, sustain up, pitch bend, CC 7). */
function withControls(take: TakeNotes): void {
  take.controlTicks = Uint32Array.from([0, (7 * TPQ) / 4, 2 * TPQ, (5 * TPQ) / 2]);
  take.controlKinds = Uint8Array.from([CONTROL_CC, CONTROL_CC, CONTROL_PITCH_BEND, CONTROL_CC]);
  take.controlNumbers = Uint8Array.from([64, 64, 0, 7]);
  take.controlValues = Int16Array.from([127, 0, 2048, 100]);
}

/** In tick order: CC 7, modulation, pitch bend, sustain, CC 11, sustain, pitch bend. */
function mixedControls(take: TakeNotes): void {
  take.controlTicks = Uint32Array.from([0, 1, 2, 3, 4, 5, 6].map((i) => (i * 5 * TPQ) / 24));
  take.controlKinds = Uint8Array.from([CONTROL_CC, CONTROL_CC, CONTROL_PITCH_BEND, CONTROL_CC, CONTROL_CC, CONTROL_CC, CONTROL_PITCH_BEND]);
  take.controlNumbers = Uint8Array.from([7, 1, 0, 64, 11, 64, 0]);
  take.controlValues = Int16Array.from([100, 64, 0, 127, 90, 0, 2048]);
}

describe("CC list rows and fields (no DOM)", () => {
  it("kinds have the same names as the bands, values are written like the band readings", async () => {
    const { take } = await scene("pianoRoll", undefined, withControls);
    const clip = shown.shown.clip!;
    const rows = [0, 1, 2, 3].map((i) => ccRow(take, clip, i, METER));
    expect(rows.map((r, i) => [controlName(controlOf(take, i)), r.value])).toEqual([
      ["サステイン", "踏む（127）"],
      ["サステイン", "OFF（0）"],
      ["ピッチベンド", "+2048"],
      ["CC 7", "100"],
    ]);
  });

  it("groups by kind are in the same order as the CC tags (sustain, pitch bend, modulation, the others by number). Kinds not in the take are not shown", async () => {
    const { take } = await scene("pianoRoll", undefined, mixedControls);
    const groups = ccGroups(take);
    expect(groups.map((g) => [g.name, g.points])).toEqual([
      ["サステイン", [3, 5]],
      ["ピッチベンド", [2, 6]],
      ["モジュレーション", [1]],
      ["CC 7", [0]],
      ["CC 11", [4]],
    ]);
    const { lines, lineOf } = ccLines(groups, ["pitchBend", "cc7"], 7);
    expect([...lines]).toEqual([-1, 3, 5, -2, -3, 1, -4, -5, 4]);
    expect([...lineOf]).toEqual([-1, 5, -1, 1, 8, 2, -1]);
    expect(neighborPoint(lines, 2, 1)).toBe(1);
    expect(neighborPoint(lines, 5, -1)).toBe(5);
    expect(neighborPoint(lines, 8, 1)).toBeNull();
  });

  it("value: outside the range goes to the nearest end. On/off CCs stop only at 0 or 127. Setting it sends one moveControls", async () => {
    const { take } = await scene("pianoRoll", undefined, withControls);
    const clip = shown.shown.clip!;
    const pb = controlFieldSpec("value", take, clip, 2, METER)!;
    expect(pb.initial).toBe("+2048");
    expect(readField(pb, "9000")).toEqual({ value: 8191, clamped: { field: "controlValue", value: "+8191", range: "−8192〜+8191" } });
    expect(readField(pb, "−100")?.value).toBe(-100);
    expect(commitControl("value", pb, -100, take, 2)).toEqual({ type: "moveControls", take: take.id, points: [2], ticks: 0, value: -2148 });
    const sustain = controlFieldSpec("value", take, clip, 1, METER)!;
    expect(commitControl("value", sustain, 50, take, 1)).toBeNull();
    expect(commitControl("value", sustain, 90, take, 1)).toEqual({ type: "moveControls", take: take.id, points: [1], ticks: 0, value: 127 });
    expect(stepField(sustain, 0, 1)).toBe(127);
    const cc7 = controlFieldSpec("value", take, clip, 3, METER)!;
    expect(readField(cc7, "200")).toEqual({ value: 127, clamped: { field: "controlValue", value: "127", range: "0〜127" } });
    const pos = controlFieldSpec("position", take, clip, 3, METER)!;
    const at = clip.start + clip.takeOffset + (5 * TPQ) / 2;
    expect(commitControl("position", pos, at + TPQ, take, 3)).toEqual({ type: "moveControls", take: take.id, points: [3], ticks: TPQ, value: 0 });
  });
});

describe("opened CC list (mount)", () => {
  it("column headings position and value; points in position order under each kind heading. The chosen row is selected. Pressing sends selectControls", async () => {
    const { take } = await scene(
      "pianoRoll",
      (s) => (s.pianoRoll.selectedControls = [{ start: 2, end: 3 }]),
      withControls,
    );
    show(CcListPanel);
    expect(text(q(".head"))).toBe("位置 値");
    const rows = qa(".row");
    expect(rows.map((r) => text(r)!.split(" ").slice(1).join(" "))).toEqual(["踏む（127）", "OFF（0）", "+2048", "100"]);
    expect(rows.map((r) => r.classList.contains("selected"))).toEqual([false, false, true, false]);
    // heading rows and point rows are the same height from the top and do not overlap.
    const order = qa(".group, .row").map((el) => [el.dataset.group ?? el.dataset.point, el.style.transform]);
    expect(order).toEqual([
      ["cc64", "translateY(0px)"],
      ["0", "translateY(20px)"],
      ["1", "translateY(40px)"],
      ["pitchBend", "translateY(60px)"],
      ["2", "translateY(80px)"],
      ["cc7", "translateY(100px)"],
      ["3", "translateY(120px)"],
    ]);
    rows[3]!.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    expect(app.sent).toEqual([{ type: "selectControls", take: take.id, points: [3], mode: "add" }]);
  });

  it("Enter goes to the position box, Tab to the value box (skipping kind), Enter sets. Esc cancels", async () => {
    const { take } = await scene("pianoRoll", undefined, withControls);
    show(CcListPanel);
    const row = qa(".row")[2]!;
    key(row, "Enter");
    flushSync();
    let input = q<HTMLInputElement>("input")!;
    expect(input.dataset.test).toBe("cc-list-field");
    key(input, "Tab");
    flushSync();
    input = q<HTMLInputElement>("input")!;
    expect(input.value).toBe("+2048");
    key(input, "ArrowUp", { shiftKey: true });
    flushSync();
    expect(input.value).toBe("+2058");
    key(input, "Enter");
    flushSync();
    expect(app.sent).toEqual([{ type: "moveControls", take: take.id, points: [2], ticks: 0, value: 10 }]);
    expect(q("input")).toBeNull();
    app.sent.length = 0;

    qa(".row")[0]!.querySelector('[data-field="value"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    input = q<HTMLInputElement>("input")!;
    expect(input.value).toBe("127");
    typeInto(input, "300");
    key(input, "Escape");
    flushSync();
    expect(q("input")).toBeNull();
    expect(app.sent).toEqual([]);
  });

  it("even with thousands of points, only visible rows are made", async () => {
    const n = 5000;
    await scene("pianoRoll", undefined, (take) => {
      take.controlTicks = Uint32Array.from({ length: n }, (_, i) => i);
      take.controlKinds = new Uint8Array(n).fill(CONTROL_CC);
      take.controlNumbers = new Uint8Array(n).fill(1);
      take.controlValues = new Int16Array(n).fill(64);
    });
    show(CcListPanel);
    expect(qa(".row").length).toBeLessThanOrEqual(12);
    expect(q(".rows")!.style.height).toBe(`${(n + 1) * 20}px`);
  });

  it("kind heading: ▾ name count. Pressing folds it (▸ gray.8), again opens it. The folded state is kept even after the list closes", async () => {
    await scene("pianoRoll", undefined, mixedControls);
    show(CcListPanel);
    const heads = () => qa(".group").map((g) => text(g));
    expect(heads()).toEqual(["▾ サステイン 2", "▾ ピッチベンド 2", "▾ モジュレーション 1", "▾ CC 7 1", "▾ CC 11 1"]);
    expect(qa(".group").every((g) => g.getAttribute("aria-expanded") === "true")).toBe(true);
    expect(q(".rows")!.style.height).toBe(`${12 * 20}px`);

    q('[data-group="pitchBend"]')!.click();
    flushSync();
    const pb = q('[data-group="pitchBend"]')!;
    expect(pb.getAttribute("aria-expanded")).toBe("false");
    expect(pb.firstElementChild!.textContent).toBe("▸");
    expect(pb.firstElementChild!.classList.contains("m-lbl")).toBe(true);
    expect(q('[data-group="cc64"]')!.firstElementChild!.classList.contains("m-hi")).toBe(true);
    expect(qa(".row").map((r) => r.dataset.point)).toEqual(["3", "5", "1", "0", "4"]);
    expect(q(".rows")!.style.height).toBe(`${10 * 20}px`);
    expect(ccList.folded).toEqual(["pitchBend"]);
    expect(app.sent).toEqual([]);

    unmount(mounted!);
    show(CcListPanel);
    expect(heads()[1]).toBe("▸ ピッチベンド 2");
    expect(qa(".row").map((r) => r.dataset.point)).toEqual(["3", "5", "1", "0", "4"]);

    q('[data-group="pitchBend"]')!.click();
    flushSync();
    expect(heads()[1]).toBe("▾ ピッチベンド 2");
    // the window is 200 (10 rows), so rows up to the 11th are made.
    expect(qa(".row").map((r) => r.dataset.point)).toEqual(["3", "5", "2", "6", "1", "0"]);
    expect(ccList.folded).toEqual([]);
  });

  it("moving rows with Tab skips headings and rows of folded kinds", async () => {
    await scene("pianoRoll", undefined, mixedControls);
    ccList.folded = ["pitchBend"];
    show(CcListPanel);
    const at = () => q<HTMLInputElement>("input")?.closest<HTMLElement>("[data-point]")?.dataset.point;
    q('[data-point="5"] [data-field="value"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    expect(at()).toBe("5");
    key(q("input")!, "Tab");
    flushSync();
    expect(at()).toBe("1");
    expect(q('[data-point="1"] [data-field="value"]')).not.toBeNull();
    key(q("input")!, "Tab", { shiftKey: true });
    flushSync();
    expect(at()).toBe("5");
    expect(q<HTMLInputElement>("input")!.value).toBe("0");
  });
});

// ---- fixes of the bug sweep (2026-11-25) ----

const settle = async () => {
  await Promise.resolve();
  await Promise.resolve();
  flushSync();
};

describe("the opened CC list: Tab after a position, pressing outside, recording", () => {
  it("Tab after a position that changes the order opens 「値」 of the moved point once Rust's take is shown; unchanged it sends nothing (UI-ROLL-002)", async () => {
    const { s, take } = await scene("pianoRoll", undefined, withControls);
    show(CcListPanel);
    q('[data-point="0"] [data-field="position"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    typeInto(q<HTMLInputElement>("input")!, "1.4.0000");
    key(q("input")!, "Tab");
    expect(app.sent).toEqual([{ type: "moveControls", take: take.id, points: [0], ticks: 3 * TPQ, value: 0 }]);
    // Rust's answer: the sustain press now comes last, selected, in a take with a new id.
    const answer: TakeNotes = {
      ...take,
      id: take.id + 100,
      controlTicks: Uint32Array.from([(7 * TPQ) / 4, 2 * TPQ, (5 * TPQ) / 2, 3 * TPQ]),
      controlKinds: Uint8Array.from([CONTROL_CC, CONTROL_PITCH_BEND, CONTROL_CC, CONTROL_CC]),
      controlNumbers: Uint8Array.from([64, 0, 7, 64]),
      controlValues: Int16Array.from([0, 2048, 100, 127]),
    };
    app.setState({ ...s, pianoRoll: { ...s.pianoRoll, take: answer.id, selectedControls: [{ start: 3, end: 4 }] } });
    await settle();
    expect(q("input")).toBeNull();
    shown.setShown({ clip: shown.shown.clip, track: shown.shown.track, take: answer });
    await settle();
    expect(q<HTMLInputElement>("input")!.value).toBe("127");
    expect(q("input")!.closest<HTMLElement>("[data-point]")!.dataset.point).toBe("3");
    app.sent.length = 0;
    key(q("input")!, "Enter");
    await settle();
    expect(app.sent).toEqual([]);
  });

  it("pressing another text box closes the box and leaves the focus there (UI-PARITY-008)", async () => {
    await scene("pianoRoll", undefined, withControls);
    show(CcListPanel);
    q('[data-point="2"] [data-field="value"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    const other = document.createElement("input");
    document.body.append(other);
    try {
      other.focus();
      await settle();
      expect(q("input")).toBeNull();
      expect(document.activeElement).toBe(other);
    } finally {
      other.remove();
    }
  });

  it("while recording or counting in, no field opens (UI-ROLL-008)", async () => {
    await scene("pianoRoll", (s) => (s.transport = { ...s.transport, state: "recording" }), withControls);
    show(CcListPanel);
    q('[data-point="2"] [data-field="value"]')!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    flushSync();
    expect(q("input")).toBeNull();
    key(qa(".row")[0]!, "Enter");
    flushSync();
    expect(q("input")).toBeNull();
  });
});
