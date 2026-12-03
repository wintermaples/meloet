// A typed name kept to a count of characters as Rust counts them (chars, not UTF-16 units).
import { describe, expect, it } from "vitest";
import { fitChars } from "../../src/parts/charLimit";

describe("fitChars", () => {
  it("leaves text that fits as it is", () => {
    expect(fitChars("𠮷𠮷", 4, 2)).toBeNull();
    expect(fitChars("abc", 3, 3)).toBeNull();
  });

  it("drops what was just put in at the caret, as maxlength does, never half a character", () => {
    expect(fitChars("𠮷𠮷𠮷", 6, 2)).toEqual({ value: "𠮷𠮷", caret: 4 });
    // 「ab」 typed between 「x」 and 「yz」 with room for one more.
    expect(fitChars("xabyz", 3, 4)).toEqual({ value: "xayz", caret: 2 });
    expect(fitChars("a😀😀b", 5, 3)).toEqual({ value: "a😀b", caret: 3 });
  });

  it("cuts the end when the caret has nothing before it to drop", () => {
    expect(fitChars("𠮷𠮷𠮷", 0, 2)).toEqual({ value: "𠮷𠮷", caret: 0 });
  });
});
