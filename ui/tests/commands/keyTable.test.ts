// The table of the keys the person set (keyTable in commands/shortcuts.ts) and how keydown.ts takes each intent (KEY_USE in
// commands/chords.ts): the table finds what the command palette's table finds, and is made again only when what it reads changes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Shortcut } from "../../src/bridge";
import { fakeScene, SCENES } from "../../scenes";
import "../../src/shell/ops";
import { KEY_USE, keyAction, type KeyAction, type Platform } from "../../src/commands/chords";
import { allOps, opCtx, ownRow } from "../../src/commands/registry";
import { paletteOperations } from "../../src/commands/palette";
import { inputOf, keyTable, settable } from "../../src/commands/shortcuts";
import type { KeyDeps } from "../../src/commands/keydown";
import type { Op } from "../../src/commands/types";
import { t } from "../../src/text";
import { keyNames } from "../../src/parts/menu/list";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const PLATFORMS: readonly Platform[] = ["other", "mac"];
const depsOf = (state: AppState): KeyDeps => ({ state: () => state, send: () => {}, playTick: () => 0, nav: { platform: "Linux" } });
const same = (a: KeyAction, b: KeyAction) => JSON.stringify(a) === JSON.stringify(b);
const kinds = (has: (kind: KeyAction["kind"]) => boolean) => (Object.keys(KEY_USE) as KeyAction["kind"][]).filter(has).sort();

/** Every intent a default key has, on either platform and in every part, and those of the operations. */
function everyAction(): KeyAction[] {
  const found: KeyAction[] = allOps().flatMap((o) => (o.action ? [o.action] : []));
  const keys = ["A", "B", "C", "D", "E", "F", "H", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "X", "Z", "1", "2", "3", "F2", "F10", "Home", "Delete"];
  for (const p of PLATFORMS)
    for (const key of keys)
      for (const mods of ["", "Shift+", "Mod+", "Mod+Shift+", "Mod+Alt+"])
        for (const place of ["main", "shelf", "history", "outputChooser"] as const) {
          const a = keyAction(inputOf(`${mods}${key}`, p)!, false, p, place);
          if (a && !found.some((x) => same(x, a))) found.push(a);
        }
  return found;
}

beforeEach(() => app.reset());
afterEach(() => vi.restoreAllMocks());

describe("how an intent is taken", () => {
  it("over dialogs, kept from the browser, taken, from the box being typed in, and the parts' keys", () => {
    expect(kinds((k) => KEY_USE[k].overDialogs === true)).toEqual(
      ["playStop", "toStart", "menuBar", "newSong", "openSong", "saveSong", "saveSongAs", "export", "audioSettings", "quit", "undo", "redo", "zoom", "scale", "typedKeys"].sort(),
    );
    expect(kinds((k) => KEY_USE[k].keepFromBrowser === true)).toEqual(
      ["newSong", "openSong", "saveSong", "saveSongAs", "export", "quit", "undo", "redo", "selectAll", "duplicate", "cut", "copy", "paste", "zoom", "joinClips", "repeatClips", "typedKeys", "palette"].sort(),
    );
    expect(kinds((k) => KEY_USE[k].taken === true)).toEqual(["menuBar", "playStop", "shelfSample"]);
    expect(kinds((k) => KEY_USE[k].fromText === true)).toEqual(["shelfConfirm", "shelfStep"]);
    expect(kinds((k) => KEY_USE[k].place !== undefined)).toEqual(
      ["chooserConfirm", "chooserDown", "chooserUp", "historyConfirm", "historyHome", "historyStep", "shelfConfirm", "shelfFavorite", "shelfSample", "shelfStep"],
    );
  });

  it("a part's intent is read only in its part", () => {
    for (const p of PLATFORMS)
      for (const place of ["main", "shelf", "history", "outputChooser"] as const)
        for (const typing of [false, true])
          for (const key of ["ArrowUp", "ArrowDown", "Enter", "Home", " ", "f", "F"]) {
            const a = keyAction({ key, ctrl: false, meta: false, alt: false, shift: false }, typing, p, place);
            const there = a ? KEY_USE[a.kind].place : undefined;
            if (there) expect(there, `${key} in ${place}`).toBe(place);
          }
  });
});

describe("the table of the keys the person set", () => {
  it("finds each id as the command palette's table does, and gives up the intents the palette's owners give up", () => {
    const actions = everyAction();
    for (const name of Object.keys(SCENES)) {
      const state = fakeScene(name)?.state;
      if (!state) continue;
      for (const platform of PLATFORMS) {
        const deps = depsOf(state);
        const rows = paletteOperations(state, deps, platform);
        const c = opCtx(state, deps, platform);
        const lists: Shortcut[][] = [
          rows.map((r, i) => ({ id: r.id, key: `K${i}` })),
          rows.filter((_, i) => i % 3 === 0).map((r, i) => ({ id: r.id, key: `K${i}` })),
          [{ id: "keys.bypass", key: "Shift+B" }, { id: "menu.undo", key: "F4" }, { id: "future.op", key: "F7" }],
        ];
        const owners = actions.map((a) => rows.filter((r) => r.action && same(r.action, a)).map((r) => r.id));
        for (const list of lists) {
          const keys = keyTable(list);
          const ids = new Set(list.map((s) => s.id));
          for (const s of list) {
            const o = keys.opOf(s.id);
            if (!o) continue;
            // The palette's row with this id is this operation's.
            const row = rows.find((r) => r.id === s.id);
            expect(row, `${name} ${s.id}`).toBeDefined();
            expect([row!.label, row!.action, row!.usable], `${name} ${s.id}`).toEqual([t(o.label), o.action, o.usable(c)]);
            expect(settable(row!), `${name} ${s.id}`).toBe(o.action !== undefined || !o.key?.(keyNames(platform), c));
          }
          actions.forEach((a, i) => expect(keys.movedAway(a), `${name} ${JSON.stringify(a)}`).toBe(owners[i]!.some((id) => ids.has(id))));
        }
      }
    }
  }, 60_000);

  it("knows by id every operation the palette lists as a row of its own", () => {
    const list = allOps().map((o, i) => ({ id: o.id, key: `K${i}` }));
    const keys = keyTable(list);
    for (const o of allOps()) expect(keys.opOf(o.id), o.id).toBe(ownRow(o) ? o : null);
    expect(allOps().filter((o) => o.id.includes("/"))).toEqual([]);
  });
});

describe("the table is made again", () => {
  it("only when the list says something else", () => {
    const list: Shortcut[] = [
      { id: "menu.save", key: "Mod+Alt+S" },
      { id: "keys.bypass", key: "Shift+B" },
    ];
    const keys = keyTable(list);
    expect(keyTable(list.map((s) => ({ ...s })))).toBe(keys);
    expect(keyTable([...list, { id: "menu.undo", key: "F4" }])).not.toBe(keys);
    expect(keyTable([list[1]!, list[0]!])).not.toBe(keys);
    expect(keyTable([])).toBe(keyTable([]));
  });

  it("reads the registry when a key needs it, once, and again when a section is handed in", async () => {
    vi.resetModules();
    const r = await import("../../src/commands/registry");
    const s = await import("../../src/commands/shortcuts");
    const one = (id: string, action: KeyAction): Op => ({ id, label: "menu.loop", where: "menu.play", action, usable: () => true, run: () => {} });
    const made = { count: 0 };
    for (const section of r.SECTIONS) r.defineOps(section, () => (section === "menu.play" ? (made.count++, [one("x", { kind: "loop" })]) : []));
    const keys = s.keyTable([{ id: "x", key: "F7" }]);
    expect(made.count).toBe(0);
    expect(keys.movedAway({ kind: "loop" })).toBe(true);
    expect(keys.movedAway({ kind: "metronome" })).toBe(false);
    expect(keys.opOf("x")?.action).toEqual({ kind: "loop" });
    expect(made.count).toBe(1);
    r.defineOps("menu.play", () => [one("x", { kind: "metronome" })]);
    expect(s.keyTable([{ id: "x", key: "F7" }])).toBe(keys);
    expect(keys.movedAway({ kind: "loop" })).toBe(false);
    expect(keys.movedAway({ kind: "metronome" })).toBe(true);
  });
});
