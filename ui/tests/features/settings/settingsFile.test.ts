// 「設定を書き出す…」 and 「設定を読み込む…」 at the bottom of the settings window, and
// the status line's notices of the settings file.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, StatusMessage } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes/fake";
import SettingsDialog from "../../../src/features/settings/SettingsDialog.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { t } from "../../../src/text";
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
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);

describe("wording", () => {
  it("is the owner's for the buttons", () => {
    expect([t("button.exportSettings"), t("button.importSettings")]).toEqual(["設定を書き出す…", "設定を読み込む…"]);
  });
});

describe("the bottom of the settings window", () => {
  for (const name of ["settings", "settingsAdvFixed"]) {
    it(`has the two buttons on the left, before the others (${name})`, () => {
      show(SettingsDialog, scene(name));
      const buttons = [...target.querySelectorAll<HTMLElement>(".foot button")];
      expect(buttons.slice(0, 2).map((b) => b.dataset.test)).toEqual(["settings-export", "settings-import"]);
      expect(buttons.slice(0, 2).map((b) => text(b))).toEqual(["設定を書き出す…", "設定を読み込む…"]);
      expect(buttons.length).toBeGreaterThan(2);
    });
  }

  it("each press sends one intent and changes nothing on the screen by itself", () => {
    show(SettingsDialog, scene("settings"));
    const before = target.innerHTML;
    q('[data-test="settings-export"]')!.click();
    q('[data-test="settings-import"]')!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "exportSettings" }, { type: "importSettings" }]);
    expect(target.innerHTML).toBe(before);
  });
});

describe("the status line", () => {
  const cases: [StatusMessage, string][] = [
    [{ id: "settingsExported" }, "設定を書き出しました"],
    [{ id: "settingsNotExported" }, "設定を書き出せませんでした"],
    [{ id: "settingsImported" }, "設定を読み込みました"],
    [{ id: "settingsUnreadable" }, "設定のファイルを読めませんでした"],
  ];
  for (const [message, said] of cases) {
    it(`says ${message.id}`, () => {
      const s = scene("settings");
      s.workspace.settings = null;
      s.status.message = message;
      show(StatusLine, s);
      expect(text(q(".message"))).toBe(said);
    });
  }
});
