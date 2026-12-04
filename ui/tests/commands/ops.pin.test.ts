// The operations of the screen, pinned in fixtures/ops.txt: every operation of the command palette, every row of the
// menu bar with its id and key, and every row of the key list, written from the code as it is.
//
// The ids must not drift: the keys a person sets in 「キーの一覧」 are kept by Rust in settings.json as
// "shortcuts": {"<id>": "<key>"} (crates/meloet-core/src/shortcuts.rs); the palette's recent list holds them while the page lives. An
// id is the text key of the row's name, and a row of a ▸ list adds "/<place>" (headings and separators counted:
// fromList in commands/palette.ts; a row that is there whatever the data adds its word, ListRow.place). Renaming a text
// key or moving a row changes an id, and the key the person set then stays in settings.json but does nothing. A change
// here must be on purpose: write the file again with UPDATE_PINS=1 npm test -- ops.pin, and say in the pull request which
// ids changed and why.
import { filePath } from "../support/here";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command } from "../../src/bridge";
import { fakeScene } from "../../scenes";
import { keyNames, TOP_MENUS, topMenus, type ListEntry } from "../../src/shell/menu/menus";
import { paletteOperations, type Operation } from "../../src/commands/palette";
import { shownOf } from "../../src/model/notes";
import { prView } from "../../src/state/view.svelte";
import type { KeyDeps } from "../../src/commands/keydown";
import { keyListGroups } from "../../src/commands/keyList";
import type { Platform } from "../../src/commands/chords";
import * as app from "../support/fake-app.svelte";
import { take } from "../support/pianoroll-fixture";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

interface Fs {
  readFileSync(p: string, e: "utf8"): string;
  writeFileSync(p: string, text: string): void;
}
const proc = (globalThis as unknown as { process: { getBuiltinModule(id: "node:fs"): Fs; env: Record<string, string | undefined> } }).process;
const fs = proc.getBuiltinModule("node:fs");
const here = filePath(import.meta.url);
const PIN = `${here.slice(0, here.lastIndexOf("/"))}/../fixtures/ops.txt`;

const PLATFORMS: readonly Platform[] = ["other", "mac"];
const NOTES = take([
  [0, 480, 60],
  [480, 480, 64],
  [960, 480, 67],
]);

/** The scenes the operations are written for: what is usable and checked changes with them. */
const SCENES: readonly { name: string; focus: "arrange" | "pianoRoll"; notes: boolean }[] = [
  { name: "empty", focus: "arrange", notes: false },
  { name: "arrangeSelect", focus: "arrange", notes: false },
  { name: "pianoRoll", focus: "pianoRoll", notes: true },
  { name: "mixer", focus: "arrange", notes: false },
];

function sceneState(name: string): AppState {
  const scene = fakeScene(name);
  if (!scene) throw new Error(`no scene ${name}`);
  return scene.state;
}

function depsOf(state: AppState, notes: boolean): KeyDeps {
  const sent: Command[] = [];
  return {
    state: () => state,
    send: (c) => void sent.push(c),
    nav: { platform: "Linux x86_64" },
    pianoRoll: () => (notes ? shownOf(NOTES, 0) : null),
    playTick: () => 0,
  };
}

const flags = (usable: boolean, checked: boolean | undefined) =>
  [usable ? "usable" : "disabled", checked === undefined ? "" : checked ? "checked" : "unchecked"].filter(Boolean).join(" ");
const keys = (byPlatform: readonly (string | undefined)[]) => (byPlatform.every((k) => !k) ? "-" : byPlatform.map((k) => k || "-").join(" | "));

function paletteText(state: AppState, deps: KeyDeps): string[] {
  const all = PLATFORMS.map((p) => paletteOperations(state, deps, p));
  const [first, ...rest] = all;
  for (const ops of rest) expect(ops.map((o) => o.id)).toEqual(first!.map((o) => o.id));
  return first!.map((op: Operation, i) =>
    [
      op.id,
      op.label,
      `where=${op.where ?? "-"}`,
      `key=${keys(all.map((ops) => ops[i]!.defaultKey))}`,
      `action=${op.action ? JSON.stringify(op.action) : "-"}`,
      flags(op.usable, op.checked),
    ].join("\t"),
  );
}

function menuText(state: AppState, deps: KeyDeps): string[] {
  const all = PLATFORMS.map((p) => topMenus(state, deps, p, false));
  const out: string[] = [];
  const walk = (lists: readonly (readonly ListEntry[])[], parent: string | null, depth: number) => {
    const pad = "  ".repeat(depth);
    lists[0]!.forEach((e, i) => {
      if (e.kind === "separator") return void out.push(`${pad}---`);
      if (e.kind === "heading") return void out.push(`${pad}# ${e.label}`);
      if (e.kind === "reading") return void out.push(`${pad}= ${e.label}\t${e.value}`);
      const id = parent ? `${parent}/${e.place ?? i}` : (e.id ?? "(no id)");
      const key = keys(lists.map((l) => (l[i] as typeof e).key));
      out.push([`${pad}${id}`, e.label, `key=${key}`, `action=${e.action ? JSON.stringify(e.action) : "-"}`, flags(e.usable, e.checked)].join("\t"));
      if (e.sub) walk(lists.map((l) => (l[i] as typeof e).sub!), id, depth + 1);
    });
  };
  all[0]!.forEach((menu, m) => {
    out.push(`[${TOP_MENUS[m]}] ${menu.label}`);
    walk(all.map((menus) => menus[m]!.entries), null, 1);
  });
  return out;
}

function keyListText(state: AppState, deps: KeyDeps): string[] {
  const all = PLATFORMS.map((platform) =>
    keyListGroups(keyNames(platform), "", { ops: paletteOperations(state, deps, platform), shortcuts: [], platform }),
  );
  const out: string[] = [];
  all[0]!.forEach((g, gi) => {
    out.push(`[${g.group}] ${g.label}`);
    g.rows.forEach((r, ri) => {
      const key = keys(all.map((groups) => groups[gi]!.rows[ri]!.keys));
      out.push(["  " + r.label, `key=${key}`, `id=${r.op?.id ?? "-"}`, r.where ? `where=${r.where}` : ""].filter(Boolean).join("\t"));
    });
  });
  return out;
}

function pinText(): string {
  const out = [
    "# The operations of the screen (written by ui/tests/commands/ops.pin.test.ts; read its head before changing this file).",
    "# Keys: Linux and Windows | Mac. Columns are separated by tabs.",
  ];
  for (const s of SCENES) {
    const state = sceneState(s.name);
    const deps = depsOf(state, s.notes);
    prView.focus = s.focus;
    out.push("", `## the command palette, scene ${s.name}`, ...paletteText(state, deps));
    out.push("", `## the menu bar, scene ${s.name}`, ...menuText(state, deps));
    prView.focus = "arrange";
  }
  const state = sceneState("empty");
  out.push("", "## the key list", ...keyListText(state, depsOf(state, false)));
  return out.join("\n") + "\n";
}

beforeEach(() => app.reset());
afterEach(() => {
  prView.focus = "arrange";
});

describe("the operations, their ids and keys (fixtures/ops.txt)", () => {
  it("are as pinned", () => {
    const now = pinText();
    if (proc.env.UPDATE_PINS === "1") fs.writeFileSync(PIN, now);
    expect(now).toBe(fs.readFileSync(PIN, "utf8"));
  });

});
