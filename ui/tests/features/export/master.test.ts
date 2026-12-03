// 「マスター」 of a 「トラックごと」 export in an audio format, 「通さない」 (at first) or 「通す」; the check's hint for
// files that do not go through the master.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, ExportCheck } from "../../../src/bridge";
import { fakeScene, reduceExport, type FakeState } from "../../../scenes/fake";
import ExportDialog from "../../../src/features/export/ExportDialog.svelte";
import { checkLines, type CheckLine } from "../../../src/features/export/exportText";
import { exportShown } from "../../../src/state/exportShown.svelte";
import { t, useLanguage } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string) => fakeScene(name)!.state as FakeState;
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const lineText = (line: CheckLine) => (line.kind === "text" ? line.parts.map((p) => p.text).join("") : `${line.percent} %`);

/** Sends the intents in order and returns the state with the changed regions put in. */
function after(state: FakeState, ...commands: Command[]): FakeState {
  let s = state;
  for (const command of commands) {
    const changes = reduceExport(s, command);
    expect(changes, command.type).not.toBeNull();
    s = structuredClone(s);
    for (const c of changes!) (s as unknown as Record<string, unknown>)[c.section] = c.value;
  }
  return s;
}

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
function show(state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(ExportDialog, { target });
  flushSync();
}
const q = <T extends HTMLElement = HTMLElement>(sel: string) => target.querySelector<T>(sel);

describe("the row 「マスター」", () => {
  it("only for 「トラックごと」 of an audio format, right under 「形」; 「通さない」 at first", () => {
    show(scene("exportDialog"));
    expect(q('[data-test="export-master"]')).toBeNull();

    show(scene("r13P4"));
    const row = q('[data-test="export-master"]')!;
    expect(row.previousElementSibling?.textContent).toContain(t("export.format"));
    expect(text(row.querySelector(".label"))).toBe("マスター");
    const without = q<HTMLButtonElement>('[data-test="export-master-without"]')!;
    const through = q<HTMLButtonElement>('[data-test="export-master-through"]')!;
    expect([text(without), text(through)]).toEqual(["通さない", "通す"]);
    expect([without.classList.contains("on"), through.classList.contains("on")]).toEqual([true, false]);

    // Not under MIDI, which renders nothing.
    show(after(scene("r13P4"), { type: "setExport", change: { kind: "format", format: "midi" } }));
    expect(q('[data-test="export-master"]')).toBeNull();
  });

  it("sends the choice; the fake keeps it whatever the range and the format", () => {
    show(scene("r13P4"));
    q<HTMLButtonElement>('[data-test="export-master-through"]')!.click();
    expect(app.sent).toEqual([{ type: "setExport", change: { kind: "master", master: "through" } }] satisfies Command[]);

    const s = after(
      scene("r13P4"),
      { type: "setExport", change: { kind: "master", master: "through" } },
      { type: "setExport", change: { kind: "range", range: "song" } },
      { type: "setExport", change: { kind: "format", format: "midi" } },
      { type: "setExport", change: { kind: "format", format: "flac" } },
      { type: "setExport", change: { kind: "range", range: "tracks" } },
    );
    expect(s.export.dialog!.master).toBe("through");
    show(s);
    expect(q('[data-test="export-master-through"]')!.classList.contains("on")).toBe(true);
  });
});

describe("the check of files that do not go through the master", () => {
  const over: ExportCheck = { state: "done", peakDb: 1.4, clips: true, over: 2, lufs: null, truePeakDb: null };
  const shown = { loudness: "asIs", loudnessResult: null } as const;

  it("points at the track faders for 「通さない」, at the master for 「通す」 and for one file", () => {
    const hint = (d: Parameters<typeof checkLines>[1]) => lineText(checkLines(over, d).at(-1)!);
    expect(hint({ ...shown, range: "tracks", master: "without" })).toBe("マスターを通さないので、トラックのフェーダーを下げてください。");
    expect(hint({ ...shown, range: "tracks", master: "through" })).toBe(t("export.checkOverHint"));
    expect(hint({ ...shown, range: "song", master: "without" })).toBe(t("export.checkOverHint"));
    expect(hint(null)).toBe(t("export.checkOverHint"));
    const counting: ExportCheck = { state: "counting", percent: 38, peakDb: 1.4, clips: true, over: 1, lufs: null, truePeakDb: null };
    expect(lineText(checkLines(counting, { ...shown, range: "tracks", master: "without" }).at(-1)!)).toBe(t("export.checkOverHintTracks"));
  });

  it("in the dialog: the count of every file together, then the hint", () => {
    show(scene("r13P4"));
    const lines = [...q('[data-test="export-check"]')!.querySelectorAll('[data-test="export-check-line"]')].map(text);
    // The space after 「いちばん大きい所」 is a margin, not text.
    expect(lines).toEqual([
      "いちばん大きい所+1.4 dB",
      "0 dB をこえる所が 2 か所あります（いちばん大きい所 +1.4 dB）。音が割れます。",
      "マスターを通さないので、トラックのフェーダーを下げてください。",
    ]);
  });

  it("in English", () => {
    useLanguage("en");
    try {
      expect([t("export.master"), t("export.masterWithout"), t("export.masterThrough")]).toEqual(["Master", "Leave out", "Go through"]);
      expect(t("export.checkOverHintTracks")).toBe("The files do not go through the master: lower the track faders.");
    } finally {
      useLanguage("ja");
    }
  });
});
