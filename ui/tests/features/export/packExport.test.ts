// 「箱詰めと「鳴る保険」」. The row of 「ファイル」, the export dialog at its fifth range (no 「形」, 「音の大きさ」, 「マスター」
// nor 「くわしく」; lines of what the folder gets), the question about a folder with files, the run that ended, and the ❄ of a track whose
// baked sound came in a pack. The rules are Rust's (crates/meloet-core/src/export.rs, export/pack.rs, play/freeze.rs).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, FreezeView, TrackView } from "../../../src/bridge";
import { fakeScene, reduceExport, type FakeState } from "../../../scenes/fake";
import ExportDialog from "../../../src/features/export/ExportDialog.svelte";
import { packLines, rangeLabel, replaceText, runShown } from "../../../src/features/export/exportText";
import { freezeButton } from "../../../src/features/tracks/freeze";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import type { KeyDeps } from "../../../src/commands/keydown";
import { exportShown } from "../../../src/state/exportShown.svelte";
import { t } from "../../../src/text";
import { textIn } from "../../../src/text";
import { mapOf } from "../../../src/time/bars";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const rows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const partsText = (parts: { text: string }[]) => parts.map((p) => p.text).join("");
const view = (over: Partial<FreezeView>): FreezeView => ({ state: "off", percent: null, standIn: null, blocked: null, packed: false, ...over });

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

describe("「ファイル ▸ 箱に詰める…」", () => {
  it("comes after 「ほかのソフトへ渡す…」 and sends one intent", () => {
    const s = scene("exportDone");
    s.export.run = null;
    const sent: Command[] = [];
    const file = rows(topMenus(s, depsOf(s, sent), "other")[0]!.entries);
    const labels = file.map((r) => r.label);
    const at = labels.indexOf(t("menu.pack"));
    expect(labels[at - 1]).toBe(t("menu.handoff"));
    expect(file[at]!.usable).toBe(true);
    file[at]!.run!();
    expect(sent).toEqual([{ type: "openPack" }]);
  });

  it("cannot be used while 「書き出し…」 cannot, nor in a song with no track", () => {
    const row = (s: AppState) => rows(topMenus(s, depsOf(s, []), "other")[0]!.entries).find((r) => r.label === t("menu.pack"))!;
    const s = scene("exportDone");
    s.export.run = null;
    s.transport.state = "recording";
    expect(row(s).usable).toBe(false);
    expect(row(scene("exportPack")).usable, "the dialog is open").toBe(false);
    const empty = scene("exportDone");
    empty.export.run = null;
    empty.song.tracks = [];
    expect(row(empty).usable).toBe(false);
  });
});

describe("the dialog at 「箱に詰める」", () => {
  it("shows the range, what the folder gets and the folder; no 「形」, 「音の大きさ」, 「マスター」 nor 「くわしく」", () => {
    show(ExportDialog, scene("exportPack"));
    expect(qa('[data-test^="export-range-"]').map(text)).toEqual(["曲ぜんぶ", "ループ 5〜9", "トラックごと", "ほかのソフトへ渡す", "箱に詰める"]);
    expect(q('[data-test="export-range-pack"]')!.classList.contains("on")).toBe(true);
    expect(qa('[data-test="export-pack-what"]').map(text)).toEqual([
      "曲と、音のファイル 3 つ、SF2 と SFZ 1 つ、プラグインのトラック 2 本を音にしたものを、1 つの新しいフォルダにまとめます。プラグインのない PC では、そのトラックはこの音で鳴ります。",
      "1 本のトラックは音にできないので、プラグインがない PC では鳴りません（ほかのトラックの音で動くエフェクトがあるか、プラグインが止まっています）。",
    ]);
    expect(qa('[data-test^="export-format-"]')).toEqual([]);
    expect(q('[data-test="export-loudness"]')).toBeNull();
    expect(q('[data-test="export-master"]')).toBeNull();
    expect(q('[data-test="export-details"]')).toBeNull();
    expect(q('[data-test="export-handoff-what"]')).toBeNull();
    expect(text(q('[data-test="export-place"]'))).toBe("~/音楽/はじめての曲（箱詰め）/");
    expect(q<HTMLButtonElement>('[data-test="export-start"]')!.disabled).toBe(false);
  });

  it("asks about a folder with files", () => {
    show(ExportDialog, scene("exportPackReplace"));
    expect(text(q('[data-test="export-replace"]'))).toBe("「はじめての曲（箱詰め）」にはもうファイルがあります。同じ名前のファイルは上書きします。");
  });

  it("pressing the range sends one intent", () => {
    show(ExportDialog, scene("exportDialog"));
    q('[data-test="export-range-pack"]')!.click();
    expect(app.sent).toEqual([{ type: "setExport", change: { kind: "range", range: "pack" } }]);
  });
});

describe("texts", () => {
  it("the range, the lines and the run that ended", () => {
    const s = scene("exportPack");
    const d = s.export.dialog!;
    expect(rangeLabel("pack", d, mapOf(s.timeline))).toBe("箱に詰める");
    expect(packLines({ ...d, pack: { audio: 0, sounds: 0, baked: 1, unbaked: 0 } })).toHaveLength(1);
    expect(packLines({ ...d, pack: undefined })).toEqual([]);
    expect(replaceText({ count: 1, file: "曲（箱詰め）" }, true)).toBe("「曲（箱詰め）」にはもうファイルがあります。同じ名前のファイルは上書きします。");
    const shown = runShown(scene("exportDonePack").export.run!);
    expect(shown.kind === "message" && partsText(shown.parts)).toBe("書き出しました: ~/ミュージック/はじめての曲/はじめての曲（箱詰め）");
    expect(shown.kind === "message" && shown.folder).toBe(true);
  });

  it("English follows with the same holes", () => {
    expect(textIn("en", "export.packWhat", { audio: 3, sounds: 1, baked: 2 })).toContain("(2)");
    expect(textIn("en", "export.packUnbaked", { count: 1 })).toContain("1 track cannot");
    expect(textIn("en", "export.packUnbaked", { count: 2 })).toContain("2 tracks cannot");
    expect(textIn("en", "msg.stoodInMissing", { count: 2 })).toContain("2 tracks");
  });
});

describe("the ❄ of a track whose baked sound came in a pack", () => {
  const track = (freeze: FreezeView | null): TrackView => ({ ...scene("r14X7StandIn").song.tracks[0]!, id: 7, freeze });

  it("standing in for a plugin this PC does not have, a press freezes the track with that sound", () => {
    const button = freezeButton(track(view({ state: "standIn", standIn: "pluginMissing" })), false)!;
    expect([button.on, button.standIn]).toEqual([false, true]);
    expect(button.command).toEqual({ type: "setFrozen", track: 7, on: true });
    expect(button.tip).toBe("プラグインが見つからないので、入っていた音で鳴らしています ・ 押すとこの音でフリーズします");
    expect(freezeButton(track(view({ state: "standIn", standIn: "pluginMissing" })), true)!.command, "recording").toBeNull();
  });

  it("off with the sound it came with, the tip says the press plays it", () => {
    const button = freezeButton(track(view({ packed: true })), false)!;
    expect(button.command).toEqual({ type: "setFrozen", track: 7, on: true });
    expect(button.tip).toBe("フリーズ ・ 入っていた音で鳴らして、プラグインを止めます");
    expect(freezeButton(track(view({})), false)!.tip).toBe(t("freeze.tip.off"));
  });

  it("the scene: one stands in, and the status line says why", () => {
    const s = scene("r14X7StandIn");
    expect(s.song.tracks[0]!.freeze).toEqual(view({ state: "standIn", standIn: "pluginMissing" }));
    expect(s.song.tracks[2]!.freeze?.packed).toBe(true);
    expect(s.status.message).toEqual({ id: "stoodIn", count: 1, why: "pluginMissing" });
    expect(t("msg.stoodInMissing", { count: 1 })).toBe("プラグインが見つからないので、1 本を入っていた音で鳴らしています");
  });
});

describe("the fake", () => {
  it("opens at the pack, goes back to a file, and the folder follows the song", () => {
    const s = scene("exportDone");
    s.export.run = null;
    const opened = reduceExport(s, { type: "openPack" })!;
    const v = opened.find((c) => c.section === "export")!.value as AppState["export"];
    const d = v.dialog!;
    expect([d.range, d.format, d.place, d.canMatch, d.tail]).toEqual(["pack", "wav", `~/音楽/${s.song.name}（箱詰め）/`, false, "untilSilent"]);
    expect(d.pack).toBeDefined();
    s.export = v;
    const back = reduceExport(s, { type: "setExport", change: { kind: "range", range: "song" } })!;
    const song = (back.find((c) => c.section === "export")!.value as AppState["export"]).dialog!;
    expect([song.range, song.place]).toEqual(["song", `~/音楽/${s.song.name}.wav`]);
  });
});
