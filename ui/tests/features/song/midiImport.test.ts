// MIDI files brought in from the screen. 「ファイル ▸ MIDI を読みこむ…」, a MIDI file dropped on the arrange (the frame
// on a new row from the head of the bar), the question about the file's tempo and time signature, and the status line's notices.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, StatusMessage } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import { FAKE_MIDI_ASK, FAKE_MIDI_DROP, reduceMidiImport } from "../../../scenes/fakeR14X1";
import { dropFramed, midiDropTarget } from "../../../src/features/arrange/fileDrag.svelte";
import FileDropNotice from "../../../src/features/arrange/FileDropNotice.svelte";
import MidiAskDialog from "../../../src/features/song/MidiAskDialog.svelte";
import { topMenus, type ListEntry, type ListRow } from "../../../src/shell/menu/menus";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { dialogInFront } from "../../../src/commands/back";
import { t } from "../../../src/text";
import { TempoMap } from "../../../src/time/tempoMap";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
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
function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const depsOf = (state: AppState, sent: Command[]): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux x86_64" }, playTick: () => 0 });
const rows = (entries: ListEntry[]) => entries.filter((e): e is ListRow => e.kind === "row");

describe("「ファイル ▸ MIDI を読みこむ…」", () => {
  it("comes after 「音のファイルを入れる…」 and sends one intent; Rust picks the file and the place", () => {
    const s = scene("midiImported");
    const sent: Command[] = [];
    const file = rows(topMenus(s, depsOf(s, sent), "other")[0]!.entries);
    const labels = file.map((r) => r.label);
    const at = labels.indexOf("MIDI を読みこむ…");
    expect(labels[at - 1]).toBe("音のファイルを入れる…");
    expect(file[at]!.usable).toBe(true);
    file[at]!.run!();
    expect(sent).toEqual([{ type: "importMidi" }]);
  });

  it("cannot be used while recording or counting in", () => {
    for (const state of ["recording", "countIn"] as const) {
      const s = scene("midiImported");
      s.transport.state = state;
      const row = rows(topMenus(s, depsOf(s, []), "other")[0]!.entries).find((r) => r.label === t("menu.importMidi"))!;
      expect(row.usable, state).toBe(false);
    }
  });
});

describe("the question about the file's tempo and time signature", () => {
  it("shows the file's and the song's, how often the file changes, and three buttons", () => {
    show(MidiAskDialog, scene("midiAsk"));
    expect(text(q("[data-dialog-head]"))).toBe("テンポと拍子");
    expect(text(q('[data-test="midi-ask-body"]'))).toContain("ドラム.mid のテンポと拍子を、曲に入れますか？");
    expect(text(q('[data-test="midi-ask-file"]'))).toBe("ファイル 100.00 ・ 3/4");
    expect(text(q('[data-test="midi-ask-song"]'))).toBe("曲 96.00 ・ 4/4");
    expect(text(q('[data-test="midi-ask-changes"]'))).toBe("ファイルの中で 2 回変わります");
    const buttons = [...target.querySelectorAll<HTMLButtonElement>(".foot button")];
    expect(buttons.map((b) => text(b))).toEqual(["やめる", "入れない", "入れる"]);
    for (const b of buttons) b.click();
    flushSync();
    expect(app.sent).toEqual([
      { type: "cancelMidiImport" },
      { type: "answerMidiImport", ask: 1, takeTimeline: false },
      { type: "answerMidiImport", ask: 1, takeTimeline: true },
    ]);
  });

  it("says nothing of changes when the file has none, and is not there without a question", () => {
    const s = scene("midiAsk");
    s.workspace.midiAsk = { ...FAKE_MIDI_ASK, changes: 0 };
    show(MidiAskDialog, s);
    expect(q('[data-test="midi-ask-changes"]')).toBeNull();
    show(MidiAskDialog, scene("midiImported"));
    expect(q('[data-test="midi-ask"]')).toBeNull();
  });

  it("has the keys: Enter is 「入れる」, Esc is Rust's back", () => {
    const s = scene("midiAsk");
    expect(dialogInFront(s)).toBe("midiAsk");
    const sent: Command[] = [];
    handleKeydown(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", cancelable: true }), depsOf(s, sent));
    handleKeydown(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", cancelable: true }), depsOf(s, sent));
    // A one-letter key does nothing behind it.
    handleKeydown(new KeyboardEvent("keydown", { key: "s", code: "KeyS", cancelable: true }), depsOf(s, sent));
    expect(sent).toEqual([{ type: "answerMidiImport", ask: 1, takeTimeline: true }, { type: "back" }]);
  });
});

describe("a MIDI file dropped", () => {
  it("says in the box that it goes on new keys tracks from the bar", () => {
    show(FileDropNotice, scene("midiDrop"), { drop: FAKE_MIDI_DROP });
    expect(text(q('[data-test="file-drop-name"]'))).toBe("ドラム.mid");
    expect(text(q('[data-test="file-drop-midi-say"]'))).toBe("落とした小節から、新しい鍵盤のトラックに入れます。");
  });

  it("goes to a new row from the head of the bar under the pointer, as Rust floors it", () => {
    const map = new TempoMap({ tempoBpm: 120, meterNum: 3, meterDen: 4, headRamp: false, tempoPoints: [], meterChanges: [] });
    expect(midiDropTarget(map, 5760 * 2 + 1920, 4)).toEqual({ track: null, row: 4, tick: 5760 * 2 });
    expect(midiDropTarget(map, -10, 0)).toEqual({ track: null, row: 0, tick: 0 });
  });

  it("two or more MIDI files go nowhere: no frame, the box and the line say to drop one at a time; audio with them still has its frame", () => {
    const many = { ...FAKE_MIDI_DROP, addable: false, files: 2, midi: 2 };
    expect(dropFramed(FAKE_MIDI_DROP)).toBe(true);
    expect(dropFramed(many)).toBe(false);
    expect(dropFramed({ ...many, name: "kick.wav", addable: true, files: 3, audio: 1 })).toBe(true);
    show(FileDropNotice, scene("midiDrop"), { drop: many });
    expect(q('[data-test="file-drop-midi-say"]')).toBeNull();
    expect(text(q('[data-test="file-drop-midi-many"]'))).toBe("MIDI のファイルは 1 つずつ落としてください。");
    expect(q(".box.no")).not.toBeNull();
  });
});

describe("the status line", () => {
  const cases: [StatusMessage, string][] = [
    [{ id: "midiImported", file: "ドラム.mid", tracks: 3, notes: 812 }, "ドラム.mid を 3 本の鍵盤のトラックに読みこみました（812 ノート）。"],
    [{ id: "midiUnreadable", file: "a.mid" }, "a.mid は MIDI のファイルとして読めませんでした。"],
    [{ id: "midiNoNotes", file: "a.mid" }, "a.mid にはノートがありません。"],
    [{ id: "midiTooManyNotes", file: "a.mid", max: 50000 }, "a.mid はノートが多すぎます（50000 まで）。"],
    [{ id: "midiDragging" }, "MIDI のファイルを持ってきています ・ 落とすと、枠の小節から新しい鍵盤のトラックに入れます"],
    [{ id: "midiManyDragging" }, "MIDI のファイルは 1 つずつ落としてください"],
  ];
  for (const [message, said] of cases) {
    it(`says ${message.id}`, () => {
      const s = scene("midiImported");
      s.status.message = message;
      show(StatusLine, s);
      expect(text(q(".message"))).toBe(said);
    });
  }
});

describe("the fake", () => {
  it("puts the question up from the menu and takes it away with an answer, a cancel or back", () => {
    const s = scene("midiImported");
    const ws = (changes: ReturnType<typeof reduceMidiImport>) => changes?.find((c) => c.section === "workspace")?.value as AppState["workspace"];
    expect(ws(reduceMidiImport(s, { type: "importMidi" })).midiAsk).toEqual(FAKE_MIDI_ASK);
    const asked = scene("midiAsk");
    expect(reduceMidiImport(asked, { type: "answerMidiImport", ask: 9, takeTimeline: true })).toEqual([]);
    expect(ws(reduceMidiImport(asked, { type: "answerMidiImport", ask: 1, takeTimeline: true })).midiAsk).toBeNull();
    expect(ws(reduceMidiImport(asked, { type: "cancelMidiImport" })).midiAsk).toBeNull();
    expect(ws(reduceMidiImport(asked, { type: "back" })).midiAsk).toBeNull();
    expect(reduceMidiImport(s, { type: "back" })).toBeNull();
  });
});
