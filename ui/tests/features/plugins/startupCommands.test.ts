// The startup commands in 「音の設定 ▸ くわしい設定」: the row that opens their box, each command's line and its intents.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import SettingsDialog from "../../../src/features/settings/SettingsDialog.svelte";
import StartupCommands from "../../../src/features/plugins/StartupCommands.svelte";
import { handleKeydown } from "../../../src/commands/keydown";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => structuredClone(fakeScene(name)!.state);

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
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

function show(component: Component<any>, state: AppState, props: Record<string, unknown> = {}): void {
  app.setState(state);
  mounted = mount(component, { target, props });
  flushSync();
}
const q = (sel: string, from: ParentNode = document) => from.querySelector<HTMLElement>(sel);
const qa = (sel: string, from: ParentNode = document) => [...from.querySelectorAll<HTMLElement>(sel)];
const words = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
const rows = () => qa('[data-test="startup-command"]');
const press = (el: Element | null) => {
  (el as HTMLElement).click();
  flushSync();
};
function type(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
const key = (el: HTMLElement, k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

function showBox(state = scene("startupSettings")): void {
  show(StartupCommands, state, { plugins: state.plugins, open: true, ontoggle: () => {} });
}

describe("the row in the advanced sound settings", () => {
  it("「起動時のコマンド」 under 「プラグインの場所」; 「ひらく…」 opens and folds the box (only the screen keeps it)", () => {
    show(SettingsDialog, scene("startupSettings"));
    const row = q('[data-test="settings-startup"]')!;
    expect(row.previousElementSibling!.querySelector('[data-test="settings-places"]')).not.toBeNull();
    expect(words(row.querySelector(".name"))).toBe("起動時のコマンド");
    expect(q('[data-test="startup-commands"]')).toBeNull();
    press(q('[data-test="settings-startup-open"]'));
    expect(words(q('[data-test="startup-head"]'))).toBe("▾ 起動時のコマンド 3");
    expect(words(q('[data-test="startup-note"]'))).toBe(
      "meloet といっしょに動き、meloet を閉じると終わります。起動のときのスキャンは、いちばん長い待ち時間だけ待ちます。",
    );
    press(q('[data-test="startup-head"]'));
    expect(q('[data-test="startup-commands"]')).toBeNull();
    expect(app.sent).toEqual([]);
  });
});

describe("each command", () => {
  it("its line, Linux or Windows (Wine), the wait and its state", () => {
    showBox();
    expect(rows().map((r) => [(q('[data-test="startup-line"]', r) as HTMLInputElement).value, words(q('[data-test="startup-wait"]', r)), words(q('[data-test="startup-state"]', r))])).toEqual([
      ['"C:\\Program Files\\UJAM\\UJAM\\UJAM.exe" --disable-gpu', "10", "動いています"],
      ["license-helper --check", "5", "終わりました（コード 1）"],
      ["~/bin/dongle-agent --quiet", "0", "動かせませんでした ・ No such file or directory"],
    ]);
    const [wine, linux] = rows();
    expect(q('[data-test="startup-wine"]', wine!)!.classList.contains("on")).toBe(true);
    expect(q('[data-test="startup-linux"]', linux!)!.classList.contains("on")).toBe(true);
  });

  it("the line is sent when Enter decides it, not on each key", () => {
    showBox();
    const input = q('[data-test="startup-line"]', rows()[1]!) as HTMLInputElement;
    input.focus();
    type(input, "license-helper");
    type(input, "license-helper --check --now");
    expect(app.sent).toEqual([]);
    key(input, "Enter");
    flushSync();
    expect(app.sent).toEqual([{ type: "setStartupCommand", id: 2, line: "license-helper --check --now", wine: false, waitS: 5 }]);
  });

  it("leaving the box decides it too; leaving it unchanged or empty sends nothing", () => {
    showBox();
    const input = q('[data-test="startup-line"]', rows()[1]!) as HTMLInputElement;
    input.focus();
    input.blur();
    flushSync();
    input.focus();
    type(input, "  ");
    input.blur();
    flushSync();
    expect(app.sent).toEqual([]);
    expect(input.value).toBe("license-helper --check");
    input.focus();
    type(input, "other-helper");
    input.blur();
    flushSync();
    expect(app.sent).toEqual([{ type: "setStartupCommand", id: 2, line: "other-helper", wine: false, waitS: 5 }]);
  });

  it("Esc puts the line back and sends nothing", () => {
    showBox();
    const input = q('[data-test="startup-line"]', rows()[1]!) as HTMLInputElement;
    input.focus();
    type(input, "half typed");
    const deps = { state: () => app.current.state, send: app.send };
    const ev = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    input.dispatchEvent(ev);
    handleKeydown(ev, deps);
    flushSync();
    expect(document.activeElement).not.toBe(input);
    expect(input.value).toBe("license-helper --check");
    expect(app.sent).toEqual([]);
  });

  it("the choice and the wait send the whole command; the wait stays within 0..120", () => {
    showBox();
    const linux = rows()[1]!;
    press(q('[data-test="startup-wine"]', linux));
    press(q('[data-test="startup-linux"]', linux));
    press(q('[data-test="startup-wait"]', linux));
    const wait = q('[data-test="startup-wait"]', linux) as HTMLInputElement;
    type(wait, "300");
    key(wait, "Enter");
    flushSync();
    expect(app.sent).toEqual([
      { type: "setStartupCommand", id: 2, line: "license-helper --check", wine: true, waitS: 5 },
      { type: "setStartupCommand", id: 2, line: "license-helper --check", wine: false, waitS: 120 },
    ]);
  });

  it("Windows (Wine) cannot be chosen without a usable Wine", () => {
    const s = scene("startupSettings");
    s.plugins.wineUsable = false;
    showBox(s);
    expect(qa('[data-test="startup-wine"]').every((b) => (b as HTMLButtonElement).disabled)).toBe(true);
    expect((q('[data-test="startup-new-wine"]') as HTMLButtonElement).disabled).toBe(true);
  });

  it("「今すぐ動かす」 is off while it runs; 「外す」 removes it", () => {
    showBox();
    const [running, ended] = rows();
    expect((q('[data-test="startup-run"]', running!) as HTMLButtonElement).disabled).toBe(true);
    press(q('[data-test="startup-run"]', ended!));
    press(q('[data-test="startup-remove"]', running!));
    expect(app.sent).toEqual([
      { type: "runStartupCommand", id: 2 },
      { type: "removeStartupCommand", id: 1 },
    ]);
  });
});

describe("adding one", () => {
  it("「足す」 is off while the line is empty; Enter or 「足す」 sends the line, the choice and the wait, and empties the box", () => {
    showBox();
    const input = q('[data-test="startup-new-line"]') as HTMLInputElement;
    const add = q('[data-test="startup-add"]') as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    key(input, "Enter");
    type(input, "helper --now");
    expect(add.disabled).toBe(false);
    press(q('[data-test="startup-new-wine"]'));
    press(q('[data-test="startup-new-wait"]'));
    const wait = q('[data-test="startup-new-wait"]') as HTMLInputElement;
    type(wait, "15");
    key(wait, "Enter");
    flushSync();
    expect(app.sent).toEqual([]);
    key(input, "Enter");
    flushSync();
    expect(app.sent).toEqual([{ type: "addStartupCommand", line: "helper --now", wine: true, waitS: 15 }]);
    expect(input.value).toBe("");
    type(input, "second");
    press(add);
    expect(app.sent.at(-1)).toEqual({ type: "addStartupCommand", line: "second", wine: true, waitS: 15 });
  });
});
