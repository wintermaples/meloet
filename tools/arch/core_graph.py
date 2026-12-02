#!/usr/bin/env python3
"""The graph of the top-level modules of crates/meloet-core (docs/architecture.md chapter 1).

  python3 -I tools/arch/core_graph.py              the cycles (strongly connected components) and the leaves
  python3 -I tools/arch/core_graph.py edges A B    the lines that make the edge A -> B
  python3 -I tools/arch/core_graph.py uses A       the modules A uses, with the number of lines
  python3 -I tools/arch/core_graph.py users A      the modules that use A
  python3 -I tools/arch/core_graph.py path A B     a shortest path A -> ... -> B
  python3 -I tools/arch/core_graph.py inside       the edges inside each cycle, fewest lines first
  python3 -I tools/arch/core_graph.py --check      the layers and cycles of tools/arch/core_layers.toml

A node is a top-level module (`play`, `songfile` ...). An edge A -> B is a `crate::B` path in A,
or a `super::` path that leaves A. Comments, strings and items under `#[cfg(test)]` (test
modules and their files too) are not read. Paths through the crate root's `pub use` count for
the module they name.
"""

import bisect
import re
import sys
import tomllib
from collections import defaultdict, deque
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "crates" / "meloet-core" / "src"
LAYERS = Path(__file__).resolve().parent / "core_layers.toml"

LEXEME = re.compile(
    r"""
      //[^\n]*
    | /\*
    | (?<![A-Za-z0-9_])b?r(\#*)"
    | (?<![A-Za-z0-9_])b?"(?:\\.|[^"\\])*"
    | '(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^\\'\n])'
    """,
    re.S | re.X,
)
NOT_NEWLINE = re.compile(r"[^\n]")
CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
ATTRIBUTE = re.compile(r"\s*#\s*\[")
BRACKET = re.compile(r"[{}()\[\];,]")
ITEM_WORD = re.compile(
    r"\s*(?:pub\s*(?:\([^)]*\))?\s*)?"
    r"(fn|impl|struct|enum|trait|type|const|static|mod|use|unsafe|async|extern|let|macro_rules)\b"
)
MOD = re.compile(r"(?<![A-Za-z0-9_])mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*([;{])")
PATH_ATTR = re.compile(r'#\s*\[\s*path\s*=\s*"([^"]+)"\s*\]')
ROOT_WORD = re.compile(r"(?<![A-Za-z0-9_$:])(crate|super|self)\s*::")
USE = re.compile(r"(?<![A-Za-z0-9_])use\s+")
IDENT = re.compile(r"\s*(?:r#)?([A-Za-z_][A-Za-z0-9_]*)")
SPACE = re.compile(r"\s*")


def blank(text):
    """Comments, strings and chars become spaces; newlines stay, so offsets and lines stay."""
    out, pos = [], 0
    while True:
        m = LEXEME.search(text, pos)
        if not m:
            out.append(text[pos:])
            return "".join(out)
        start, end = m.start(), m.end()
        if m.group(0) == "/*":
            depth = 1
            while depth and end < len(text):
                if text.startswith("/*", end):
                    depth, end = depth + 1, end + 2
                elif text.startswith("*/", end):
                    depth, end = depth - 1, end + 2
                else:
                    end += 1
        elif m.group(1) is not None:
            close = text.find('"' + m.group(1), end)
            end = len(text) if close < 0 else close + 1 + len(m.group(1))
        out.append(text[pos:start])
        out.append(NOT_NEWLINE.sub(" ", text[start:end]))
        pos = end


def item_end(code, pos):
    """The end of the item, field, arm or statement that starts at `pos`."""
    while True:
        m = ATTRIBUTE.match(code, pos)
        if not m:
            break
        pos = close_of(code, m.end() - 1)
    commas_end = not ITEM_WORD.match(code, pos)
    depth = 0
    for m in BRACKET.finditer(code, pos):
        c = m.group(0)
        if c in "{([":
            depth += 1
        elif c in "})]":
            depth -= 1
            if depth < 0:
                return m.start()
            if depth == 0 and c == "}":
                return m.end()
        elif depth == 0 and (c == ";" or (c == "," and commas_end)):
            return m.end()
    return len(code)


def close_of(code, pos):
    """The offset after the bracket that closes the one at `pos`."""
    depth = 0
    for m in BRACKET.finditer(code, pos):
        c = m.group(0)
        if c in "{([":
            depth += 1
        elif c in "})]":
            depth -= 1
            if depth == 0:
                return m.end()
    return len(code)


def drop_tests(code):
    pieces, pos = [], 0
    for m in CFG_TEST.finditer(code):
        if m.start() < pos:
            continue
        end = item_end(code, m.end())
        pieces.append(code[pos : m.start()])
        pieces.append(NOT_NEWLINE.sub(" ", code[m.start() : end]))
        pos = end
    pieces.append(code[pos:])
    return "".join(pieces)


def parse_tree(code, pos):
    """A path or use tree after a `::`: its segment lists and where it ends."""
    pos = SPACE.match(code, pos).end()
    if code.startswith("{", pos):
        found, pos = [], pos + 1
        while True:
            pos = SPACE.match(code, pos).end()
            if pos >= len(code) or code[pos] == "}":
                return found, pos + 1
            sub, pos = parse_tree(code, pos)
            found += sub
            pos = SPACE.match(code, pos).end()
            if code.startswith(",", pos):
                pos += 1
            elif not code.startswith("}", pos):
                return found, pos
    if code.startswith("*", pos):
        return [[]], pos + 1
    m = IDENT.match(code, pos)
    if not m:
        return [[]], pos
    pos = m.end()
    after = SPACE.match(code, pos).end()
    if code.startswith("::", after):
        sub, pos = parse_tree(code, after + 2)
        return [[m.group(1)] + s for s in sub], pos
    return [[m.group(1)]], pos


class Graph:
    def __init__(self):
        self.modules = []
        self.edges = defaultdict(list)
        self.unresolved = []
        self.reexports = {}
        self.files = []

    def read(self):
        lib = SRC / "lib.rs"
        self.files.append((lib, ()))
        code = self.load(lib)
        for name, _, _ in self.mod_decls(code):
            self.modules.append(name)
        for m in USE.finditer(code):
            for segments in parse_tree(code, m.end())[0]:
                if len(segments) >= 2 and segments[0] in self.modules:
                    self.reexports[segments[-1]] = segments[0]
        self.walk(lib, code, (), SRC)
        return self

    def load(self, path):
        return drop_tests(blank(path.read_text(encoding="utf-8")))

    @staticmethod
    def mod_decls(code):
        for m in MOD.finditer(code):
            yield m.group(1), m.group(2), m

    def walk(self, path, code, modpath, child_dir):
        raw = path.read_text(encoding="utf-8")
        inline = sorted(
            (m.start(), close_of(code, m.end() - 1), name)
            for name, kind, m in self.mod_decls(code)
            if kind == "{"
        )
        lines = raw.split("\n")
        line_starts = [0]
        for line in lines:
            line_starts.append(line_starts[-1] + len(line) + 1)

        def inner_at(offset):
            return tuple(n for s, e, n in inline if s <= offset < e)

        def line_of(offset):
            return bisect.bisect_right(line_starts, offset)

        if modpath:
            self.scan(path, code, lines, modpath, inner_at, line_of)
        for name, kind, m in self.mod_decls(code):
            if kind != ";":
                continue
            inner = inner_at(m.start())
            item_start = max(code.rfind(c, 0, m.start()) for c in ";{}") + 1
            attr = list(PATH_ATTR.finditer(raw[item_start : m.start()]))
            if attr and not inner:
                child = path.parent / attr[-1].group(1)
            else:
                base = child_dir.joinpath(*inner)
                child = base / f"{name}.rs"
                if not child.exists():
                    child = base / name / "mod.rs"
            if not child.exists():
                raise SystemExit(f"core_graph: no file for `mod {name};` in {path}")
            grand = child.parent if child.name == "mod.rs" else child.with_suffix("")
            self.files.append((child, modpath + inner + (name,)))
            self.walk(child, self.load(child), modpath + inner + (name,), grand)

    def scan(self, path, code, lines, modpath, inner_at, line_of):
        here = modpath[0]
        done = 0
        for m in ROOT_WORD.finditer(code):
            if m.start() < done:
                continue
            trees, done = parse_tree(code, m.end())
            at = modpath + inner_at(m.start())
            for segments in trees:
                target = self.resolve(m.group(1), segments, at)
                line = line_of(m.start())
                if target is None:
                    self.unresolved.append((path, line, lines[line - 1].strip()))
                elif target != here:
                    place = (path.relative_to(ROOT), line, lines[line - 1].strip())
                    if place not in self.edges[here, target]:
                        self.edges[here, target].append(place)

    def resolve(self, root, segments, at):
        if root == "crate":
            full = list(segments)
        elif root == "self":
            full = list(at) + segments
        else:
            base = list(at[:-1])
            while segments and segments[0] == "super":
                base, segments = base[:-1], segments[1:]
            full = base + segments
        full = [s for s in full if s != "self"]
        if not full:
            return None
        if full[0] in self.modules:
            return full[0]
        return self.reexports.get(full[0])

    def out(self, a):
        return {b for (x, b) in self.edges if x == a}

    def sccs(self):
        index, low, stack, on, found = {}, {}, [], set(), []

        def visit(v):
            index[v] = low[v] = len(index)
            stack.append(v)
            on.add(v)
            for w in sorted(self.out(v)):
                if w not in index:
                    visit(w)
                    low[v] = min(low[v], low[w])
                elif w in on:
                    low[v] = min(low[v], index[w])
            if low[v] == index[v]:
                group = []
                while True:
                    w = stack.pop()
                    on.discard(w)
                    group.append(w)
                    if w == v:
                        break
                found.append(sorted(group))

        for v in sorted(self.modules):
            if v not in index:
                visit(v)
        return sorted(found, key=lambda g: (-len(g), g))

    def path(self, a, b):
        before, todo = {a: None}, deque([a])
        while todo:
            v = todo.popleft()
            for w in sorted(self.out(v)):
                if w not in before:
                    before[w] = v
                    todo.append(w)
        if b not in before:
            return None
        found = [b]
        while found[-1] != a:
            found.append(before[found[-1]])
        return found[::-1]


def show_sccs(graph):
    groups = graph.sccs()
    big = [g for g in groups if len(g) > 1]
    print(f"{len(graph.modules)} modules, {len(graph.edges)} edges, {len(big)} cycles")
    for g in big:
        print(f"\ncycle of {len(g)}: {' '.join(g)}")
    leaves = sorted(m for m in graph.modules if not graph.out(m))
    print(f"\nleaves ({len(leaves)}): {' '.join(leaves)}")
    for path, line, text in graph.unresolved:
        print(f"unresolved: {path.relative_to(ROOT)}:{line}: {text}")


def show_edges(graph, a, b):
    for path, line, text in graph.edges.get((a, b), []):
        print(f"{path}:{line}: {text}")


def show_counts(graph, pairs):
    for (a, b), places in sorted(pairs, key=lambda p: (-len(p[1]), p[0])):
        print(f"{len(places):5}  {a} -> {b}")


def show_inside(graph):
    for g in graph.sccs():
        if len(g) < 2:
            continue
        print(f"cycle of {len(g)}")
        inside = [(k, v) for k, v in graph.edges.items() if k[0] in g and k[1] in g]
        for (a, b), places in sorted(inside, key=lambda p: (len(p[1]), p[0])):
            print(f"{len(places):5}  {a} -> {b}")


def check(graph):
    rules = tomllib.loads(LAYERS.read_text(encoding="utf-8"))
    layer_of, alone, problems = {}, set(), []
    for rank, layer in enumerate(rules["layers"]):
        for module in layer["modules"]:
            if module in layer_of:
                problems.append(f"{module} is in two layers")
            layer_of[module] = (rank, layer["name"])
            if layer.get("alone"):
                alone.add(module)
    for module in graph.modules:
        if module not in layer_of:
            problems.append(f"{module} is in no layer: put it in one in {LAYERS.name}")
    for module in layer_of:
        if module not in graph.modules:
            problems.append(f"{module} is in a layer but is not a module of meloet-core")
    allowed = {}
    for cycle in rules.get("cycle", []):
        for edge in cycle["edges"]:
            a, _, b = (s.strip() for s in edge.partition("->"))
            allowed[a, b] = cycle["remove"]
            if (a, b) not in graph.edges:
                problems.append(f"{a} -> {b} is listed under [[cycle]] but is no edge: take it out")
    for (a, b), places in sorted(graph.edges.items()):
        if (a, b) in allowed or a not in layer_of or b not in layer_of:
            continue
        if a in alone:
            why = f"{a} is a leaf ({layer_of[a][1]}) and uses {b}"
        elif layer_of[b][0] > layer_of[a][0]:
            why = f"{a} ({layer_of[a][1]}) uses {b} ({layer_of[b][1]}), a layer above it"
        else:
            continue
        problems.append(why + ":\n" + "\n".join(f"    {p}:{l}: {t}" for p, l, t in places))
    rest = Graph()
    rest.modules = graph.modules
    rest.edges = {k: v for k, v in graph.edges.items() if k not in allowed}
    for g in rest.sccs():
        if len(g) > 1:
            inside = sorted(k for k in rest.edges if k[0] in g and k[1] in g)
            problems.append(
                f"a new cycle: {' '.join(g)}\n" + "\n".join(f"    {a} -> {b}" for a, b in inside)
            )
    for path, line, text in graph.unresolved:
        problems.append(f"a path the tool cannot place: {path.relative_to(ROOT)}:{line}: {text}")
    if problems:
        print("core_graph --check failed:\n- " + "\n- ".join(problems), file=sys.stderr)
        return 1
    print(f"core_graph: {len(graph.modules)} modules in {len(rules['layers'])} layers; "
          f"{len(allowed)} listed edges close the cycles that remain")
    return 0


def main(args):
    graph = Graph().read()
    if args == ["--check"]:
        return check(graph)
    if not args:
        show_sccs(graph)
    elif args[0] == "edges" and len(args) == 3:
        show_edges(graph, args[1], args[2])
    elif args[0] == "uses" and len(args) == 2:
        show_counts(graph, [(k, v) for k, v in graph.edges.items() if k[0] == args[1]])
    elif args[0] == "users" and len(args) == 2:
        show_counts(graph, [(k, v) for k, v in graph.edges.items() if k[1] == args[1]])
    elif args[0] == "path" and len(args) == 3:
        found = graph.path(args[1], args[2])
        print(" -> ".join(found) if found else "no path")
    elif args[0] == "inside" and len(args) == 1:
        show_inside(graph)
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
