// fold(): how a row's parts leave it, by "hide", "stub" or "overflow" (spec 3 "Fitting in the smallest window").
import { describe, expect, it } from "vitest";
import { fold, type FoldStep } from "../../src/parts/fit";

type P = "a" | "b" | "c";
// Each part adds 30 (with its gap); what never leaves is 100; the overflow button with its gap is 36.
const widths = { base: 100, a: 30, b: 30, c: 30 };
const OVERFLOW = 36;
const inOrder = (set: Set<P>) => [...set].sort();

describe("fold()", () => {
  it("keeps everything when it fits, with no overflow part", () => {
    const order: FoldStep<P>[] = [
      { part: "a", leaves: "overflow" },
      { part: "b", leaves: "overflow" },
      { part: "c", leaves: "overflow" },
    ];
    const r = fold(order, 190, widths, {}, OVERFLOW);
    expect(r.shown).toEqual({ a: true, b: true, c: true });
    expect(r.inOverflow.size).toBe(0);
    expect(r.need).toBe(190);
  });

  it("parts leave in the order given, not in row order", () => {
    const order: FoldStep<P>[] = [
      { part: "c", leaves: "hide" },
      { part: "a", leaves: "hide" },
      { part: "b", leaves: "hide" },
    ];
    expect(fold(order, 160, widths, {}, OVERFLOW).shown).toEqual({ a: true, b: true, c: false });
    expect(fold(order, 130, widths, {}, OVERFLOW).shown).toEqual({ a: false, b: true, c: false });
    expect(fold(order, 100, widths, {}, OVERFLOW).shown).toEqual({ a: false, b: false, c: false });
  });

  it("a stub leaves its own ▾ in the row", () => {
    const order: FoldStep<P>[] = [
      { part: "a", leaves: "stub" },
      { part: "b", leaves: "hide" },
    ];
    // 100 + 28 (a's ▾) + 30 = 158 fits in 158 once a leaves.
    const r = fold(order, 158, widths, { a: 28 }, OVERFLOW);
    expect(r.shown).toEqual({ a: false, b: true });
    expect(r.need).toBe(158);
    expect(r.inOverflow.size).toBe(0);
  });

  it("counts the overflow button once, as soon as one part goes in", () => {
    const order: FoldStep<P>[] = [
      { part: "a", leaves: "overflow" },
      { part: "b", leaves: "overflow" },
    ];
    const wide = { base: 100, a: 50, b: 30 } as typeof widths;
    // All: 180. a leaves: 180 − 50 + 36 = 166.
    const one = fold(order, 170, wide, {}, OVERFLOW);
    expect(one.shown).toEqual({ a: false, b: true });
    expect(inOrder(one.inOverflow)).toEqual(["a"]);
    expect(one.need).toBe(166);
    // Less room: b goes in too, and the button is not counted again (166 − 30 = 136).
    const two = fold(order, 165, wide, {}, OVERFLOW);
    expect(inOrder(two.inOverflow)).toEqual(["a", "b"]);
    expect(two.need).toBe(136);
  });

  it("the button can make a part leave that would have fitted without it", () => {
    const order: FoldStep<P>[] = [
      { part: "a", leaves: "overflow" },
      { part: "b", leaves: "overflow" },
    ];
    // 100 + 60 = 160 is too wide for 150; a leaves (130) but the button makes it 166, still too wide: b leaves too.
    const r = fold(order, 150, { base: 100, a: 30, b: 30 } as typeof widths, {}, OVERFLOW);
    expect(inOrder(r.inOverflow)).toEqual(["a", "b"]);
    expect(r.need).toBe(136);
  });

  it("mixes the three ways in one row", () => {
    const order: FoldStep<P>[] = [
      { part: "a", leaves: "overflow" },
      { part: "b", leaves: "stub" },
      { part: "c", leaves: "hide" },
    ];
    const r = fold(order, 0, widths, { b: 20 }, OVERFLOW);
    expect(r.shown).toEqual({ a: false, b: false, c: false });
    expect(inOrder(r.inOverflow)).toEqual(["a"]);
    expect(r.need).toBe(100 + 20 + 36);
  });

  it("a part that only comes into room left is decided after, with the overflow button counted", () => {
    const order: FoldStep<P>[] = [{ part: "a", leaves: "overflow" }];
    const bars = 20;
    const fitsBars = (available: number) => {
      const r = fold(order, available, { base: 100, a: 30 } as typeof widths, {}, OVERFLOW);
      return r.need + bars <= available;
    };
    expect(fitsBars(150)).toBe(true); // 130 + 20
    expect(fitsBars(149)).toBe(false); // a stays in the row; the bars never push it out
    expect(fold(order, 129, { base: 100, a: 30 } as typeof widths, {}, OVERFLOW).need).toBe(136);
    expect(fitsBars(129)).toBe(false); // a went in, and the button is counted: 136 + 20 > 129
  });
});
