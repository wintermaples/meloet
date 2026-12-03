// The recovery file hint and the status line (spec 3 and 6, mock F-Recover1–3).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes/fake";
import RecoveryHint from "../../../src/features/song/RecoveryHint.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { dayAndTime, termParts } from "../../../src/model/format";
import { TIP_DELAY_MS, tipView } from "../../../src/parts/tip.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;

beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1920);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  vi.useRealTimers();
});

function show(component: Component<any>, state: AppState): void {
  app.setState(state);
  mounted = mount(component, { target });
  flushSync();
}

const scene = (name: string, change: (s: AppState) => void = () => {}) => {
  const s = fakeScene(name)!.state;
  change(s);
  return s;
};
const q = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const text = (sel: string) => q(sel)?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const lines = () => [...q('[data-test="recovery-hint"]')!.children].slice(0, 2).map((e) => e.textContent);
const buttons = () => [...document.querySelectorAll<HTMLButtonElement>('[data-test="recovery-hint"] button')];

describe("hint for a restored song (F-Recover1)", () => {
  it("when the PC shut down: the two sentences of spec 6, and save Ctrl S, 「戻さない」", () => {
    show(RecoveryHint, scene("recover1"));
    expect(lines()).toEqual([
      "PC が終わる前の演奏を戻しました。まだ保存していません。",
      "11 月 15 日 22:41 に PC が終わったときの「新しい曲」です。テイク 2 つ。",
    ]);
    // Between text and key is the button gap (space.1).
    expect(buttons().map((b) => b.textContent)).toEqual(["保存するCtrl S", "戻さない"]);
    expect(q('[data-test="recovery-save"] .key')!.textContent).toBe("Ctrl S");
    buttons()[0]!.click();
    buttons()[1]!.click();
    expect(app.sent).toEqual([{ type: "saveSong" }, { type: "discardRecovered" }]);
  });

  it("written in normal use: the owner's two sentences. A saved song shows its name", () => {
    show(
      RecoveryHint,
      scene("recover1", (s) => {
        const r = s.workspace.recovery!;
        if (r.kind === "recovered") Object.assign(r, { cause: "sudden", song: "はじめての曲", takes: 5 });
      }),
    );
    expect(lines()).toEqual([
      "meloet が急に終わる前の演奏を戻しました。まだ保存していません。",
      "11 月 15 日 22:41 の「はじめての曲」です。テイク 5 つ。",
    ]);
  });

  it("with 0 takes, the second sentence ends with「…です。」", () => {
    show(
      RecoveryHint,
      scene("recover1", (s) => {
        const r = s.workspace.recovery!;
        if (r.kind === "recovered") r.takes = 0;
      }),
    );
    expect(lines()[1]).toBe("11 月 15 日 22:41 に PC が終わったときの「新しい曲」です。");
  });

  it("status line: restored from the recovery file, not saved yet (with a term tip)", () => {
    vi.useFakeTimers();
    show(StatusLine, scene("recover1"));
    expect(text(".status .message")).toBe("なおすためのファイルから戻しました ・ まだ保存していません");
    const word = [...document.querySelectorAll<HTMLElement>(".status .message span")].find((s) => s.textContent === "なおすためのファイル")!;
    word.dispatchEvent(new Event("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value?.term).toBe("なおすためのファイル");
    word.dispatchEvent(new Event("pointerleave"));
  });
});

describe("pressed「戻さない」(F-Recover2)", () => {
  it("status line: dropped the restored changes and went back to the last saved form. Can be undone (Ctrl Z)", () => {
    show(StatusLine, scene("recover2"));
    expect(text(".status .message")).toBe("戻した変更をすてて、最後に保存した形にしました。取り消せます（Ctrl Z）");
  });
});

describe("when it cannot be read (F-Recover3)", () => {
  it("two sentences, and open the file location, close. The terms get tips", () => {
    vi.useFakeTimers();
    show(RecoveryHint, scene("recover3"));
    expect(lines()).toEqual([
      "前に保存していない変更がありましたが、なおすためのファイルが読めませんでした。",
      "最後に保存した「はじめての曲」をひらいています。ファイルは消さずに残してあります。",
    ]);
    expect(buttons().map((b) => b.textContent)).toEqual(["ファイルの場所をひらく", "閉じる"]);
    buttons()[0]!.click();
    buttons()[1]!.click();
    expect(app.sent).toEqual([{ type: "showRecoveryFile" }, { type: "dismissHint" }]);
    const word = q('[data-test="recovery-hint"] .strong span')!;
    expect(word.textContent).toBe("なおすためのファイル");
    word.dispatchEvent(new Event("pointerenter"));
    vi.advanceTimersByTime(TIP_DELAY_MS);
    expect(tipView.value?.body).toBe(
      "PC が急に終わったときのために、保存していない変更を急いで書いておくファイル。次に起動したとき、ここから戻せる。",
    );
    word.dispatchEvent(new Event("pointerleave"));
  });

  it("for a song never saved, the second sentence is「新しい曲をひらいています。…」", () => {
    show(RecoveryHint, scene("recover3", (s) => (s.workspace.recovery = { kind: "unreadable", song: null })));
    expect(lines()[1]).toBe("新しい曲をひらいています。ファイルは消さずに残してあります。");
  });

  it.each([
    [true, "なおすためのファイルが読めませんでした ・ 最後に保存した曲をひらいています"],
    [false, "なおすためのファイルが読めませんでした ・ 新しい曲をひらいています"],
  ])("状態行（最後に保存した曲 %s）", (savedSong, expected) => {
    show(StatusLine, scene("recover3", (s) => (s.status.message = { id: "recoveryUnreadable", savedSong })));
    expect(text(".status .message")).toBe(expected);
  });
});

describe("splitting time and terms", () => {
  it("local time, minutes in 2 digits", () => {
    expect(dayAndTime(new Date(2026, 0, 2, 9, 5).getTime())).toEqual({ month: 1, day: 2, time: "9:05" });
  });
  it("splits only where there are terms", () => {
    expect(termParts("あ語い語", "語")).toEqual([
      { text: "あ", term: false },
      { text: "語", term: true },
      { text: "い", term: false },
      { text: "語", term: true },
    ]);
    expect(termParts("なし", "語")).toEqual([{ text: "なし", term: false }]);
  });
});
