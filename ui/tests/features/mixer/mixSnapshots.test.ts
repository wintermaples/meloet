// Mix snapshots and hearing an old mix: the list of 「残したミックス ▾」 (and 「トラック ▸ 残したミックス ▸」), the
// name box, the commands of the history band's rows, the box while a mix is heard, the fake, and the step names.
import { flushSync, mount, tick, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, HistoryRow, MixListenView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { reduceMixListen, reduceMixSnapshots } from "../../../scenes/fakeR14M10";
import { MIX_SNAPSHOT_NAME_MAX, MIX_SNAPSHOTS_MAX, mixSnapshotName } from "../../../src/bridge/mixSnapshots";
import { stepNameText } from "../../../src/features/history/stepText";
import LowerBand from "../../../src/shell/LowerBand.svelte";
import { closeContextMenu, contextMenu, listEntries, type MenuEntry, type MenuRow } from "../../../src/parts/menu/contextMenu.svelte";
import { topMenus, type ListRow } from "../../../src/shell/menu/menus";
import MixListenBox from "../../../src/features/mixer/MixListenBox.svelte";
import { heardHere, listenStepCommand, mixListenButtons, mixListenNotes, mixListenTitle, sameMix } from "../../../src/features/mixer/mixListen";
import { closeMixSnapshotBox, mixSnapshotBox, mixSnapshotBoxResult, mixSnapshotBoxUse, mixSnapshotEntries } from "../../../src/features/mixer/mixSnapshots.svelte";
import MuteSetBox from "../../../src/features/mixer/MuteSetBox.svelte";
import { dragReading } from "../../../src/state/drag.svelte";
import type { KeyDeps } from "../../../src/commands/keydown";
import { t, textLanguage } from "../../../src/text";
import { enStepNames, enTexts } from "../../../src/text/en";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const busy = (s: FakeState): FakeState => ({ ...s, transport: { ...s.transport, state: "recording" } });
const rowsOf = (entries: readonly MenuEntry[]) => entries.filter((e): e is MenuRow => e.kind === "row");
const shape = (entries: readonly MenuEntry[]): string[] =>
  entries.map((e) => (e.kind === "separator" ? "---" : `${e.text ?? t(e.label)}${e.checked ? " ✓" : ""}${e.sub ? " ▸" : ""}${e.usable ? "" : " (off)"}`));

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
  closeContextMenu();
  closeMixSnapshotBox();
  flushSync();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}

describe("the list of 「残したミックス ▾」", () => {
  it("with no snapshot holds only 「今のミックスを残す…」, which opens the name box", () => {
    const s = scene("mixerMuteSets");
    const entries = mixSnapshotEntries(s, () => {}, { x: 4, y: 8 });
    expect(shape(entries)).toEqual(["今のミックスを残す…"]);
    rowsOf(entries)[0]!.run();
    expect(mixSnapshotBox.open).toEqual({ kind: "save", at: { x: 4, y: 8 } });
  });

  it("lists each snapshot by name, the one as now checked, each with its five rows", () => {
    const s = scene("r14M10");
    const entries = mixSnapshotEntries(s, () => {}, null);
    expect(shape(entries)).toEqual(["今のミックスを残す…", "---", "サビ用 ✓ ▸", "静かめ ▸"]);
    const [, asNow, other] = rowsOf(entries);
    expect(shape(asNow!.sub!)).toEqual(["聞く", "このミックスにする (off)", "今のミックスで上書きする", "名前を変える…", "消す"]);
    expect(shape(other!.sub!)).toEqual(["聞く", "このミックスにする", "今のミックスで上書きする", "名前を変える…", "消す"]);
  });

  it("each row sends its command; 「名前を変える…」 opens the box on the old name", () => {
    const s = scene("r14M10");
    const sent: Command[] = [];
    const sub = rowsOf(rowsOf(mixSnapshotEntries(s, (c) => sent.push(c), null))[2]!.sub!);
    for (const row of sub) row.run();
    const from = { kind: "snapshot", name: "静かめ" } as const;
    expect(sent).toEqual([
      { type: "listenMix", from },
      { type: "applyMix", from, strip: null },
      { type: "saveMixSnapshot", name: "静かめ", overwrite: true },
      { type: "deleteMixSnapshot", name: "静かめ" },
    ]);
    expect(mixSnapshotBox.open).toEqual({ kind: "rename", from: "静かめ", at: null });
  });

  it("at 32 snapshots 「今のミックスを残す…」 is off and says why; every row is off while recording", () => {
    const s = scene("r14M10");
    s.song.mixSnapshots = Array.from({ length: MIX_SNAPSHOTS_MAX }, (_, i) => ({ name: `ミックス ${i + 1}`, asNow: false }));
    const save = rowsOf(mixSnapshotEntries(s, () => {}, null))[0]!;
    expect([save.usable, save.hint]).toEqual([false, "残せるミックスは 32 個までです"]);
    const off = mixSnapshotEntries(busy(scene("r14M10")), () => {}, null);
    expect(rowsOf(off).every((r) => !r.usable && (r.sub ?? []).every((x) => x.kind === "separator" || !x.usable))).toBe(true);
  });

  it("「トラック ▸ 残したミックス ▸」 holds the same list, after 「ミュートのセット ▸」", () => {
    const s = scene("r14M10");
    const deps: KeyDeps = { state: () => s, send: () => {}, nav: { platform: "Linux x86_64" }, playTick: () => 0 };
    const track = topMenus(s, deps, "other").find((m) => m.label === "トラック")!.entries;
    const labels = track.map((e) => (e.kind === "row" ? e.label : "---"));
    expect(labels.indexOf("残したミックス")).toBe(labels.indexOf("ミュートのセット") + 1);
    const sub = (track.find((e): e is ListRow => e.kind === "row" && e.label === "残したミックス")!).sub!;
    const same = listEntries(mixSnapshotEntries(s, () => {}, null));
    const form = (e: (typeof sub)[number]) => (e.kind === "row" ? [e.label, e.checked, e.usable, e.sub?.length] : e.kind);
    expect(sub.map(form)).toEqual(same.map(form));
  });

  it("the button at the head of the mixer band opens the list under it", () => {
    show(LowerBand, scene("r14M10"), { band: "mixer", height: 516 });
    const button = document.querySelector<HTMLElement>('[data-test="mix-snapshots-button"]')!;
    expect(button.textContent?.trim()).toBe("残したミックス ▾");
    button.click();
    expect(shape(contextMenu.open!.entries)).toEqual(shape(mixSnapshotEntries(scene("r14M10"), () => {}, null)));
  });
});

describe("the name box", () => {
  it("names as Rust does: the ends trimmed, 1 to 64 characters, no control characters", () => {
    expect(mixSnapshotName("  サビ  ")).toBe("サビ");
    expect(mixSnapshotName("   ")).toBeNull();
    expect(mixSnapshotName("a".repeat(MIX_SNAPSHOT_NAME_MAX))).toHaveLength(64);
    expect(mixSnapshotName("a".repeat(MIX_SNAPSHOT_NAME_MAX + 1))).toBeNull();
    expect(mixSnapshotName("a\tb")).toBeNull();
  });

  it("Enter saves, writes over a name taken, renames, or says why not", () => {
    const s = scene("r14M10");
    expect(mixSnapshotBoxResult(s, { kind: "save" }, "Aメロ")).toEqual({
      command: { type: "saveMixSnapshot", name: "Aメロ", overwrite: false },
      reading: "Enter で「Aメロ」を残します",
    });
    expect(mixSnapshotBoxResult(s, { kind: "save" }, "静かめ")).toEqual({
      command: { type: "saveMixSnapshot", name: "静かめ", overwrite: true },
      reading: "Enter で「静かめ」を上書きします",
    });
    expect(mixSnapshotBoxResult(s, { kind: "rename", from: "静かめ" }, "サビ用")).toEqual({ command: null, reading: "「サビ用」はもうあります" });
    expect(mixSnapshotBoxResult(s, { kind: "rename", from: "静かめ" }, "静かめ")).toEqual({ command: null, reading: null });
    expect(mixSnapshotBoxResult(s, { kind: "rename", from: "静かめ" }, "Bメロ").command).toEqual({ type: "renameMixSnapshot", name: "静かめ", to: "Bメロ" });
    s.song.mixSnapshots = Array.from({ length: MIX_SNAPSHOTS_MAX }, (_, i) => ({ name: `${i}`, asNow: false }));
    expect(mixSnapshotBoxResult(s, { kind: "save" }, "もう 1 つ")).toEqual({ command: null, reading: "残せるミックスは 32 個までです" });
  });

  it("the mute set box with the snapshots' use: Enter sends one saveMixSnapshot and closes", async () => {
    show(MuteSetBox, scene("r14M10"), { use: mixSnapshotBoxUse });
    mixSnapshotBox.open = { kind: "save", at: { x: 0, y: 0 } };
    flushSync();
    await tick();
    const field = () => document.querySelector<HTMLInputElement>('[data-test="mix-snapshot-name"]');
    expect(field()!.getAttribute("aria-label")).toBe("残すミックスの名前");
    field()!.value = "Aメロ";
    field()!.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(dragReading.text).toBe("Enter で「Aメロ」を残します");
    field()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(app.sent).toEqual([{ type: "saveMixSnapshot", name: "Aメロ", overwrite: false }]);
    expect(field()).toBeNull();
  });
});

const row = (index: number, step = index): HistoryRow => ({ index, step, name: { kind: "setGain" }, what: { kind: "none" }, place: { kind: "mixer" } });
const level: MixListenView["level"] = { matched: true, over: { kind: "here" }, bars: { from: 1, to: 9 }, louderDb: null, state: { kind: "idle" } };
const heard = (change: Partial<MixListenView> = {}): MixListenView => ({
  from: { kind: "step", index: 11, step: 11 },
  then: true,
  strips: 3,
  passed: 1,
  lost: 2,
  level,
  ...change,
});

describe("the history band's rows", () => {
  it("「ミックスだけこの時にして聞く」 sends ListenMix of the row's index and step, nothing for a row not here yet", () => {
    expect(listenStepCommand(7, row(7, 31))).toEqual({ type: "listenMix", from: { kind: "step", index: 7, step: 31 } });
    expect(listenStepCommand(7, undefined)).toBeNull();
    expect(listenStepCommand(7, null)).toBeNull();
  });

  it("the row whose mix is heard is the same index and the same step", () => {
    expect(heardHere(heard(), 11, row(11))).toBe(true);
    expect(heardHere(heard(), 11, row(11, 12))).toBe(false);
    expect(heardHere(heard(), 10, row(10))).toBe(false);
    expect(heardHere(null, 11, row(11))).toBe(false);
    expect(heardHere(heard({ from: { kind: "snapshot", name: "11" } }), 11, row(11))).toBe(false);
    expect(sameMix({ kind: "snapshot", name: "a" }, { kind: "snapshot", name: "a" })).toBe(true);
  });
});

describe("the box while a mix is heard", () => {
  it("says which mix", () => {
    expect(mixListenTitle(heard())).toBe("11 手目のミックスで聞いています");
    expect(mixListenTitle(heard({ from: { kind: "snapshot", name: "サビ用" } }))).toBe("「サビ用」のミックスで聞いています");
  });

  it("has only the notes that apply", () => {
    expect(mixListenNotes(heard())).toEqual([
      "この時になかったエフェクト 1 個は、とばして鳴らしています",
      "この時にあったエフェクト 2 個は、今の曲にないので鳴りません",
    ]);
    expect(mixListenNotes(heard({ strips: 0, passed: 0, lost: 0 }))).toEqual(["今のミックスと同じです"]);
    expect(mixListenNotes(heard({ passed: 0, lost: 0 }))).toEqual([]);
  });

  it("its buttons: the whole mix, the selected track only, stop; off when the mix is the same as now or no track is selected", () => {
    const from = heard().from;
    const pick = (b: ReturnType<typeof mixListenButtons>) => b.map((x) => [t(x.label), x.command, x.usable]);
    expect(pick(mixListenButtons(heard(), { playTarget: 4 }))).toEqual([
      ["この時のミックスにする", { type: "applyMix", from, strip: null }, true],
      ["選んだトラックだけ", { type: "applyMix", from, strip: { kind: "track", id: 4 } }, true],
      ["やめる", { type: "endListenMix" }, true],
    ]);
    expect(mixListenButtons(heard(), { playTarget: null }).map((b) => b.usable)).toEqual([true, false, true]);
    expect(mixListenButtons(heard({ strips: 0 }), { playTarget: 4 }).map((b) => b.usable)).toEqual([false, false, true]);
  });

  it("shows while a mix is heard, and each press sends one intent", () => {
    show(MixListenBox, scene("r14M10"));
    expect(document.querySelector('[data-test="mix-listen-box"]')).toBeNull();
    const s = scene("r14M10Listen");
    show(MixListenBox, s);
    const q = (id: string) => document.querySelector<HTMLButtonElement>(`[data-test="${id}"]`)!;
    expect(q("mix-listen-title").textContent).toBe("11 手目のミックスで聞いています");
    expect([...document.querySelectorAll('[data-test="mix-listen-note"]')].length).toBe(2);
    expect(q("mix-listen-then").getAttribute("aria-pressed")).toBe("true");
    q("mix-listen-now").click();
    q("mix-listen-then").click();
    q("mix-listen-apply").click();
    q("mix-listen-apply-track").click();
    q("mix-listen-end").click();
    const from = { kind: "step", index: 11, step: 11 } as const;
    expect(app.sent).toEqual([
      { type: "setListenMixThen", then: false },
      { type: "setListenMixThen", then: true },
      { type: "applyMix", from, strip: null },
      { type: "applyMix", from, strip: { kind: "track", id: s.song.playTarget! } },
      { type: "endListenMix" },
    ]);
  });
});

describe("the fake", () => {
  it("saves, writes over, renames and deletes as one step each", () => {
    let s = scene("r14M10");
    const step = (c: Command) => {
      const r = reduceMixSnapshots(s, c)!;
      for (const ch of r.changes) Object.assign(s, { [ch.section]: ch.value });
      return r.row;
    };
    expect(step({ type: "saveMixSnapshot", name: " Aメロ ", overwrite: false })).toMatchObject({ index: 15, name: { kind: "saveMixSnapshot" }, what: { kind: "name", name: "Aメロ" } });
    expect(s.song.mixSnapshots.map((x) => x.name)).toEqual(["サビ用", "静かめ", "Aメロ"]);
    expect(step({ type: "saveMixSnapshot", name: "静かめ", overwrite: false })).toBeNull();
    expect(step({ type: "saveMixSnapshot", name: "静かめ", overwrite: true })).toMatchObject({ name: { kind: "saveMixSnapshot" } });
    expect(step({ type: "renameMixSnapshot", name: "静かめ", to: "サビ用" })).toBeNull();
    expect(step({ type: "renameMixSnapshot", name: "静かめ", to: "Bメロ" })).toMatchObject({ what: { kind: "renamed", from: "静かめ", to: "Bメロ" } });
    expect(step({ type: "deleteMixSnapshot", name: "Bメロ" })).toMatchObject({ what: { kind: "name", name: "Bメロ" } });
    expect(s.song.mixSnapshots.map((x) => x.name)).toEqual(["サビ用", "Aメロ"]);
    expect(s.song.undoCount).toBe(18);
    s = busy(s);
    expect(step({ type: "deleteMixSnapshot", name: "Aメロ" })).toBeNull();
  });

  it("hears a mix, switches 「この時」「今」, and ends on 「やめる」, Esc or applying (applying is a step)", () => {
    const s = scene("r14M10");
    const land = (changes: ReturnType<typeof reduceMixListen>) => {
      for (const ch of changes ?? []) Object.assign(s, { [ch.section]: ch.value });
    };
    land(reduceMixListen(s, { type: "listenMix", from: { kind: "snapshot", name: "静かめ" } }));
    expect(s.workspace.mixListen).toMatchObject({ from: { kind: "snapshot", name: "静かめ" }, then: true });
    land(reduceMixListen(s, { type: "setListenMixThen", then: false }));
    expect(s.workspace.mixListen!.then).toBe(false);
    land(reduceMixListen(s, { type: "back" }));
    expect(s.workspace.mixListen).toBeNull();
    expect(reduceMixListen(s, { type: "back" })).toBeNull();
    land(reduceMixListen(s, { type: "listenMix", from: { kind: "snapshot", name: "サビ用" } }));
    expect(s.workspace.mixListen!.strips).toBe(0);
    land(reduceMixListen(s, { type: "endListenMix" }));
    expect(s.workspace.mixListen).toBeNull();
    land(reduceMixListen(s, { type: "listenMix", from: { kind: "step", index: 3, step: 3 } }));
    const applied = reduceMixSnapshots(s, { type: "applyMix", from: { kind: "step", index: 3, step: 3 }, strip: { kind: "track", id: s.song.tracks[1]!.id } })!;
    land(applied.changes);
    expect(s.workspace.mixListen).toBeNull();
    expect(applied.row).toMatchObject({ name: { kind: "applyMix" }, what: { kind: "strip", strip: { kind: "track", track: { number: 2 } } } });
    expect(reduceMixListen(s, { type: "listenMix", from: { kind: "snapshot", name: "ない" } })).toEqual([]);
  });
});

describe("the wording", () => {
  it("names the steps", () => {
    expect(["saveMixSnapshot", "deleteMixSnapshot", "renameMixSnapshot", "applyMix"].map((kind) => stepNameText({ kind } as never))).toEqual([
      "ミックスを残す",
      "残したミックスを消す",
      "残したミックスの名前を変える",
      "この時のミックスにする",
    ]);
    expect(enStepNames.applyMix).toBe("Use the mix of then");
  });

  it("uses the decided words, and has every key in English", () => {
    expect(textLanguage()).toBe("ja");
    expect(["history.listenMix", "history.mixHeard", "mixer.mixSnapshots", "mixListen.then", "mixListen.now"].map((k) => t(k as never))).toEqual([
      "ミックスだけこの時にして聞く",
      "このミックスで聞いています",
      "残したミックス ▾",
      "この時",
      "今",
    ]);
    for (const k of ["mixer.mixSnapshots", "mixListen.titleStep", "mixListen.passed", "mixListen.lost", "history.listenMix"]) expect(enTexts[k as keyof typeof enTexts]).toBeTruthy();
  });
});
