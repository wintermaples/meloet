#!/usr/bin/env node
// The import graph of the screen code (ui/src, ui/tests) and the check of its layers
// (docs/architecture.md chapter 7, tools/arch/ui_layers.json).
//
//   node tools/arch/ui_graph.mjs                the groups, the edges between them, the allowed edges
//   node tools/arch/ui_graph.mjs edges A B      the imports that make the group edge A -> B
//   node tools/arch/ui_graph.mjs uses A         the groups A imports, with the number of imports
//   node tools/arch/ui_graph.mjs users A        the groups that import A
//   node tools/arch/ui_graph.mjs path A B       a shortest path of groups A -> ... -> B
//   node tools/arch/ui_graph.mjs allowed        the allowed imports, counted by the importing folder
//   node tools/arch/ui_graph.mjs --check        the rules of ui_layers.json (run by scripts/check-all.sh)
//   node tools/arch/ui_graph.mjs --allow-now    write every import that breaks the rules today into "allow"
//   node tools/arch/ui_graph.mjs --self-test    the check on a small made-up tree, with one fault at a time
//
// --root <dir> and --rules <file> read another tree or another rule file.
//
// A group is a layer (`state`, `gl` ...), one feature (`features/mixer`), or one of `dev`, `scenes`,
// `tests`. Imports are read with TypeScript's preProcessFile from the installed `typescript` (no
// new dependency): `import`, `export ... from`, `import()`, and in `.svelte` files the `<script>`
// blocks. Only relative imports are files of the graph; package imports are checked by "packages".
// --check also fails when two files of one folder differ only in case once a last ".ts", ".js" or
// ".mjs" is dropped (`Tip.svelte` and `tip.svelte.ts`).

import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, "..", "..");
const ts = createRequire(join(REPO, "ui", "package.json"))("typescript");

const CODE = /\.(ts|js|svelte)$/;
const RESOLVE_EXTS = ["", ".ts", ".js", ".svelte", ".svelte.ts", "/index.ts", "/index.js"];
const RUNES = ["$state", "$derived", "$effect", "$props", "$bindable", "$inspect", "$host"];
const RUNE_HINT = /\$(state|derived|effect|props|bindable|inspect|host)\b/;
const MOCKS = new Set(["mock", "doMock", "unmock", "doUnmock", "importActual", "importMock"]);

const posix = (p) => p.split(sep).join("/");

function walk(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir).sort()) {
    if (name === "node_modules") continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else out.push(p);
  }
  return out;
}

// Svelte markup and styles become spaces (newlines kept), so offsets and lines stay those of the file.
const SCRIPT = /(<script\b[^>]*>)([\s\S]*?)(<\/script>)/g;
function codeOf(file, text) {
  if (!file.endsWith(".svelte")) return text;
  const keep = new Array(text.length).fill(false);
  for (const m of text.matchAll(SCRIPT)) {
    const start = m.index + m[1].length;
    for (let i = start; i < start + m[2].length; i++) keep[i] = true;
  }
  let out = "";
  for (let i = 0; i < text.length; i++) out += keep[i] || text[i] === "\n" ? text[i] : " ";
  return out;
}

const lineAt = (text, pos) => text.slice(0, pos).split("\n").length;

class Graph {
  constructor(root, rules) {
    this.root = root;
    this.rules = rules;
    this.src = rules.src ?? "ui/src";
    this.tests = rules.tests ?? "ui/tests";
    this.files = [];
    this.imports = [];
    this.packages = [];
    this.missing = [];
    this.runes = [];
    this.mocks = [];
  }

  read() {
    const all = [...walk(join(this.root, this.src)), ...walk(join(this.root, this.tests))];
    for (const extra of Object.keys(this.rules.outside ?? {})) {
      if (extra !== this.tests) all.push(...walk(join(this.root, extra)));
    }
    this.known = new Set(all.map((f) => posix(relative(this.root, f))));
    this.readCaseClashes();
    for (const abs of all) {
      const file = posix(relative(this.root, abs));
      if (!CODE.test(file) || file.endsWith(".d.ts")) continue;
      this.files.push(file);
      const text = readFileSync(abs, "utf8");
      const code = codeOf(file, text);
      this.readImports(file, code);
      if (file.endsWith(".ts") && !file.includes(".svelte.") && RUNE_HINT.test(code)) this.readRunes(file, code);
      if (file.startsWith(this.tests + "/") && code.includes("vi.")) this.readMocks(file, code);
    }
    return this;
  }

  // On a disk that ignores case, `./tip.svelte` may open `Tip.svelte` instead of `tip.svelte.ts`.
  readCaseClashes() {
    this.caseClashes = [];
    const seen = new Map();
    for (const file of this.known) {
      const slash = file.lastIndexOf("/");
      const name = file.slice(slash + 1).replace(/\.(ts|js|mjs)$/, "");
      const key = `${file.slice(0, slash)}/${name.toLowerCase()}`;
      if (!seen.has(key)) seen.set(key, []);
      seen.get(key).push(file);
    }
    for (const files of seen.values()) {
      for (let i = 1; i < files.length; i++) this.caseClashes.push([files[0], files[i]]);
    }
  }

  resolveFrom(file, spec) {
    const bare = spec.replace(/[?#].*$/, "");
    const base = posix(join(dirname(file), bare));
    const tries = [...RESOLVE_EXTS.map((e) => base + e)];
    if (bare.endsWith(".js")) tries.push(base.slice(0, -3) + ".ts");
    return tries.find((t) => this.known.has(t)) ?? null;
  }

  readImports(file, code) {
    for (const ref of ts.preProcessFile(code, true, true).importedFiles) {
      const spec = ref.fileName;
      const line = lineAt(code, ref.pos);
      if (!spec.startsWith(".")) {
        this.packages.push({ from: file, spec, line });
        continue;
      }
      const to = this.resolveFrom(file, spec);
      if (to === null) {
        this.missing.push(`${file}:${line}: "${spec}" names no file`);
        continue;
      }
      const before = code.slice(0, ref.pos);
      const dynamic = /\b(import|require)\s*\(\s*$/.test(before);
      const kw = [...before.matchAll(/\b(import|export)\b/g)].pop();
      const typeOnly = !dynamic && kw !== undefined && /^(import|export)\s+type\b/.test(code.slice(kw.index, ref.pos));
      this.imports.push({ from: file, to, line, dynamic, typeOnly });
    }
  }

  readRunes(file, code) {
    const sf = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true);
    const visit = (node) => {
      if (ts.isCallExpression(node)) {
        let callee = node.expression;
        if (ts.isPropertyAccessExpression(callee)) callee = callee.expression;
        if (ts.isIdentifier(callee) && RUNES.includes(callee.text)) {
          const line = sf.getLineAndCharacterOfPosition(node.getStart()).line + 1;
          this.runes.push(`${file}:${line}: ${callee.text} in a file whose name has no ".svelte." (the rune is not compiled: name it *.svelte.ts)`);
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }

  readMocks(file, code) {
    const sf = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true);
    const visit = (node) => {
      if (
        ts.isCallExpression(node) &&
        ts.isPropertyAccessExpression(node.expression) &&
        ts.isIdentifier(node.expression.expression) &&
        node.expression.expression.text === "vi" &&
        MOCKS.has(node.expression.name.text)
      ) {
        const arg = node.arguments[0];
        if (arg && (ts.isStringLiteral(arg) || ts.isNoSubstitutionTemplateLiteral(arg))) {
          const line = sf.getLineAndCharacterOfPosition(arg.getStart()).line + 1;
          const spec = arg.text;
          const to = spec.startsWith(".") ? this.resolveFrom(file, spec) : undefined;
          this.mocks.push({ file, line, spec, to, call: node.expression.name.text });
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
  }

  // The group of a file: an outside group, a free folder, or the layer (one feature of a layer with "each").
  groupOf(file) {
    if (file.startsWith(this.tests + "/")) return "tests";
    for (const extra of Object.keys(this.rules.outside ?? {})) {
      if (file.startsWith(extra + "/")) return extra === this.tests ? "tests" : posix(extra).split("/").pop();
    }
    if (!file.startsWith(this.src + "/")) return null;
    const rel = file.slice(this.src.length + 1);
    for (const name of this.rules.free ?? []) if (rel === name || rel.startsWith(name + "/")) return name;
    for (const layer of this.rules.layers) {
      for (const p of layer.paths) {
        if (rel === p) return layer.name;
        if (rel.startsWith(p + "/")) return layer.each ? `${layer.name}/${rel.slice(p.length + 1).split("/")[0]}` : layer.name;
      }
    }
    return null;
  }

  layerOf(group) {
    const name = group.split("/")[0];
    return this.rules.layers.find((l) => l.name === name) ?? null;
  }

  rank(group) {
    return this.rules.layers.findIndex((l) => l.name === group.split("/")[0]);
  }

  // Why an import breaks the rules, or null when it keeps them.
  breaks(imp) {
    const a = this.groupOf(imp.from);
    const b = this.groupOf(imp.to);
    if (a === null) return `${imp.from} is in no layer`;
    if (b === null) return `${imp.to} is in no layer`;
    if (a === b || a === "tests") return null;
    const outside = this.rules.outside ?? {};
    const freeNames = this.rules.free ?? [];
    if (b === "tests") return "only the tests import the tests";
    if (a in outsideGroups(outside, this.tests)) {
      const may = outsideGroups(outside, this.tests)[a];
      const start = outsideStarts(outside, this.tests)[a];
      if (start && imp.to === `${this.src}/${start}` && imp.dynamic) return null;
      return may === "any" || may.includes(b.split("/")[0]) ? null : `${a} may import only ${may.join(", ")}${start ? `, and start ${start} by import()` : ""}`;
    }
    if (b in outsideGroups(outside, this.tests)) return `nothing in ${this.src} imports ${b}`;
    if (freeNames.includes(a)) return null;
    if (freeNames.includes(b)) {
      const door = this.rules.freeDoor?.[b];
      if (door && door.from.includes(a) && (!door.dynamicOnly || imp.dynamic)) return null;
      return door ? `only ${door.from.join(", ")} import ${b}${door.dynamicOnly ? ", and only by import()" : ""}` : `nothing imports ${b}`;
    }
    const la = this.layerOf(a);
    const lb = this.layerOf(b);
    if (lb.each && (la.each || la.name !== lb.name)) {
      const face = `${this.src}/${lb.paths[0]}/${b.slice(lb.name.length + 1)}/${lb.face}`;
      if (la.name === lb.name || this.rank(a) > this.rank(b)) {
        if (imp.to !== face) return `${a} imports ${b} other than by its face (${lb.face})`;
        if (la.name === lb.name && !this.faceEdges().has(`${a} -> ${b}`)) return `${a} -> ${b} is not a listed edge between features`;
        return null;
      }
    }
    if (la.may) {
      if (la.may.includes(lb.name)) return null;
      if (imp.typeOnly && (la.typesFrom ?? []).includes(lb.name)) return null;
      return `${a} may import ${[...la.may, ...(la.typesFrom ?? []).map((t) => `${t} (types)`)].join(", ") || "only itself"}`;
    }
    if (this.rank(b) < this.rank(a)) return null;
    return `${a} imports ${b}, a layer above it`;
  }

  faceEdges() {
    return new Set((this.rules.allow ?? []).filter((e) => !e.imports).map((e) => e.edge));
  }

  edgeKey(imp) {
    const name = (f) => (f.startsWith(this.src + "/") ? f.slice(this.src.length + 1) : "../" + f.split("/").slice(1).join("/"));
    return `${name(imp.from)} -> ${name(imp.to)}`;
  }

  // Unique file edges (several imports of the same file count once).
  fileEdges() {
    const seen = new Map();
    for (const imp of this.imports) {
      const key = `${imp.from} -> ${imp.to}`;
      const old = seen.get(key);
      if (!old) seen.set(key, { ...imp });
      else {
        old.dynamic &&= imp.dynamic;
        old.typeOnly &&= imp.typeOnly;
      }
    }
    return [...seen.values()];
  }
}

function outsideGroups(outside, tests) {
  const out = {};
  for (const [path, rule] of Object.entries(outside)) {
    out[path === tests ? "tests" : path.split("/").pop()] = rule.may;
  }
  return out;
}

// The page entry an outside group may start (`start`, a path under src), by import() only.
function outsideStarts(outside, tests) {
  const out = {};
  for (const [path, rule] of Object.entries(outside)) {
    if (rule.start) out[path === tests ? "tests" : path.split("/").pop()] = rule.start;
  }
  return out;
}

function check(graph) {
  const rules = graph.rules;
  const problems = [];
  const allowed = new Map();
  for (const entry of rules.allow ?? []) {
    if (!entry.why) problems.push(`allow "${entry.edge}" has no "why"`);
    for (const line of entry.imports ?? []) allowed.set(line, entry.edge);
  }
  const breaking = new Map();
  for (const imp of graph.fileEdges()) {
    const why = graph.breaks(imp);
    if (why === null) continue;
    const key = graph.edgeKey(imp);
    const edge = `${graph.groupOf(imp.from)} -> ${graph.groupOf(imp.to)}`;
    breaking.set(key, edge);
    if (allowed.get(key) === edge) continue;
    const note = allowed.has(key) ? ` (listed under "${allowed.get(key)}", but it is now ${edge})` : "";
    problems.push(`a new import that breaks the layers: ${imp.from}:${imp.line} -> ${imp.to}\n    ${edge}: ${why}${note}`);
  }
  for (const [line, edge] of allowed) {
    if (breaking.get(line) !== edge) {
      problems.push(`allow "${edge}" lists "${line}", which is no longer an import that breaks the layers: remove this line`);
    }
  }
  for (const entry of rules.allow ?? []) {
    if (entry.imports) continue;
    const [a, b] = entry.edge.split(" -> ");
    if (!graph.fileEdges().some((imp) => graph.groupOf(imp.from) === a && graph.groupOf(imp.to) === b)) {
      problems.push(`allow "${entry.edge}" is no edge: take it out`);
    }
  }
  for (const file of graph.files) {
    if (graph.groupOf(file) === null) problems.push(`${file} is in no layer: give its folder a layer in ${rules.__name}`);
  }
  for (const pkg of graph.packages) {
    for (const [prefix, rule] of Object.entries(rules.packages ?? {})) {
      if (!pkg.spec.startsWith(prefix)) continue;
      const g = graph.groupOf(pkg.from);
      if (g !== null && g !== "tests" && !rule.only.includes(g.split("/")[0])) {
        problems.push(`${pkg.from}:${pkg.line} imports ${pkg.spec}: ${rule.why}`);
      }
    }
  }
  problems.push(...pureProblems(graph), ...sharedProblems(graph));
  for (const [a, b] of graph.caseClashes) {
    problems.push(`${a} and ${b} differ only in case once ".ts", ".js" or ".mjs" is dropped: a disk that ignores case (Windows) may open one for the other; rename one`);
  }
  problems.push(...graph.missing, ...graph.runes);
  for (const m of graph.mocks) {
    if (m.to === null) problems.push(`${m.file}:${m.line}: vi.${m.call}("${m.spec}") names no file (vitest would mock nothing, and say nothing)`);
  }
  if (problems.length) {
    console.error(`ui_graph --check failed (${problems.length}):\n- ` + problems.join("\n- "));
    return 1;
  }
  console.log(
    `ui_graph: ${graph.files.length} files, ${graph.fileEdges().length} file edges; ` +
      `${allowed.size} imports from before the move are allowed (the list only shrinks); ` +
      `${graph.mocks.filter((m) => m.to).length} relative vi.mock paths name files`,
  );
  return 0;
}

// A "pure" layer: no Svelte, no runes, no DOM, no gl.
function pureProblems(graph) {
  const out = [];
  const pure = graph.rules.layers.filter((l) => l.pure).map((l) => l.name);
  if (!pure.length) return out;
  const inPure = (f) => pure.includes((graph.groupOf(f) ?? "").split("/")[0]);
  for (const file of graph.files.filter(inPure)) {
    if (file.endsWith(".svelte") || file.includes(".svelte.")) out.push(`${file}: a pure layer holds no Svelte file`);
    const code = readFileSync(join(graph.root, file), "utf8");
    if (/\b(document|window)\s*\./.test(code.replace(/\/\/.*|\/\*[\s\S]*?\*\//g, ""))) out.push(`${file}: a pure layer does not touch document or window`);
  }
  for (const imp of graph.imports.filter((i) => inPure(i.from) && !i.typeOnly)) {
    if (imp.to.endsWith(".svelte") || imp.to.includes(".svelte.")) out.push(`${imp.from}:${imp.line}: a pure layer imports no Svelte file (${imp.to})`);
  }
  for (const pkg of graph.packages.filter((p) => inPure(p.from))) {
    if (pkg.spec === "svelte" || pkg.spec.startsWith("svelte/")) out.push(`${pkg.from}:${pkg.line}: a pure layer imports no ${pkg.spec}`);
  }
  return out;
}

// A layer with "sharedBy": n holds only files that n groups outside the layer import (tests do not count).
function sharedProblems(graph) {
  const out = [];
  for (const layer of graph.rules.layers.filter((l) => l.sharedBy)) {
    const users = new Map();
    for (const imp of graph.imports) {
      const b = graph.groupOf(imp.to);
      const a = graph.groupOf(imp.from);
      if (b !== layer.name || a === layer.name || a === "tests" || a === null) continue;
      if (!users.has(imp.to)) users.set(imp.to, new Set());
      users.get(imp.to).add(a);
    }
    for (const file of graph.files.filter((f) => graph.groupOf(f) === layer.name)) {
      const n = users.get(file)?.size ?? 0;
      if (n >= layer.sharedBy) continue;
      const rel = file.slice(graph.src.length + 1);
      if ((layer.notShared ?? {})[rel]) continue;
      out.push(`${file}: ${layer.name} holds what ${layer.sharedBy} groups use; ${n} do (${[...(users.get(file) ?? [])].join(", ") || "none"}): move it to its user, or list it under "notShared" with why`);
    }
    for (const rel of Object.keys(layer.notShared ?? {})) {
      const file = `${graph.src}/${rel}`;
      if (!graph.files.includes(file)) out.push(`notShared "${rel}" of ${layer.name} names no file: remove this line`);
      else if ((users.get(file)?.size ?? 0) >= layer.sharedBy) out.push(`notShared "${rel}" of ${layer.name} is shared now: remove this line`);
    }
  }
  return out;
}

function groupEdges(graph) {
  const edges = new Map();
  for (const imp of graph.imports) {
    const a = graph.groupOf(imp.from) ?? "?";
    const b = graph.groupOf(imp.to) ?? "?";
    if (a === b) continue;
    const key = `${a} -> ${b}`;
    if (!edges.has(key)) edges.set(key, []);
    edges.get(key).push(imp);
  }
  return edges;
}

function summary(graph) {
  const per = new Map();
  for (const f of graph.files) per.set(graph.groupOf(f) ?? "?", (per.get(graph.groupOf(f) ?? "?") ?? 0) + 1);
  console.log(`${graph.files.length} files, ${graph.imports.length} relative imports, ${graph.fileEdges().length} file edges`);
  console.log("\nfiles per group:");
  for (const [g, n] of [...per].sort()) console.log(`${String(n).padStart(6)}  ${g}`);
  console.log("\nedges between groups (imports):");
  for (const [k, v] of [...groupEdges(graph)].sort((x, y) => y[1].length - x[1].length || x[0].localeCompare(y[0]))) {
    console.log(`${String(v.length).padStart(6)}  ${k}`);
  }
  const n = (graph.rules.allow ?? []).reduce((s, e) => s + (e.imports?.length ?? 0), 0);
  console.log(`\nallowed imports from before the move: ${n} in ${(graph.rules.allow ?? []).length} group edges`);
}

function showAllowed(graph) {
  const per = new Map();
  for (const e of graph.rules.allow ?? []) {
    for (const line of e.imports ?? []) {
      const from = line.split(" -> ")[0];
      const folder = from.includes("/") ? from.slice(0, from.lastIndexOf("/")) : ".";
      per.set(folder, (per.get(folder) ?? 0) + 1);
    }
  }
  for (const [f, n] of [...per].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))) console.log(`${String(n).padStart(5)}  ${f}`);
}

function path(graph, a, b) {
  const out = new Map();
  for (const k of groupEdges(graph).keys()) {
    const [x, y] = k.split(" -> ");
    if (!out.has(x)) out.set(x, []);
    out.get(x).push(y);
  }
  const before = new Map([[a, null]]);
  const todo = [a];
  while (todo.length) {
    const v = todo.shift();
    for (const w of (out.get(v) ?? []).sort()) {
      if (!before.has(w)) {
        before.set(w, v);
        todo.push(w);
      }
    }
  }
  if (!before.has(b)) return null;
  const found = [b];
  while (found[found.length - 1] !== a) found.push(before.get(found[found.length - 1]));
  return found.reverse();
}

function allowNow(graph, rulesFile) {
  const rules = graph.rules;
  const old = new Map((rules.allow ?? []).map((e) => [e.edge, e]));
  const fresh = new Map();
  for (const imp of graph.fileEdges()) {
    if (graph.breaks(imp) === null) continue;
    const edge = `${graph.groupOf(imp.from)} -> ${graph.groupOf(imp.to)}`;
    if (!fresh.has(edge)) fresh.set(edge, { edge, why: old.get(edge)?.why ?? "before the move", imports: [] });
    fresh.get(edge).imports.push(graph.edgeKey(imp));
  }
  const faces = (rules.allow ?? []).filter((e) => !e.imports);
  const listed = [...fresh.values()].sort((x, y) => x.edge.localeCompare(y.edge));
  for (const e of listed) e.imports.sort();
  const { __name, ...plain } = rules;
  writeFileSync(rulesFile, pretty({ ...plain, allow: [...faces, ...listed] }, "") + "\n");
  console.log(`wrote ${listed.reduce((s, e) => s + e.imports.length, 0)} imports in ${listed.length} group edges into ${rulesFile}`);
}

// JSON with what fits in 120 columns on one line.
function pretty(value, indent) {
  const flat = (v) =>
    Array.isArray(v)
      ? `[${v.map(flat).join(", ")}]`
      : typeof v === "object" && v !== null
        ? `{ ${Object.entries(v).map(([k, x]) => `${JSON.stringify(k)}: ${flat(x)}`).join(", ")} }`
        : JSON.stringify(v);
  const one = flat(value);
  if (typeof value !== "object" || value === null || indent.length + one.length <= 120) return one;
  const inner = indent + "  ";
  const rows = Array.isArray(value)
    ? value.map((v) => inner + pretty(v, inner))
    : Object.entries(value).map(([k, v]) => `${inner}${JSON.stringify(k)}: ${pretty(v, inner)}`);
  return Array.isArray(value) ? `[\n${rows.join(",\n")}\n${indent}]` : `{\n${rows.join(",\n")}\n${indent}}`;
}

function selfTest() {
  const dir = mkdtempSync(join(tmpdir(), "ui-graph-self-"));
  const put = (rel, text) => {
    const p = join(dir, rel);
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, text);
  };
  const rules = {
    src: "ui/src",
    tests: "ui/tests",
    layers: [
      { name: "design", paths: ["design"] },
      { name: "state", paths: ["state"] },
      { name: "features", paths: ["features"], each: true, face: "index.ts" },
      { name: "shell", paths: ["shell"] },
    ],
    outside: { "ui/scenes": { may: ["design"], start: "shell/main.ts" }, "ui/tests": { may: "any" } },
    allow: [{ edge: "features/x -> shell", why: "the self-test's old import", imports: ["features/x/old.ts -> shell/App.svelte"] }],
  };
  writeFileSync(join(dir, "rules.json"), JSON.stringify(rules));
  put("ui/src/design/tokens.ts", "export const gap = 4;\n");
  put("ui/src/state/app.svelte.ts", 'import { gap } from "../design/tokens";\nexport const s = $state({ gap });\n');
  put("ui/src/features/x/index.ts", 'export { s } from "../../state/app.svelte";\n');
  put("ui/src/shell/App.svelte", '<script lang="ts">\n  import { s } from "../features/x";\n</script>\n<p>{s.gap}</p>\n');
  put("ui/src/features/x/old.ts", 'export const app = () => import("../../shell/App.svelte");\n');
  put("ui/src/shell/main.ts", 'export const page = () => import("./App.svelte");\n');
  put("ui/scenes/main.ts", 'import { gap } from "../src/design/tokens";\nexport const start = () => import("../src/shell/main");\nexport const g = gap;\n');
  put("ui/tests/a.test.ts", 'import { vi } from "vitest";\nvi.mock("../src/state/app.svelte", () => ({ s: {} }));\n');

  const run = () => {
    const r = JSON.parse(readFileSync(join(dir, "rules.json"), "utf8"));
    r.__name = "rules.json";
    const lines = [];
    const err = console.error;
    const log = console.log;
    console.error = (m) => lines.push(String(m));
    console.log = (m) => lines.push(String(m));
    try {
      return { code: check(new Graph(dir, r).read()), text: lines.join("\n") };
    } finally {
      console.error = err;
      console.log = log;
    }
  };
  const cases = [
    ["the tree as made passes", () => {}, 0, "ui_graph:"],
    ["a new import up a layer fails", () => put("ui/src/design/bad.ts", 'import { s } from "../state/app.svelte";\nexport const t = s;\n'), 1, "a new import that breaks the layers: ui/src/design/bad.ts"],
    ["an allowed import that is gone asks for its line to go", () => put("ui/src/features/x/old.ts", "export const app = 1;\n"), 1, 'lists "features/x/old.ts -> shell/App.svelte", which is no longer an import that breaks the layers: remove this line'],
    ["a rune in a plain .ts fails", () => put("ui/src/state/plain.ts", "export const n = $derived(1);\n"), 1, "ui/src/state/plain.ts:1: $derived in a file whose name has no \".svelte.\""],
    ["a vi.mock path that names no file fails", () => put("ui/tests/b.test.ts", 'import { vi } from "vitest";\nvi.mock("../src/state/gone.svelte");\n'), 1, 'vi.mock("../src/state/gone.svelte") names no file'],
    ["a feature that reaches past another's face fails", () => put("ui/src/features/y/b.ts", 'import { s } from "../x/index";\nexport const u = s;\n'), 1, "features/y -> features/x is not a listed edge between features"],
    ["an outside page that imports its start statically fails", () => put("ui/scenes/main.ts", 'import "../src/shell/main";\n'), 1, "scenes may import only design, and start shell/main.ts by import()"],
    ["something in src that imports an outside group fails", () => put("ui/src/state/door.ts", 'export { start } from "../../scenes/main";\n'), 1, "nothing in ui/src imports scenes"],
    ["two names that differ only in case in one folder fail", () => {
      put("ui/src/state/Tip.svelte", "<p>tip</p>\n");
      put("ui/src/state/tip.svelte.ts", "export const tip = $state({ on: false });\n");
    }, 1, "ui/src/state/Tip.svelte and ui/src/state/tip.svelte.ts differ only in case"],
  ];
  let failed = 0;
  for (const [name, change, code, want] of cases) {
    const snapshot = snap(dir);
    change();
    const got = run();
    const ok = got.code === code && got.text.includes(want);
    if (!ok) failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : `\n     exit ${got.code}, wanted ${code} and "${want}"; got:\n${got.text}`}`);
    restore(dir, snapshot);
  }
  rmSync(dir, { recursive: true, force: true });
  console.log(failed ? `self-test: ${failed} failed` : `self-test: ${cases.length} passed`);
  return failed ? 1 : 0;
}

function snap(dir) {
  return new Map(walk(dir).map((f) => [f, readFileSync(f, "utf8")]));
}

function restore(dir, snapshot) {
  for (const f of walk(dir)) if (!snapshot.has(f)) rmSync(f);
  for (const [f, text] of snapshot) writeFileSync(f, text);
}

function main(argv) {
  let root = REPO;
  let rulesFile = join(HERE, "ui_layers.json");
  const args = [];
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--root") root = resolve(argv[++i]);
    else if (argv[i] === "--rules") rulesFile = resolve(argv[++i]);
    else args.push(argv[i]);
  }
  if (args[0] === "--self-test") return selfTest();
  const rules = JSON.parse(readFileSync(rulesFile, "utf8"));
  rules.__name = relative(REPO, rulesFile);
  const graph = new Graph(root, rules).read();
  if (args.length === 0) summary(graph);
  else if (args[0] === "--check" && args.length === 1) return check(graph);
  else if (args[0] === "--allow-now" && args.length === 1) allowNow(graph, rulesFile);
  else if (args[0] === "allowed" && args.length === 1) showAllowed(graph);
  else if (args[0] === "edges" && args.length === 3) {
    for (const imp of groupEdges(graph).get(`${args[1]} -> ${args[2]}`) ?? []) {
      console.log(`${imp.from}:${imp.line} -> ${imp.to}${imp.dynamic ? " (import())" : ""}${imp.typeOnly ? " (types)" : ""}`);
    }
  } else if ((args[0] === "uses" || args[0] === "users") && args.length === 2) {
    const side = args[0] === "uses" ? 0 : 1;
    const rows = [...groupEdges(graph)].filter(([k]) => k.split(" -> ")[side] === args[1]);
    for (const [k, v] of rows.sort((x, y) => y[1].length - x[1].length)) console.log(`${String(v.length).padStart(5)}  ${k}`);
  } else if (args[0] === "path" && args.length === 3) {
    const found = path(graph, args[1], args[2]);
    console.log(found ? found.join(" -> ") : "no path");
  } else {
    console.error(readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(1, 16).map((l) => l.replace(/^\/\/ ?/, "")).join("\n"));
    return 2;
  }
  return 0;
}

process.exitCode = main(process.argv.slice(2));
