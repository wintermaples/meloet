// 「AI の手伝いの記録」. The lines of the box, its row in 「ファイル」, Esc, the marks of the piano roll, the note's
// switch in the export dialog, and the byte of the take binary. Who made what is Rust's (crates/meloet-model/src/made.rs).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AiCounts, AppState, Command } from "../../../src/bridge";
import { MADE_AI, MADE_AI_EDITED, MADE_PERSON, MADE_PERSON_AI_EDITED } from "../../../src/bridge/types";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { fakeAiRecord, reduceAiHelp } from "../../../scenes/fakeR14N7";
import { TAKE_HEADER_LEN, TAKE_NOTE_LEN, decodeTake } from "../../../src/bridge/take";
import AiRecordBox from "../../../src/features/ai/AiRecordBox.svelte";
import { aiMarks } from "../../../src/state/aiMarks.svelte";
import { aiRecordBack, countsLine, ownPercent, settingsLines, valuesLine } from "../../../src/features/ai/aiRecord";
import ExportDialog from "../../../src/features/export/ExportDialog.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import { paintMadeMark } from "../../../src/features/pianoroll/paint";
import type { Batch } from "../../../src/gl/batch";
import { rgb } from "../../../src/gl/color";
import type { KeyDeps } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const rows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const counts = (person: number, ai = 0, aiEdited = 0, personAiEdited = 0): AiCounts => ({ person, ai, aiEdited, personAiEdited });

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  aiMarks.on = false;
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];

describe("the lines of the record", () => {
  it("the share the person made alone is never 100 with the AI's hand in something, nor 0 with the person's", () => {
    expect(ownPercent(counts(0))).toBeNull();
    expect(ownPercent(counts(412))).toBe(100);
    expect(ownPercent(counts(60, 24, 12))).toBe(63);
    expect(ownPercent(counts(999, 1))).toBe(99);
    expect(ownPercent(counts(1, 999))).toBe(1);
    expect(ownPercent(counts(0, 3, 1))).toBe(0);
    expect(ownPercent(counts(92, 0, 0, 8))).toBe(92);
  });

  it("a line names only what there is", () => {
    expect(countsLine(counts(412), "notes")).toBe("ノート 412 個：ぜんぶ自分");
    expect(countsLine(counts(60, 24, 12), "notes")).toBe("ノート 96 個：自分 60、AI が書いた 24、AI が書いて自分が直した 12");
    expect(countsLine(counts(0, 4, 0, 2), "notes")).toBe("ノート 6 個：AI が書いた 4、自分が作って AI が直した 2");
    expect(countsLine(counts(0), "notes")).toBe(t("aiRecord.notesNone"));
    expect(countsLine(counts(2, 1), "clips")).toBe("クリップ 3 個：自分 2、AI が入れた 1");
    expect(countsLine(counts(0), "clips")).toBe(t("aiRecord.clipsNone"));
    expect(countsLine(counts(11, 0, 1), "lyrics")).toBe("歌詞 12 行：自分 11、AI が書いて自分が直した 1");
  });

  it("the values the AI link set, by what they are, and what else it put in", () => {
    const s = scene("r14N7");
    const record = s.aiHelp.record!;
    expect(valuesLine(record.values)).toBe("AI が決めた値 6 個（センド 1、EQ 4 バンド 3、コンプレッサー 2）");
    expect(settingsLines(record)).toEqual(["AI が決めた値 6 個（センド 1、EQ 4 バンド 3、コンプレッサー 2）", "AI が入れたエフェクト 1 個"]);
    expect(valuesLine([])).toBeNull();
    const edited = { ...record, values: [{ kind: { kind: "volume" as const }, ai: 1, aiEdited: 2 }], effects: counts(4), lanes: counts(0, 0, 1) };
    expect(settingsLines(edited)).toEqual([
      "AI が決めた値 3 個（音量 3）",
      "そのうち、自分が直した値 2 個",
      "AI が書いたオートメーション 1 本",
    ]);
    expect(settingsLines({ ...record, values: [], effects: counts(3), lanes: counts(1) })).toEqual([t("aiRecord.valuesNone")]);
  });
});

describe("「ファイル ▸ AI の手伝いの記録…」", () => {
  it("comes after 「箱に詰める…」 and sends one intent; not over a dialog, nor twice", () => {
    const s = scene("r14N7");
    s.aiHelp.record = null;
    const sent: Command[] = [];
    const file = rows(topMenus(s, depsOf(s, sent), "other")[0]!.entries);
    const labels = file.map((r) => r.label);
    const at = labels.indexOf(t("menu.aiRecord"));
    expect(labels[at - 1]).toBe(t("menu.pack"));
    expect(file[at]!.usable).toBe(true);
    file[at]!.run!();
    expect(sent).toEqual([{ type: "openAiRecord" }]);

    const row = (state: AppState) => rows(topMenus(state, depsOf(state, []), "other")[0]!.entries).find((r) => r.label === t("menu.aiRecord"))!;
    expect(row(scene("r14N7")).usable, "open already").toBe(false);
    expect(row(scene("exportDialog")).usable, "the export dialog is open").toBe(false);
  });

  it("the fake opens, closes and keeps the switch of the export", () => {
    const s = scene("r14N7");
    s.aiHelp.record = null;
    expect(reduceAiHelp(s, { type: "openAiRecord" })).toEqual([{ section: "aiHelp", value: { record: fakeAiRecord(s), noteOnExport: false } }]);
    s.aiHelp = { record: fakeAiRecord(s), noteOnExport: false };
    expect(reduceAiHelp(s, { type: "setAiNoteOnExport", on: true })).toEqual([{ section: "aiHelp", value: { record: s.aiHelp.record, noteOnExport: true } }]);
    expect(reduceAiHelp(s, { type: "closeAiRecord" })).toEqual([{ section: "aiHelp", value: { record: null, noteOnExport: false } }]);
    expect(reduceAiHelp(s, { type: "undo" })).toBeNull();
  });

  it("Esc closes the box, and is someone else's when it is not open", () => {
    const s = scene("r14N7");
    const sent: Command[] = [];
    expect(aiRecordBack(s, (c) => void sent.push(c))).toBe(true);
    expect(sent).toEqual([{ type: "closeAiRecord" }]);
    s.aiHelp.record = null;
    expect(aiRecordBack(s, (c) => void sent.push(c))).toBe(false);
    expect(sent).toHaveLength(1);
  });
});

describe("the box", () => {
  it("has a row for each track with its share, the settings and the note", () => {
    const s = scene("r14N7");
    show(AiRecordBox, s);
    expect(q("[data-test=ai-record]")?.getAttribute("aria-label")).toBe(t("aiRecord.title"));
    const tracks = qa("[data-test=ai-record-track]");
    expect(tracks).toHaveLength(s.song.tracks.length);
    expect(text(tracks[0]!)).toBe(`1 ${s.song.tracks[0]!.name} ノート 412 個：ぜんぶ自分`);
    expect(text(tracks[2]!)).toBe(`3 ${s.song.tracks[2]!.name} ノート 96 個：自分 60、AI が書いた 24、AI が書いて自分が直した 12`);
    const bars = qa("[data-test=ai-record-track] .own").map((b) => b.style.width);
    expect(bars[0]).toBe("100%");
    expect(bars[2]).toBe("63%");
    expect(tracks[2]!.querySelector(".bar")?.getAttribute("aria-label")).toBe(t("aiRecord.share", { percent: 63 }));
    // No lyric line in the song: no row of lyrics.
    expect(q("[data-test=ai-record-lyrics]")).toBeNull();
    expect(text(q("[data-test=ai-record-settings]"))).toBe("AI が決めた値 6 個（センド 1、EQ 4 バンド 3、コンプレッサー 2）AI が入れたエフェクト 1 個");
    expect(q("[data-test=ai-record-note]")?.textContent).toBe(s.aiHelp.record!.text);
  });

  it("a vocal track tells of its clips, and the lyrics have a row once there are some", () => {
    const s = scene("r14N7");
    const record = s.aiHelp.record!;
    record.tracks[1] = { ...record.tracks[1]!, vocal: true, notes: counts(0), clips: counts(2, 1) };
    record.lyrics = counts(11, 1);
    show(AiRecordBox, s);
    expect(text(qa("[data-test=ai-record-track]")[1]!)).toContain("クリップ 3 個：自分 2、AI が入れた 1");
    expect(text(q("[data-test=ai-record-lyrics]"))).toBe("歌詞 歌詞 12 行：自分 11、AI が書いた 1");
  });

  it("「ピアノロールに印を出す」 is the screen's own switch; 「閉じる」 sends one intent", () => {
    show(AiRecordBox, scene("r14N7"));
    const marks = q<HTMLButtonElement>("[data-test=ai-record-marks]")!;
    expect(marks.getAttribute("aria-checked")).toBe("false");
    marks.click();
    flushSync();
    expect(aiMarks.on).toBe(true);
    expect(marks.getAttribute("aria-checked")).toBe("true");
    expect(app.sent).toEqual([]);
    q<HTMLButtonElement>("[data-test=ai-record-close]")!.click();
    expect(app.sent).toEqual([{ type: "closeAiRecord" }]);
  });

  it("is not there while the record is not open", () => {
    const s = scene("r14N7");
    s.aiHelp.record = null;
    show(AiRecordBox, s);
    expect(q("[data-test=ai-record]")).toBeNull();
  });
});

describe("the note beside an export", () => {
  it("「AI の使い方の申告も書く」 is under 「くわしく」 and sends the switch", () => {
    const s = scene("exportAdvanced");
    show(ExportDialog, s);
    const pick = q<HTMLButtonElement>("[data-test=export-ai-note]")!;
    expect(text(pick)).toBe(t("export.aiNote"));
    expect(pick.getAttribute("aria-checked")).toBe("false");
    pick.click();
    expect(app.sent).toEqual([{ type: "setAiNoteOnExport", on: true }]);
    app.setState({ ...s, aiHelp: { record: null, noteOnExport: true } });
    flushSync();
    expect(pick.getAttribute("aria-checked")).toBe("true");
    pick.click();
    expect(app.sent[1]).toEqual({ type: "setAiNoteOnExport", on: false });
  });
});

describe("the marks of the piano roll", () => {
  type Rect = [number, number, number, number, readonly number[]];
  const batch = () => {
    const rects: Rect[] = [];
    const out = { rect: (x0: number, y0: number, x1: number, y1: number, c: readonly number[]) => void rects.push([x0, y0, x1, y1, c]) };
    return { out: out as unknown as Batch, rects };
  };

  it("a square in the upper right corner inside the frame: gray.10 as the AI link left the note, gray.7 once both changed it", () => {
    const { out, rects } = batch();
    paintMadeMark(out, 100, 20, 160, 34, 2, MADE_PERSON, false);
    expect(rects).toEqual([]);
    paintMadeMark(out, 100, 20, 160, 34, 2, MADE_AI, false);
    paintMadeMark(out, 100, 20, 160, 34, 2, MADE_AI_EDITED, false);
    paintMadeMark(out, 100, 20, 160, 34, 2, MADE_PERSON_AI_EDITED, false);
    paintMadeMark(out, 100, 20, 160, 34, 2, MADE_AI, true);
    expect(rects.map((r) => r.slice(0, 4))).toEqual(Array(4).fill([154, 22, 158, 26]));
    expect(rects.map((r) => r[4])).toEqual([rgb("color.gray.10"), rgb("color.gray.7"), rgb("color.gray.7"), rgb("color.accent.ink")]);
  });

  it("is left out on a note too narrow or too low for it", () => {
    const { out, rects } = batch();
    paintMadeMark(out, 100, 20, 108, 34, 2, MADE_AI, false);
    paintMadeMark(out, 100, 20, 160, 26, 2, MADE_AI, false);
    expect(rects).toEqual([]);
  });

  it("the take binary carries each note's mark in the byte after its velocity", () => {
    const bytes = new Uint8Array(TAKE_HEADER_LEN + 2 * TAKE_NOTE_LEN);
    const view = new DataView(bytes.buffer);
    bytes[0] = 2;
    bytes[1] = 2;
    view.setUint32(4, 7, true);
    view.setUint32(12, 2, true);
    for (const [i, made] of [MADE_PERSON, MADE_AI_EDITED].entries()) {
      const p = TAKE_HEADER_LEN + i * TAKE_NOTE_LEN;
      view.setUint32(p, 480 * i, true);
      view.setUint32(p + 4, 240, true);
      bytes[p + 8] = 60;
      bytes[p + 9] = 100;
      bytes[p + 10] = made;
      view.setUint32(p + 12, 0xffffffff, true);
    }
    expect([...decodeTake(bytes).mades!]).toEqual([MADE_PERSON, MADE_AI_EDITED]);
  });
});
