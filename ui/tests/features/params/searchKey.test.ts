// Mod F goes to the parameters' search box (spec 4), under the rules of the key handler (dialogs, drags, typing).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../../src/bridge";
import { fakeScene, FAKE_TABLES, fakeParamTable } from "../../../scenes";
import { ParamTableBook } from "../../../src/bridge/paramTable";
import { paramUi } from "../../../src/state/paramUi.svelte";
import { about } from "../../../src/state/about.svelte";
import { holdPointer } from "../../../src/state/drag.svelte";
import RightRail from "../../../src/shell/RightRail.svelte";
import { handleKeydown, type KeyDeps } from "../../../src/commands/keydown";
import { keyListGroups } from "../../../src/commands/keyList";
import { keyNames } from "../../../src/shell/menu/menus";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const book = { current: new ParamTableBook(async (table) => fakeParamTable(table)) };
vi.mock("../../../src/bridge", async (importOriginal) => ({ ...(await importOriginal<object>()), paramTable: () => book.current }));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
let sent: Command[];
let state: AppState;
const deps = (): KeyDeps => ({ state: () => state, send: (c) => void sent.push(c), nav: { platform: "Linux" } });

beforeEach(() => {
  app.reset();
  paramUi.query = "";
  paramUi.typing = null;
  sent = [];
  book.current = new ParamTableBook(async (table) => fakeParamTable(table));
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  about.open = false;
});

async function showPlugin(): Promise<HTMLInputElement> {
  state = fakeScene("paramFew")!.state;
  app.setState(state);
  mounted = mount(RightRail, { target });
  flushSync();
  book.current.show(FAKE_TABLES.dragonfly);
  for (let i = 0; i < 5; i++) await Promise.resolve();
  flushSync();
  return target.querySelector<HTMLInputElement>("[data-test=params-search]")!;
}

function modF(init: KeyboardEventInit = {}): KeyboardEvent {
  const ev = new KeyboardEvent("keydown", { key: "f", code: "KeyF", ctrlKey: true, bubbles: true, cancelable: true, ...init });
  handleKeydown(ev, deps());
  return ev;
}

describe("Mod F: to the parameters' search box", () => {
  it("with a plugin in the params panel, the focus goes to the search box and the browser does not take the key", async () => {
    const input = await showPlugin();
    expect(input).not.toBeNull();
    const ev = modF();
    expect(document.activeElement).toBe(input);
    expect(ev.defaultPrevented).toBe(true);
    expect(sent).toEqual([]);
  });

  it("works while typing in another box", async () => {
    const input = await showPlugin();
    const other = document.createElement("input");
    document.body.append(other);
    other.focus();
    modF();
    expect(document.activeElement).toBe(input);
    other.remove();
  });

  it("nothing while a dialog has the keys", async () => {
    const input = await showPlugin();
    about.open = true;
    modF();
    expect(document.activeElement).not.toBe(input);
  });

  it("nothing during a drag", async () => {
    const input = await showPlugin();
    const down = new PointerEvent("pointerdown", { pointerId: 1, isPrimary: true, button: 0 });
    const letGo = holdPointer(target, down, { end: () => {} });
    modF();
    expect(document.activeElement).not.toBe(input);
    letGo();
  });

  it("the key list shows it under 「ミキサー」", () => {
    const rows = keyListGroups(keyNames("other")).find((g) => g.group === "mixer")!.rows;
    expect(rows.find((r) => r.label === "パラメータ：さがす箱へ")?.keys).toBe("Ctrl F");
  });

  it("nothing when the params panel is not shown", () => {
    state = fakeScene("paramFew")!.state;
    state.workspace.layout.rightFront = null;
    app.setState(state);
    mounted = mount(RightRail, { target });
    flushSync();
    const before = document.activeElement;
    const ev = modF();
    expect(document.activeElement).toBe(before);
    expect(ev.defaultPrevented).toBe(false);
  });
});
