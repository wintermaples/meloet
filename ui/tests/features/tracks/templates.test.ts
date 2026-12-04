// Templates of tracks, effect chains and songs (spec 3). The menu rows, the chain rows of an
// insert slot, the name box, and the fake.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, InsertRef } from "../../../src/bridge";
import { TEMPLATE_NAME_MAX } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeTemplate, reduceTemplates } from "../../../scenes";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import type { ListRow } from "../../../src/shell/menu/menus";
import { insertMenu } from "../../../src/features/mixer/insertMenu";
import TemplateBox from "../../../src/features/tracks/TemplateBox.svelte";
import {
  addTrackRows,
  chainRows,
  closeTemplateBox,
  deleteRows,
  freeSlots,
  keepTemplateCommand,
  newSongRows,
  openTemplateBox,
  templateBox,
  templateName,
} from "../../../src/features/tracks/templates.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state as FakeState;
const rows = <T extends { kind: string }>(list: T[]) => list.filter((e) => e.kind === "row") as unknown as (ListRow & MenuRow)[];

/** The mixer with two song, two track and two chain templates (「歌の並び」 3 effects, 「ドラムのバス」 2). */
const withTemplates = (): FakeState => scene("r14F3");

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
  closeTemplateBox();
});

describe("names", () => {
  it("are trimmed and cut at TEMPLATE_NAME_MAX, as Rust keeps them", () => {
    expect(templateName("  歌  ")).toBe("歌");
    expect(templateName(" \t ")).toBeNull();
    expect([...templateName("あ".repeat(TEMPLATE_NAME_MAX + 4))!].length).toBe(TEMPLATE_NAME_MAX);
    expect(keepTemplateCommand({ kind: "song" }, " バンド ")).toEqual({ type: "keepTemplate", from: { kind: "song" }, name: "バンド" });
    expect(keepTemplateCommand({ kind: "song" }, "  ")).toBeNull();
  });
});

describe("menu rows", () => {
  it("list the templates of their kind and send their ids", () => {
    const s = withTemplates();
    const sent: unknown[] = [];
    const send = (c: unknown) => void sent.push(c);
    const songs = rows(newSongRows(s, true, send));
    expect(songs.map((r) => r.label)).toEqual(["バンドの基本", "弾き語り"]);
    songs[1]!.run!();
    const tracks = rows(addTrackRows(s, false, send));
    expect(tracks.map((r) => [r.label, r.usable])).toEqual([
      ["いつもの歌", true],
      ["太いベース", true],
    ]);
    tracks[0]!.run!();
    expect(rows(addTrackRows(s, true, send)).every((r) => !r.usable)).toBe(true);
    const ids = Object.fromEntries(s.library.templates.list.map((x) => [x.name, x.id]));
    expect(sent).toEqual([
      { type: "newSongFromTemplate", id: ids["弾き語り"] },
      { type: "addTrackFromTemplate", id: ids["いつもの歌"] },
    ]);
  });

  it("「雛形を消す ▸」 lists every template under the heading of its kind", () => {
    const s = withTemplates();
    const list = deleteRows(s, () => {});
    expect(list.map((e) => (e.kind === "heading" ? `# ${e.label}` : e.kind === "row" ? e.label : "-"))).toEqual([
      "# 曲",
      "バンドの基本",
      "弾き語り",
      "# トラック",
      "いつもの歌",
      "太いベース",
      "# エフェクトの並び",
      "歌の並び",
      "ドラムのバス",
    ]);
  });

  it("with none, each list has only a disabled 「まだありません」", () => {
    const s = scene("mixer");
    for (const list of [newSongRows(s, true, () => {}), addTrackRows(s, false, () => {}), deleteRows(s, () => {})]) {
      expect(list.map((e) => (e.kind === "row" ? [e.label, e.usable] : e.kind))).toEqual([["まだありません", false]]);
    }
  });
});

describe("chain rows of an insert slot", () => {
  it("a chain can be pressed also where the strip has no room for its effects (core says so in the status line); 「エフェクトの並びを残す…」 only with an effect", () => {
    const s = withTemplates() as AppState;
    const track = s.song.tracks[1]!;
    const insert: InsertRef = { strip: { kind: "track", id: track.id }, slot: 0 };
    const free = freeSlots(s, insert.strip);
    expect(free).toBe(3);
    const list = rows(chainRows(s, insert, () => {}, { x: 0, y: 0 }));
    expect(list.map((r) => r.label)).toEqual(["insert.keepChain", "insert.putChain"]);
    const sub = rows(list[1]!.sub!);
    expect(sub.map((r) => [r.text, r.usable])).toEqual([
      ["歌の並び", true],
      ["ドラムのバス", true],
    ]);
    // The master: the limiter and three free; with two more effects only one free.
    const master: InsertRef = { strip: { kind: "master" }, slot: 0 };
    s.song.master.slots[1] = s.song.master.slots[0];
    s.song.master.slots[2] = s.song.master.slots[0];
    const sent: unknown[] = [];
    const full = rows(rows(chainRows(s, master, (c) => void sent.push(c), { x: 0, y: 0 }))[1]!.sub!);
    expect(full.map((r) => r.usable)).toEqual([true, true]);
    full[0]!.run();
    expect(sent).toEqual([{ type: "putEffectChain", id: expect.anything(), strip: { kind: "master" } }]);
  });

  it("an empty slot's menu has only 「残した並びを入れる ▸」, and nothing with no chain kept", () => {
    const s = withTemplates() as AppState;
    const track = s.song.tracks[0]!;
    const insert: InsertRef = { strip: { kind: "track", id: track.id }, slot: 0 };
    const sent: unknown[] = [];
    const list = rows(insertMenu(insert, null, (c) => void sent.push(c), { x: 0, y: 0 }, s));
    expect(list.map((r) => r.label)).toEqual(["insert.putChain"]);
    rows(list[0]!.sub!)[0]!.run();
    const id = s.library.templates.list.find((x) => x.name === "歌の並び")!.id;
    expect(sent).toEqual([{ type: "putEffectChain", id, strip: insert.strip }]);
    expect(insertMenu(insert, null, () => {}, { x: 0, y: 0 }, scene("mixer"))).toEqual([]);
  });
});

describe("the name box", () => {
  it("starts with the name, selected; Enter keeps, Esc closes without sending", async () => {
    mounted = mount(TemplateBox, { target, props: {} });
    openTemplateBox({ kind: "track", track: 3 }, "ドラム", { x: 10, y: 20 });
    flushSync();
    await Promise.resolve();
    const field = document.querySelector<HTMLInputElement>('[data-test="template-name"]')!;
    expect(field.value).toBe("ドラム");
    field.value = "  いつものドラム ";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "keepTemplate", from: { kind: "track", track: 3 }, name: "いつものドラム" }]);
    expect(templateBox.open).toBeNull();
    openTemplateBox({ kind: "song" }, "曲", { x: 0, y: 0 });
    flushSync();
    document.querySelector('[data-test="template-name"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    flushSync();
    expect(templateBox.open).toBeNull();
    expect(app.sent).toHaveLength(1);
  });
});

describe("the fake", () => {
  it("keeps, writes over the same name of the same kind, says so, and deletes", () => {
    const s = scene("mixer");
    const changes = reduceTemplates(s, { type: "keepTemplate", from: { kind: "chain", strip: { kind: "master" } }, name: " 仕上げ " })!;
    const library = changes.find((c) => c.section === "library")!.value as AppState["library"];
    expect(library.templates.list).toEqual([{ id: 1, name: "仕上げ", kind: "chain", effects: 1 }]);
    expect(changes.find((c) => c.section === "status")!.value).toEqual({ message: { id: "templateKept", name: "仕上げ" } });
    s.library = library;
    fakeTemplate(s, "仕上げ", "chain", 2);
    expect(s.library.templates.list).toEqual([{ id: 1, name: "仕上げ", kind: "chain", effects: 2 }]);
    const gone = reduceTemplates(s, { type: "deleteTemplate", id: 1 })!;
    expect((gone[0]!.value as AppState["library"]).templates.list).toEqual([]);
    expect(reduceTemplates(s, { type: "keepTemplate", from: { kind: "song" }, name: "  " })).toEqual([]);
    expect(reduceTemplates(s, { type: "undo" })).toBeNull();
  });
});
