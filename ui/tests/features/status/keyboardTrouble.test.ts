// Why a keyboard is not heard (only on Windows): the sentence of each reason, the status line while no keyboard is
// heard, and the keyboard part of the sound settings.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, KeyboardTroubleView } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import SettingsDialog from "../../../src/features/settings/SettingsDialog.svelte";
import StatusLine from "../../../src/features/status/StatusLine.svelte";
import { statusTexts } from "../../../src/features/status/messages";
import { keyboardTroubleText } from "../../../src/model/keyboardTrouble";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;

describe("the sentence of each reason", () => {
  it.each<[KeyboardTroubleView, string]>([
    [{ kind: "cannotOpen", keyboard: "nanoKEY2", oneProgram: false }, "nanoKEY2 が見つかりましたが、使えませんでした。さしなおしてみてください。"],
    [
      { kind: "cannotOpen", keyboard: "nanoKEY2", oneProgram: true },
      "nanoKEY2 が見つかりましたが、使えませんでした。ほかのアプリが使っているかもしれません。そのアプリを閉じて、さしなおしてください。",
    ],
    [
      { kind: "notWorking", device: "MPK mini", driver: null },
      "MPK mini がつながっていますが、PC がうまく動かせていません。さしなおすか、PC を再起動してみてください。",
    ],
    [
      { kind: "notWorking", device: "MPK mini", driver: { name: "USB オーディオ デバイス", maker: "Microsoft" } },
      "MPK mini がつながっていますが、PC がうまく動かせていません（ドライバ: USB オーディオ デバイス（Microsoft））。さしなおすか、PC を再起動してみてください。",
    ],
    [
      { kind: "oldDriver", driver: { name: "korgum64.drv", maker: null } },
      "古い形の MIDI ドライバ korgum64.drv が入っています。鍵盤が見えないのは、これが原因かもしれません。",
    ],
  ])("%j", (trouble, text) => {
    expect(keyboardTroubleText(trouble)).toBe(text);
  });

  it("the status line says the reason core gives, as the settings do", () => {
    const state = scene("connectTrouble");
    const message = state.status.message!;
    expect(message.id).toBe("keyboardTrouble");
    const shown = statusTexts({ app: state, rollDrums: false, overdubName: null, platform: "other" }).shown(message);
    const words = shown?.parts.map((p) => p.text).join("");
    expect(words).toBe(keyboardTroubleText(state.keyboards.trouble[0]!));
  });
});

describe("on the screen", () => {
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

  function show(component: Component<any>, state: AppState): void {
    app.setState(state);
    mounted = mount(component, { target });
    flushSync();
  }

  it("the status line, in place of 「鍵盤をさがしています…」", () => {
    show(StatusLine, scene("connectTrouble"));
    expect(target.textContent).toContain("ほかのアプリが使っているかもしれません。");
    expect(target.textContent).not.toContain("鍵盤をさがしています");
  });

  it("the sound settings: one line per reason under the keyboards, none without a reason", () => {
    const state = scene("settingsKeyboardTrouble");
    show(SettingsDialog, state);
    const lines = [...target.querySelectorAll<HTMLElement>('[data-test="keyboard-trouble"]')].map((l) => l.textContent);
    expect(lines).toEqual(state.keyboards.trouble.map(keyboardTroubleText));
    expect(lines[2]).toContain("KORG USB-MIDI Driver（KORG Inc.）");
    unmount(mounted!);
    mounted = null;
    show(SettingsDialog, scene("settings"));
    expect(target.querySelectorAll('[data-test="keyboard-trouble"]')).toHaveLength(0);
  });
});
