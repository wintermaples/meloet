// The registry of operations (commands/registry.ts): its ids are the pinned ids of fixtures/ops.txt, each once; what it gives
// does not depend on the order modules hand theirs in; every key action that is one operation by itself is one; what a menu
// or the palette shows does not read the play position.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeScene } from "../../scenes/fake";
import { keyNames, MENU_TREE } from "../../src/shell/menu/menus";
import { MENU_OPS } from "../../src/shell/menu/menuOps";
import { allOps, opCtx } from "../../src/commands/registry";
import { MENU_KEY_OPS } from "../../src/commands/keyOps";
import { ACTION_ROWS } from "../../src/commands/keyList";
import type { Op } from "../../src/commands/types";
import type { KeyDeps } from "../../src/commands/keydown";
import type { KeyAction, Platform } from "../../src/commands/chords";
import { shownOf } from "../../src/model/notes";
import { prView } from "../../src/state/view.svelte";
import * as app from "../support/fake-app.svelte";
import { take } from "../support/pianoroll-fixture";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

interface Fs {
  readFileSync(p: string, e: "utf8"): string;
}
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: "node:fs"): Fs } }).process.getBuiltinModule("node:fs");
const here = decodeURIComponent(new URL(import.meta.url).pathname);
const PIN = fs.readFileSync(`${here.slice(0, here.lastIndexOf("/"))}/../fixtures/ops.txt`, "utf8");

/** Every id ops.txt names: the palette's rows, the menu bar's rows and the key list's ids. */
function pinnedIds(): Set<string> {
  const ids = new Set<string>();
  let part = "";
  for (const line of PIN.split("\n")) {
    if (line.startsWith("## ")) {
      part = line.slice(3);
      continue;
    }
    const text = line.trim();
    if (text === "" || text.startsWith("#") || text === "---" || text.startsWith("[")) continue;
    if (part.startsWith("the command palette") || part.startsWith("the menu bar")) {
      const id = text.split("\t")[0]!;
      // A ▸ list in no menu of the menu bar is pinned by its rows (`<id>/<place>`) only.
      ids.add(id).add(id.split("/")[0]!);
    } else if (part === "the key list") {
      const id = /\tid=([^\t]+)/.exec(text)?.[1];
      if (id && id !== "-") ids.add(id);
    }
  }
  return ids;
}

/** Keys of the key list that are not operations by themselves: they belong to a part with focus, or take a direction or a value. */
const NOT_OPERATIONS = new Set<KeyAction["kind"]>([
  "back",
  "chooserUp",
  "chooserDown",
  "chooserConfirm",
  "shelfStep",
  "shelfConfirm",
  "shelfSample",
  "shelfFavorite",
  "historyStep",
  "historyHome",
  "historyConfirm",
  "nudge",
  "tool",
  "toggleBand",
  "scale",
  "zoom",
  "stepTake",
  "palette",
  // 「再生」 and 「止める」 of the 「再生」 menu.
  "playStop",
]);

const PLATFORMS: readonly Platform[] = ["other", "mac"];
const NOTES = take([
  [0, 480, 60],
  [480, 480, 64],
  [960, 480, 67],
]);
/** The scenes of the pin (ops.pin.test.ts). */
const SCENES: readonly { name: string; focus: "arrange" | "pianoRoll"; notes: boolean }[] = [
  { name: "empty", focus: "arrange", notes: false },
  { name: "arrangeSelect", focus: "arrange", notes: false },
  { name: "pianoRoll", focus: "pianoRoll", notes: true },
  { name: "mixer", focus: "arrange", notes: false },
];

function depsOf(state: AppState, notes: boolean, sent: Command[] = []): KeyDeps {
  return {
    state: () => state,
    send: (c) => void sent.push(c),
    nav: { platform: "Linux x86_64" },
    pianoRoll: () => (notes ? shownOf(NOTES, 0) : null),
    playTick: () => 0,
  };
}

beforeEach(() => app.reset());
afterEach(() => {
  prView.focus = "arrange";
});

describe("the ids", () => {
  it("are ids of fixtures/ops.txt, each once", () => {
    const ids = allOps().map((o) => o.id);
    expect(ids.length).toBeGreaterThan(0);
    expect(new Set(ids).size).toBe(ids.length);
    const pinned = pinnedIds();
    expect(ids.filter((id) => !pinned.has(id))).toEqual([]);
  });
});

describe("the menu bar", () => {
  it("has each of its operations in one menu, once", () => {
    const inTree = MENU_TREE.flatMap((items) => items.flatMap((e) => ("op" in e ? [e.op] : [])));
    expect(new Set(inTree).size).toBe(inTree.length);
    expect([...MENU_KEY_OPS, ...MENU_OPS].map((o) => o.id).sort()).toEqual([...inTree].sort());
  });
});

describe("a read", () => {
  it("does not depend on the order the sections were handed in", async () => {
    const one = (id: string): Op => ({ id, label: "menu.save", where: "menu.file", usable: () => true });
    const read = async (order: readonly ("menu.file" | "keys")[]) => {
      vi.resetModules();
      const r = await import("../../src/commands/registry");
      for (const s of order) r.defineOps(s, () => (s === "keys" ? [one("b"), one("a")] : [one("c")]));
      return r.allOps().map((o) => o.id);
    };
    expect(await read(["keys", "menu.file"])).toEqual(["c", "b", "a"]);
    expect(await read(["menu.file", "keys"])).toEqual(["c", "b", "a"]);
  });

  it("of a section nobody handed in, or of an id twice, is a mistake", async () => {
    vi.resetModules();
    const r = await import("../../src/commands/registry");
    expect(() => r.allOps("keys")).toThrow("not handed in");
    const one = (id: string): Op => ({ id, label: "menu.save", where: "menu.file", usable: () => true });
    r.defineOps("menu.file", () => [one("a")]);
    r.defineOps("keys", () => [one("a")]);
    expect(() => r.allOps()).toThrow("handed in twice");
  });
});

describe("the key actions", () => {
  it("that are one operation by themselves and in no menu are the operations of the keys, as the key list writes them", () => {
    const inMenus = new Set(MENU_KEY_OPS.map((o) => o.action!.kind));
    const alone = (Object.entries(ACTION_ROWS) as [KeyAction["kind"], (typeof ACTION_ROWS)[KeyAction["kind"]]][]).filter(
      ([kind, rows]) => !NOT_OPERATIONS.has(kind) && !inMenus.has(kind) && rows.length === 1,
    );
    const keys = allOps("keys").filter((o) => o.action);
    expect(keys.map((o) => o.id)).toEqual(alone.map(([kind]) => `keys.${kind}`));
    for (const [kind, [row]] of alone) {
      const o = keys.find((x) => x.action!.kind === kind)!;
      expect([o.label, o.where]).toEqual([row!.label, `keyList.group.${row!.group}`]);
      for (const p of PLATFORMS) expect(o.key!(keyNames(p))).toBe(row!.keys(keyNames(p)));
    }
  });
});

describe("what a menu or the palette shows", () => {
  it("does not read the play position", () => {
    for (const s of SCENES) {
      const state = fakeScene(s.name)!.state;
      prView.focus = s.focus;
      const deps: KeyDeps = {
        ...depsOf(state, s.notes),
        playTick: () => {
          throw new Error("the play position was read");
        },
      };
      const c = opCtx(state, deps, "other");
      for (const o of allOps()) expect(() => [o.usable(c), o.checked?.(c), o.hint?.(c), o.items?.(c)], o.id).not.toThrow();
      prView.focus = "arrange";
    }
  });
});
