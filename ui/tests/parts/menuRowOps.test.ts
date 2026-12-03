// A right-click row that names an operation (MenuRow.op) names one the registry has, with the row's own name, so 「キーの一覧」
// and the command palette show the row's words. Read from the source: a row is written with its label just before its op.
import { describe, expect, it, vi } from "vitest";
import "../../src/shell/ops";
import { op } from "../../src/commands/registry";
import { t, type TextKey } from "../../src/text";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

const SOURCES = import.meta.glob("../../src/**/*.{ts,svelte}", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

/** Rows whose words are another text key than their operation's, with the same words or the operation's shorter name. */
const OTHER_NAME: Record<string, string> = { "menu.join": "menu.joinClips", "params.bypass": "keys.bypass" };

/**
 * Every `op: "<id>"` of the source, with the label written last before it; and every `opMenuRow("<label>", …)` (a row that is
 * the operation of its label, or of the id written last on its line).
 */
function named(): { file: string; label: string; id: string }[] {
  const found: { file: string; label: string; id: string }[] = [];
  for (const [file, text] of Object.entries(SOURCES)) {
    for (const m of text.matchAll(/\bop: "([^"]+)"/g)) {
      const before = text.slice(Math.max(0, m.index - 400), m.index);
      const labels = [...before.matchAll(/(?:label: |row\()"([^"]+)"/g)];
      found.push({ file, label: labels.at(-1)?.[1] ?? "", id: m[1]! });
    }
    for (const m of text.matchAll(/\bopMenuRow\(/g)) {
      const args = argsOf(text, m.index + m[0].length);
      const label = /^"([^"]+)"$/.exec(args[0] ?? "")?.[1];
      if (label) found.push({ file, label, id: /^"([^"]+)"$/.exec(args[4] ?? "")?.[1] ?? label });
    }
  }
  return found;
}

/** The arguments of the call whose `(` is just before `from`, as written (strings are not looked into). */
function argsOf(text: string, from: number): string[] {
  const args: string[] = [];
  let depth = 1;
  let start = from;
  for (let i = from; i < text.length && depth > 0; i++) {
    const ch = text[i]!;
    if (ch === '"') i = text.indexOf('"', i + 1);
    else if ("([{".includes(ch)) depth++;
    else if (")]}".includes(ch)) depth--;
    if ((ch === "," && depth === 1) || depth === 0) {
      args.push(text.slice(start, i).trim());
      start = i + 1;
    }
  }
  return args;
}

describe("right-click rows that are operations", () => {
  it("name an operation of the registry, with the row's words", () => {
    const rows = named();
    expect(rows.length).toBeGreaterThan(0);
    for (const r of rows) {
      const o = op(r.id);
      if (OTHER_NAME[r.label] === r.id) continue;
      expect(r.label, `${r.file} ${r.id}`).toBe(o.label);
      expect(t(r.label as TextKey)).toBe(t(o.label));
    }
  });
});
