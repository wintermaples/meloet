// Grooves: the rows of 「型」, which rows of the quantize panel a choice leaves usable, the commands of the panel,
// 「ノリの親にする」 of the track menu, the fake, the step names and the notices.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, GroovesView } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { FAKE_BUILTIN_GROOVES, fakeGrooves, reduceGrooves } from "../../../scenes/fakeR14E1";
import { decodeTake } from "../../../src/bridge/take";
import { GROOVES_MAX } from "../../../src/bridge/types";
import { stepNameText } from "../../../src/features/history/stepText";
import type { MenuEntry, MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import { grooveChoice, grooveLabel, grooveRows, grooveUses, grooveValue, setGrooveCommand } from "../../../src/features/pianoroll/groove";
import NoteInspector from "../../../src/features/pianoroll/NoteInspector.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { trackContextMenu } from "../../../src/features/tracks/trackMenu";
import { t } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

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
});
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const off = (sel: string) => q(sel)!.getAttribute("aria-disabled") === "true";

async function scene(name: string, edit?: (s: AppState) => void): Promise<AppState> {
  const s = structuredClone(fakeScene(name)!.state);
  edit?.(s);
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  return s;
}
function show(component: Component): void {
  mounted = mount(component, { target });
  flushSync();
}

const kept: GroovesView = {
  ...fakeGrooves(),
  stored: [
    { id: 31, name: "ドラム" },
    { id: 40, name: "ベース" },
  ],
  parent: 2,
};

describe("the rows of 「型」", () => {
  it("なし, the built-in ones, the kept ones under a heading, ノリの親", () => {
    const rows = grooveRows(kept).map((r) => ("heading" in r ? `# ${r.heading}` : `${r.label}${r.usable === false ? " (off)" : ""}`));
    expect(rows).toEqual([
      "なし",
      "ハネる 16 分 ・ 軽め",
      "ハネる 16 分",
      "ハネる 16 分 ・ 強め",
      "ハネる 8 分",
      "後ろノリ",
      "前のめり",
      "# 取り出したノリ",
      "ドラム",
      "ベース",
      "ノリの親",
    ]);
    // No kept groove: no heading. No parent: the row cannot be chosen.
    const bare = grooveRows(fakeGrooves());
    expect(bare.some((r) => "heading" in r)).toBe(false);
    expect(bare.at(-1)).toMatchObject({ value: "parent", usable: false });
    // A built-in groove this screen has no name for shows its id.
    expect(grooveRows({ ...fakeGrooves(), builtin: ["later"] })[1]).toMatchObject({ label: "later" });
  });

  it("a row's value names its choice, both ways", () => {
    for (const choice of [{ kind: "grid" }, { kind: "builtin", id: "swing8" }, { kind: "stored", id: 31 }, { kind: "parent" }] as const) {
      expect(grooveChoice(grooveValue(choice))).toEqual(choice);
    }
  });

  it("what the row shows, and which rows a choice leaves usable", () => {
    const with_ = (choice: GroovesView["choice"]): GroovesView => ({ ...kept, choice });
    expect(grooveLabel(with_({ kind: "grid" }))).toBe("なし");
    expect(grooveLabel(with_({ kind: "builtin", id: "laidBack" }))).toBe("後ろノリ");
    expect(grooveLabel(with_({ kind: "stored", id: 40 }))).toBe("ベース");
    expect(grooveLabel(with_({ kind: "parent" }))).toBe("ノリの親");
    expect(grooveUses(with_({ kind: "grid" }))).toEqual({ swing: true, velocity: false, remove: null });
    expect(grooveUses(with_({ kind: "builtin", id: "pushed" }))).toEqual({ swing: false, velocity: true, remove: null });
    expect(grooveUses(with_({ kind: "stored", id: 40 }))).toEqual({ swing: false, velocity: true, remove: 40 });
    expect(grooveUses(with_({ kind: "parent" }))).toEqual({ swing: true, velocity: false, remove: null });
    expect(setGrooveCommand(kept, { velocity: true })).toEqual({ type: "setGroove", choice: { kind: "grid" }, velocity: true });
  });
});

describe("the quantize panel", () => {
  it("with no groove: 「なし」, the swing usable, 「強さも寄せる」 and 「このノリを消す」 not", async () => {
    await scene("pianoRoll");
    show(NoteInspector);
    expect(text(q('[data-test="quantize-groove"]'))).toBe("なし");
    expect(q('[data-test="quantize-swing"]')!.getAttribute("aria-disabled")).toBeNull();
    expect(off('[data-test="quantize-groove-velocity"]')).toBe(true);
    expect(off('[data-test="quantize-groove-delete"]')).toBe(true);
    q('[data-test="quantize-groove-velocity"]')!.click();
    q('[data-test="quantize-groove-delete"]')!.click();
    expect(app.sent).toEqual([]);
  });

  it("the list sends the choice with the velocity as it is", async () => {
    await scene("pianoRoll");
    show(NoteInspector);
    q('[data-test="quantize-groove"]')!.click();
    flushSync();
    const menu = document.querySelector<HTMLElement>('[data-test="quantize-groove-menu"]')!;
    const row = [...menu.querySelectorAll<HTMLElement>("button")].find((b) => b.textContent?.includes("後ろノリ"))!;
    row.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "setGroove", choice: { kind: "builtin", id: "laidBack" }, velocity: false }]);
    expect(document.querySelector('[data-test="quantize-groove-menu"]')).toBeNull();
  });

  it("a kept groove chosen: its name, the swing 「使えない」, the velocity toggle and the delete button work", async () => {
    const s = await scene("r14E1");
    show(NoteInspector);
    expect(text(q('[data-test="quantize-groove"]'))).toBe("ドラム イントロ");
    const swing = q('[data-test="quantize-swing"]')!;
    expect(swing.getAttribute("aria-disabled")).toBe("true");
    expect(swing.tabIndex).toBe(-1);
    // Pressing the bar or ← → changes nothing.
    swing.dispatchEvent(new MouseEvent("pointerdown", { button: 0, bubbles: true }));
    swing.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    expect(app.sent).toEqual([]);
    const velocity = q('[data-test="quantize-groove-velocity"]')!;
    expect(velocity.getAttribute("aria-pressed")).toBe("true");
    velocity.click();
    q('[data-test="quantize-groove-delete"]')!.click();
    q('[data-test="quantize-groove-extract"]')!.click();
    expect(app.sent).toEqual([
      { type: "setGroove", choice: { kind: "stored", id: 1000 }, velocity: false },
      { type: "deleteGroove", id: 1000 },
      { type: "extractGroove", clip: s.arrange.pianoRollClip },
    ]);
  });

  it("while recording nothing is taken out or deleted", async () => {
    await scene("r14E1", (s) => (s.transport.state = "recording"));
    show(NoteInspector);
    expect(off('[data-test="quantize-groove-extract"]')).toBe(true);
    expect(off('[data-test="quantize-groove-delete"]')).toBe(true);
    q('[data-test="quantize-groove-extract"]')!.click();
    q('[data-test="quantize-groove-delete"]')!.click();
    expect(app.sent).toEqual([]);
  });
});

describe("「ノリの親にする」 of the track menu", () => {
  const rowsOf = (entries: readonly MenuEntry[]) => entries.filter((e): e is MenuRow => e.kind === "row");
  const row = (s: AppState, track: number, sent: Command[]) =>
    rowsOf(trackContextMenu(s, s.song.tracks[track]!, false, (c) => sent.push(c), (k) => k)).find((r) => r.label === "menu.grooveParent")!;

  it("is checked on the parent; pressing gives the mark, pressing the parent takes it off", () => {
    const s = structuredClone(fakeScene("r14E1")!.state);
    const other = { ...structuredClone(s.song.tracks[0]!), id: 77, clips: [] };
    s.song.tracks = [s.song.tracks[0]!, other];
    s.pianoRoll.grooves.parent = other.id;
    const sent: Command[] = [];
    const [first, second] = [row(s, 0, sent), row(s, 1, sent)];
    expect([first.checked, second.checked]).toEqual([false, true]);
    first.run();
    second.run();
    expect(sent).toEqual([
      { type: "setGrooveParent", track: s.song.tracks[0]!.id },
      { type: "setGrooveParent", track: null },
    ]);
    s.transport.state = "countIn";
    expect(row(s, 0, sent).usable).toBe(false);
  });
});

describe("the fake", () => {
  const names = (g: GroovesView) => g.stored.map((x) => x.name);
  const clipName = (id: number) => (id === 5 ? "イントロ" : null);
  const run = (g: GroovesView, c: Command) => reduceGrooves(g, c, clipName, [1, 2]);

  it("lists the built-in grooves as Rust does", () => {
    expect(fakeGrooves().builtin).toEqual(FAKE_BUILTIN_GROOVES);
    expect(fakeScene("pianoRoll")!.state.pianoRoll.grooves).toEqual(fakeGrooves());
  });

  it("takes a choice only when it names something", () => {
    const g = fakeGrooves();
    expect(run(g, { type: "setGroove", choice: { kind: "builtin", id: "swing8" }, velocity: true })).toMatchObject({
      choice: { kind: "builtin", id: "swing8" },
      velocity: true,
    });
    for (const choice of [{ kind: "builtin", id: "x" }, { kind: "stored", id: 3 }, { kind: "parent" }] as const) {
      expect(run(g, { type: "setGroove", choice, velocity: true })).toBe(g);
    }
  });

  it("a groove taken out is the chosen one, named after the clip; deleting the chosen one goes back to 「なし」", () => {
    let g = run(fakeGrooves(), { type: "extractGroove", clip: 5 });
    g = run(g, { type: "extractGroove", clip: 5 });
    expect(names(g)).toEqual(["イントロ", "イントロ 2"]);
    expect(g.choice).toEqual({ kind: "stored", id: g.stored[1]!.id });
    expect(run(g, { type: "extractGroove", clip: 99 })).toBe(g);
    g = run(g, { type: "deleteGroove", id: g.stored[1]!.id });
    expect(names(g)).toEqual(["イントロ"]);
    expect(g.choice).toEqual({ kind: "grid" });
    let full = fakeGrooves();
    for (let i = 0; i < GROOVES_MAX + 2; i++) full = run(full, { type: "extractGroove", clip: 5 });
    expect(full.stored.length).toBe(GROOVES_MAX);
    expect(new Set(full.stored.map((x) => x.id)).size).toBe(GROOVES_MAX);
  });

  it("the parent: a track of the song, and taking the mark off ends 「ノリの親」 as the choice", () => {
    let g = run(fakeGrooves(), { type: "setGrooveParent", track: 9 });
    expect(g.parent).toBeNull();
    g = run(g, { type: "setGrooveParent", track: 2 });
    g = run(g, { type: "setGroove", choice: { kind: "parent" }, velocity: false });
    expect(g).toMatchObject({ parent: 2, choice: { kind: "parent" } });
    g = run(g, { type: "setGrooveParent", track: null });
    expect(g).toMatchObject({ parent: null, choice: { kind: "grid" } });
  });
});

describe("the words", () => {
  it("the step names, in both languages", () => {
    expect(stepNameText({ kind: "extractGroove" })).toBe("ノリを取り出す");
    expect(stepNameText({ kind: "deleteGroove" })).toBe("取り出したノリを消す");
    expect(stepNameText({ kind: "setGrooveParent", on: true })).toBe("ノリの親にする");
    expect(stepNameText({ kind: "setGrooveParent", on: false })).toBe("ノリの親をやめる");
    expect(enStepNames.extractGroove).toBe("Take the groove");
    expect(enTexts["history.grooveParentOff"]).toBe("Stop being the groove parent");
  });

  it("the notices of the status line", async () => {
    const say = async (message: AppState["status"]["message"]) => {
      if (mounted) unmount(mounted);
      await scene("pianoRoll", (s) => (s.status.message = message));
      show(StatusLine);
      return text(target);
    };
    expect(await say({ id: "grooveTaken", name: "ドラム" })).toContain(t("msg.grooveTaken", { name: "ドラム" }));
    expect(await say({ id: "grooveNotTaken", why: "noHits" })).toContain(t("msg.grooveNotTaken.noHits"));
    expect(await say({ id: "grooveNotTaken", why: "full" })).toContain("取り出したノリは 32 個まで残せます");
    expect(await say({ id: "grooveNotTaken", why: "unreadable" })).toContain(t("msg.grooveNotTaken.unreadable"));
  });
});
