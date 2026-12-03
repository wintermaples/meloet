// 「AI に見せる…」. The rows of 「編集」, of the right-click menus and of the command palette, usable only while the AI
// link is on; the note box (Enter sends `pointForAi`, Esc sends nothing); the fake by Rust's rules (state/ai_point.rs).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AI_NOTE_MAX, type AppState, type Command } from "../../../src/bridge";
import { fakeScene, fakeState, type FakeState } from "../../../scenes";
import { reduceAiPoint } from "../../../scenes";
import AiPointBox from "../../../src/features/ai/AiPointBox.svelte";
import { aiPointBox, aiPointMenuRow, closeAiPointBox, openAiPointBox, pointCommand } from "../../../src/features/ai/aiPoint.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import { paletteOperations } from "../../../src/commands/palette";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import type { KeyDeps } from "../../../src/commands/keydown";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const rows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");
const editRows = (s: AppState, sent: Command[] = []) => rows(topMenus(s, depsOf(s, sent), "other")[1]!.entries);

function linked(): FakeState {
  const s = structuredClone(fakeState());
  s.aiLink = { on: true, port: "connected" };
  return s;
}

afterEach(() => {
  closeAiPointBox();
});

describe("「編集」", () => {
  it("has 「AI に見せる…」 and 「AI に見せるのをやめる」 after the macros", () => {
    const s = linked();
    const labels = editRows(s).map((r) => r.label);
    const at = labels.indexOf(t("menu.pointForAi"));
    expect(at).toBeGreaterThan(labels.indexOf(t("menu.deleteMacro")));
    expect(labels[at + 1]).toBe(t("menu.clearAiPoint"));
  });

  it("opens the box with the note kept, and clears only while a point is kept", () => {
    const s = linked();
    const sent: Command[] = [];
    const row = (id: string) => editRows(s, sent).find((r) => r.id === id)!;
    expect(row("menu.pointForAi").usable).toBe(true);
    expect(row("menu.clearAiPoint").usable).toBe(false);
    row("menu.pointForAi").run!();
    expect(aiPointBox.open?.start).toBe("");
    expect(sent).toEqual([]);

    s.workspace.aiPoint = { note: "ここ" };
    row("menu.pointForAi").run!();
    expect(aiPointBox.open?.start).toBe("ここ");
    expect(row("menu.clearAiPoint").usable).toBe(true);
    row("menu.clearAiPoint").run!();
    expect(sent).toEqual([{ type: "clearAiPoint" }]);
  });

  it("cannot be used while the AI link is off, and says why", () => {
    const s = structuredClone(fakeState());
    s.workspace.aiPoint = { note: "x" };
    for (const id of ["menu.pointForAi", "menu.clearAiPoint"]) {
      const row = editRows(s).find((r) => r.id === id)!;
      expect(row.usable, id).toBe(false);
      expect(row.hint, id).toBe(t("aiPoint.needsLink"));
    }
  });

  it("is in the command palette", () => {
    const s = linked();
    const op = paletteOperations(s, depsOf(s, []), "other").find((o) => o.id === "menu.pointForAi");
    expect(op).toMatchObject({ label: t("menu.pointForAi"), where: t("menu.edit"), usable: true });
  });
});

describe("right-click menus", () => {
  it("a track's selects it first, then opens the box", () => {
    const s = linked();
    s.song.playTarget = s.song.tracks[0]!.id;
    const other = s.song.tracks[1] ?? s.song.tracks[0]!;
    const sent: Command[] = [];
    const entries = trackContextMenu(s, other, false, (c) => void sent.push(c), (l) => l, [other.id], { x: 10, y: 20 });
    const row = entries.find((e) => e.kind === "row" && e.label === "menu.pointForAi");
    expect(row?.kind).toBe("row");
    if (row?.kind !== "row") return;
    row.run();
    if (other.id !== s.song.playTarget) expect(sent).toEqual([{ type: "selectTrack", track: other.id, fromArm: false }]);
    expect(aiPointBox.open?.at).toEqual({ x: 10, y: 20 });
  });

  it("the row is disabled with the link off", () => {
    const s = structuredClone(fakeState());
    const row = aiPointMenuRow(s, { x: 0, y: 0 }, () => {});
    expect(row.usable).toBe(false);
    expect(row.hint).toBe(t("aiPoint.needsLink"));
  });
});

describe("the note box", () => {
  let mounted: Record<string, unknown> | null = null;
  beforeEach(() => {
    app.reset();
    app.setState(linked());
    mounted = mount(AiPointBox, { target: document.body });
    flushSync();
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
  });
  const field = () => document.querySelector<HTMLInputElement>('[data-test="ai-point-note"]');
  const press = (key: string) => field()!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));

  it("Enter sends the note and closes", () => {
    openAiPointBox(app.current.state!, { x: 0, y: 0 });
    flushSync();
    expect(field()?.placeholder).toBe(t("aiPoint.noteLabel"));
    field()!.value = "このベース";
    field()!.dispatchEvent(new Event("input", { bubbles: true }));
    press("Enter");
    flushSync();
    expect(app.sent.at(-1)).toEqual({ type: "pointForAi", note: "このベース" });
    expect(field()).toBeNull();
  });

  it("the box stops at as many characters as Rust keeps, also for characters of two UTF-16 units", () => {
    openAiPointBox(app.current.state!, { x: 0, y: 0 });
    flushSync();
    expect(field()!.hasAttribute("maxlength")).toBe(false);
    field()!.value = "𠮷".repeat(AI_NOTE_MAX + 5);
    field()!.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(field()!.value).toBe("𠮷".repeat(AI_NOTE_MAX));
  });

  it("an empty note is fine; Esc sends nothing", () => {
    openAiPointBox(app.current.state!, { x: 0, y: 0 });
    flushSync();
    press("Escape");
    flushSync();
    expect(field()).toBeNull();
    expect(app.sent).toEqual([]);
    expect(pointCommand("")).toEqual({ type: "pointForAi", note: "" });
  });
});

describe("the fake", () => {
  it("keeps the note trimmed and says so; nothing while the link is off; clear takes it away", () => {
    const s = linked();
    const changes = reduceAiPoint(s, { type: "pointForAi", note: "  跳ねさせて " })!;
    expect(changes).toContainEqual({ section: "workspace", value: { ...s.workspace, aiPoint: { note: "跳ねさせて" } } });
    expect(changes).toContainEqual({ section: "status", value: { message: { id: "pointedForAi" } } });
    s.workspace.aiPoint = { note: "跳ねさせて" };
    expect(reduceAiPoint(s, { type: "clearAiPoint" })).toEqual([{ section: "workspace", value: { ...s.workspace, aiPoint: null } }]);
    const off = structuredClone(fakeState()) as FakeState;
    expect(reduceAiPoint(off, { type: "pointForAi", note: "x" })).toEqual([]);
  });

  it("the scene shows the status line's words", () => {
    const s = scene("r14AI4");
    expect(s.aiLink.on).toBe(true);
    expect(s.workspace.aiPoint?.note).toBe("ここのベースをもっと跳ねさせて");
  });
});
