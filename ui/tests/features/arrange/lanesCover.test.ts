// A box laid over the whole clip area (position: absolute; inset: 0) is drawn above its rows: the automation lanes,
// the comping band and the clash strip take their own presses, so such a box must let the pointer through.
// jsdom has no layout (no elementsFromPoint), so the rule is read from Arrange.svelte: its template and its CSS.
import { parse, type AST } from "svelte/compiler";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob<string>("../../../src/features/arrange/Arrange.svelte", { query: "?raw", import: "default", eager: true });
const ast = parse(Object.values(sources)[0]!, { modern: true });

const classesOf = (el: AST.RegularElement): string[] => {
  const attr = el.attributes.find((a): a is AST.Attribute => a.type === "Attribute" && a.name === "class");
  if (!attr || !Array.isArray(attr.value)) return [];
  return attr.value.flatMap((v) => (v.type === "Text" ? v.data.split(/\s+/).filter(Boolean) : []));
};

/** The fragments right under a node (an element's, or each branch of a block). */
function fragmentsOf(node: object): AST.Fragment[] {
  return Object.values(node).filter((v): v is AST.Fragment => typeof v === "object" && v !== null && (v as { type?: string }).type === "Fragment");
}

/** The elements of a fragment and of the blocks in it, not looking inside elements or components. */
function elementsIn(fragment: AST.Fragment): AST.RegularElement[] {
  return fragment.nodes.flatMap((n) => {
    if (n.type === "RegularElement") return [n];
    if (n.type === "IfBlock" || n.type === "EachBlock" || n.type === "KeyBlock") return fragmentsOf(n).flatMap(elementsIn);
    return [];
  });
}

function findElement(fragment: AST.Fragment, cls: string): AST.RegularElement | null {
  for (const n of fragment.nodes) {
    if (n.type === "RegularElement" && classesOf(n).includes(cls)) return n;
    for (const f of fragmentsOf(n)) {
      const found = findElement(f, cls);
      if (found) return found;
    }
  }
  return null;
}

/** The declarations of the rules whose selector is `.cls` alone. */
function declarationsOf(cls: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const rule of ast.css?.children ?? []) {
    if (rule.type !== "Rule") continue;
    const alone = rule.prelude.children.some((complex) => {
      const parts = complex.children.flatMap((rel) => rel.selectors);
      return parts.length === 1 && parts[0]!.type === "ClassSelector" && parts[0]!.name === cls;
    });
    if (!alone) continue;
    for (const d of rule.block.children) if (d.type === "Declaration") out.set(d.property, d.value);
  }
  return out;
}

describe("the arrange's clip area", () => {
  const lanes = findElement(ast.fragment, "lanes");
  const covering = elementsIn(lanes!.fragment).flatMap((el) =>
    classesOf(el).flatMap((cls) => {
      const d = declarationsOf(cls);
      return d.get("position") === "absolute" && d.get("inset") === "0" ? [{ cls, pointerEvents: d.get("pointer-events") ?? "auto" }] : [];
    }),
  );

  it("has boxes laid over the whole area, the WebGL picture among them", () => {
    expect(lanes).not.toBeNull();
    expect(covering.map((c) => c.cls)).toContain("fill");
  });

  it("lets the pointer through every box laid over the whole area", () => {
    expect(covering.filter((c) => c.pointerEvents !== "none")).toEqual([]);
  });
});
