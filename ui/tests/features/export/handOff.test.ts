// 「ほかのソフトへ渡す」. The row of 「ファイル」, the export dialog at its fourth range (no 「形」 nor 「音の大きさ」, a line
// of what the folder gets, 「マスター」, the folder as the place), the question about a folder with files, a disk without room, and the
// run that ended. The rules are Rust's (crates/meloet-core/src/export.rs); the screen sends intents.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, ExportDialogView } from "../../../src/bridge";
import { fakeScene, reduceExport, type FakeState } from "../../../scenes/fake";
import ExportDialog from "../../../src/features/export/ExportDialog.svelte";
import { checkLines, rangeLabel, replaceText, runShown, spanText } from "../../../src/features/export/exportText";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import type { KeyDeps } from "../../../src/commands/keydown";
import { exportShown } from "../../../src/state/exportShown.svelte";
import { t } from "../../../src/text";
import { mapOf } from "../../../src/time/bars";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const rows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const partsText = (parts: { text: string }[]) => parts.map((p) => p.text).join("");

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  exportShown.forget();
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  exportShown.forget();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);
const qa = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];

describe("「ファイル ▸ ほかのソフトへ渡す…」", () => {
  it("comes after 「書き出し…」 and sends one intent", () => {
    const s = scene("exportDone");
    s.export.run = null;
    const sent: Command[] = [];
    const file = rows(topMenus(s, depsOf(s, sent), "other")[0]!.entries);
    const labels = file.map((r) => r.label);
    const at = labels.indexOf(t("menu.handoff"));
    expect(labels[at - 1]).toBe(t("menu.export"));
    expect(file[at]!.usable).toBe(true);
    file[at]!.run!();
    expect(sent).toEqual([{ type: "openHandoff" }]);
  });

  it("cannot be used while 「書き出し…」 cannot, nor in a song with no track", () => {
    const row = (s: AppState) => rows(topMenus(s, depsOf(s, []), "other")[0]!.entries).find((r) => r.label === t("menu.handoff"))!;
    for (const state of ["recording", "countIn"] as const) {
      const s = scene("exportDone");
      s.export.run = null;
      s.transport.state = state;
      expect(row(s).usable, state).toBe(false);
    }
    expect(row(scene("exportHandoff")).usable, "the dialog is open").toBe(false);
    const s = scene("exportDone");
    s.export.run = null;
    s.song.tracks = [];
    expect(row(s).usable).toBe(false);
  });
});

describe("the dialog at 「ほかのソフトへ渡す」", () => {
  it("shows the range, what the folder gets, 「マスター」 and the folder; no 「形」 nor 「音の大きさ」", () => {
    show(ExportDialog, scene("exportHandoff"));
    expect(qa('[data-test^="export-range-"]').map(text)).toEqual(["曲ぜんぶ", "ループ 5〜9", "トラックごと", "ほかのソフトへ渡す", "箱に詰める"]);
    expect(q('[data-test="export-range-handoff"]')!.classList.contains("on")).toBe(true);
    expect(text(q('[data-test="export-span"]'))).toBe("曲ぜんぶ ・ 1. 1. 0000 〜 17. 1. 0000 と、音が消えるまで");
    expect(text(q('[data-test="export-handoff-what"]'))).toBe(
      "トラックごとの音 4 本（wav、頭をそろえて同じ長さ）、鍵盤のトラックの MIDI、テンポマップ、歌詞、トラックの一覧を、1 つの新しいフォルダに書きます。",
    );
    expect(qa('[data-test^="export-format-"]')).toEqual([]);
    expect(q('[data-test="export-loudness"]')).toBeNull();
    expect(q('[data-test="export-master"]')).not.toBeNull();
    expect(text(q('[data-test="export-place"]'))).toBe("~/音楽/はじめての曲（渡す用）/");
    // Nothing is measured for loudness: the peak line only.
    expect(qa('[data-test="export-check-line"]').map(text)).toEqual(["いちばん大きい所 −0.6 dB ・ 音割れはありません"]);
    expect(q<HTMLButtonElement>('[data-test="export-start"]')!.disabled).toBe(false);
  });

  it("asks about a folder with files, and tells a disk without room", () => {
    show(ExportDialog, scene("exportHandoffReplace"));
    expect(text(q('[data-test="export-replace"]'))).toBe("「はじめての曲（渡す用）」にはもうファイルがあります。同じ名前のファイルは上書きします。");
    expect(text(q('[data-test="export-start"]'))).toBe("このまま書き出すEnter");
    unmount(mounted!);
    mounted = null;
    show(ExportDialog, scene("exportHandoffNoRoom"));
    expect(qa('[data-test="export-check-line"]').map(text)).toEqual(["ディスクの空きが足りません（あと 1200 MB 要ります）"]);
    expect(q<HTMLButtonElement>('[data-test="export-start"]')!.disabled).toBe(true);
  });

  it("pressing the range sends one intent", () => {
    show(ExportDialog, scene("exportDialog"));
    q('[data-test="export-range-handoff"]')!.click();
    expect(app.sent).toEqual([{ type: "setExport", change: { kind: "range", range: "handoff" } }]);
  });
});

describe("texts", () => {
  it("the range, the span, the question, the hint over 0 dB and the room", () => {
    const s = scene("exportHandoff");
    const d = s.export.dialog!;
    expect(rangeLabel("handoff", d, mapOf(s.timeline))).toBe("ほかのソフトへ渡す");
    expect(spanText({ ...d, tail: "off" }, mapOf(s.timeline))).toBe("曲ぜんぶ ・ 1. 1. 0000 〜 17. 1. 0000");
    expect(replaceText({ count: 1, file: "曲（渡す用）" }, true)).toBe("「曲（渡す用）」にはもうファイルがあります。同じ名前のファイルは上書きします。");
    expect(replaceText({ count: 1, file: "曲.wav" })).toBe("「曲.wav」はもうあります。上書きします。");
    const clipping: ExportDialogView["check"] = { state: "done", peakDb: 1.2, clips: true, over: 2, lufs: null, truePeakDb: null };
    const hint = (master: ExportDialogView["master"]) => checkLines(clipping, { ...d, master }).map((l) => (l.kind === "text" ? partsText(l.parts) : ""));
    expect(hint("without")).toContain("マスターを通さないので、トラックのフェーダーを下げてください。");
    expect(hint("through")).toContain("マスターのフェーダーを下げるか、リミッターの上限を見てください。");
    const failed = runShown({ state: "failed", reason: { kind: "noRoom", needMb: 1200 } });
    expect(failed.kind === "message" && partsText(failed.parts)).toBe("書き出せませんでした。ディスクの空きが足りません（あと 1200 MB 要ります）。");
  });

  it("the run that ended says the folder, and the dialog 「書き出しました」 counts the files", () => {
    const run = scene("exportDoneHandoff").export.run!;
    const shown = runShown(run);
    expect(shown.kind === "message" && partsText(shown.parts)).toBe("書き出しました: ~/ミュージック/はじめての曲/はじめての曲（渡す用）");
    expect(shown.kind === "message" && shown.folder).toBe(true);
  });
});

describe("the fake", () => {
  it("opens at the hand-off, goes back to a file, and the folder follows the song", () => {
    const s = scene("exportDone");
    s.export.run = null;
    const opened = reduceExport(s, { type: "openHandoff" })!;
    const view = opened.find((c) => c.section === "export")!.value as AppState["export"];
    const d = view.dialog!;
    expect([d.range, d.format, d.place, d.canMatch]).toEqual(["handoff", "wav", `~/音楽/${s.song.name}（渡す用）/`, false]);
    s.export = view;
    const back = reduceExport(s, { type: "setExport", change: { kind: "range", range: "song" } })!;
    const song = (back.find((c) => c.section === "export")!.value as AppState["export"]).dialog!;
    expect([song.range, song.place]).toEqual(["song", `~/音楽/${s.song.name}.wav`]);
  });
});
