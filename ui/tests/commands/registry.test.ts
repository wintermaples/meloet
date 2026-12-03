// The registry of operations (commands/registry.ts): its ids are the pinned ids of fixtures/ops.txt, each once; what it gives
// does not depend on the order modules hand theirs in; the key actions as operations check, mark and write their keys as the
// menu rows and the palette rows do.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeScene } from "../../scenes/fake";
import { keyNames, MENU_TREE, topMenus, type ListEntry, type ListRow } from "../../src/shell/menu/menus";
import { MENU_OPS } from "../../src/shell/menu/menuOps";
import { paletteOperations } from "../../src/commands/palette";
import { allOps, opCtx } from "../../src/commands/registry";
import { MENU_KEY_OPS } from "../../src/commands/keyOps";
import type { Op } from "../../src/commands/types";
import type { KeyDeps } from "../../src/commands/keydown";
import type { Platform } from "../../src/commands/chords";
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
    if (part.startsWith("the command palette") || part.startsWith("the menu bar")) ids.add(text.split("\t")[0]!);
    else if (part === "the key list") {
      const id = /\tid=([^\t]+)/.exec(text)?.[1];
      if (id && id !== "-") ids.add(id);
    }
  }
  return ids;
}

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

function rowsById(entries: readonly ListEntry[]): Map<string, ListRow> {
  const out = new Map<string, ListRow>();
  for (const e of entries) if (e.kind === "row" && e.id) out.set(e.id, e);
  return out;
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

describe("the order of a read", () => {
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
});

describe("the key actions as operations", () => {
  it("check, mark and write their keys as their menu rows do, and keys in no menu as their palette rows do", () => {
    let compared = 0;
    for (const s of SCENES) {
      const state = fakeScene(s.name)!.state;
      prView.focus = s.focus;
      for (const platform of PLATFORMS) {
        const deps = depsOf(state, s.notes);
        const c = opCtx(state, deps, platform);
        const k = keyNames(platform);
        const rows = rowsById(topMenus(state, deps, platform, false).flatMap((m) => m.entries));
        const palette = new Map(paletteOperations(state, deps, platform).map((o) => [o.id, o]));
        for (const o of allOps()) {
          const seen = { usable: o.usable(c), checked: o.checked?.(c), key: o.key?.(k), action: o.action };
          const row = rows.get(o.id);
          const want = row ?? palette.get(o.id);
          expect(want, `${o.id} is a menu row or a palette row`).toBeDefined();
          expect(seen, `${o.id} in ${s.name} (${platform})`).toEqual({ usable: want!.usable, checked: want!.checked, key: want!.key, action: want!.action });
          compared++;
        }
      }
      prView.focus = "arrange";
    }
    expect(compared).toBe(allOps().length * SCENES.length * PLATFORMS.length);
  });

  it("usable and checked do not read the play position", () => {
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
      for (const o of allOps()) expect(() => [o.usable(c), o.checked?.(c)], o.id).not.toThrow();
      prView.focus = "arrange";
    }
  });
});
