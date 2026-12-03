// The sizes of the band rules (written by `cargo test -p meloet-core` into bridge/generated/layout.ts) against the tokens the
// screen's CSS reads: the same number at 100 %, and that number times the scale at 125 % (spec 1 "Rules for the scale").
import { describe, expect, it } from "vitest";
import * as rules from "../../src/bridge/generated/layout";
import { SCALES, size, tokensAt, type SizeName } from "../../src/design/tokens";

type Rule = keyof typeof rules;

/** A size of the rules that is a token of spec 1. */
const TOKEN: Partial<Record<Rule, SizeName>> = {
  SIZE_MENUBAR: "size.menubar",
  SIZE_TRANSPORT: "size.transport",
  SIZE_BANDROW: "size.bandrow",
  SIZE_STATUS: "size.status",
  SIZE_METER_FULL: "size.meter.full",
  SIZE_METER_SLIM: "size.meter.slim",
  SIZE_OVERVIEW: "size.overview",
  SIZE_LANE: "size.lane",
  SIZE_ROW: "size.row",
  BAND_TOOLS: "size.toolbar",
  SIZE_SHELF: "size.shelf",
  SIZE_TAB_V: "size.tab.v",
};

/** A size of the rules that spec 3 adds up from the rows of a band, each row a token. */
const SUM: Partial<Record<Rule, (t: Record<string, number>) => number>> = {
  // The 3 ruler rows and one track.
  ARRANGE_ROWS: (t) => 3 * t["size.row"]! + t["size.track"]!,
  // Toolbar, chord row, ruler, 10 note rows, velocity, CC tabs.
  PIANO_ROLL_MIN: (t) => t["size.toolbar"]! + t["size.row"]! + t["mock.pianoroll.ruler"]! + 10 * t["size.note"]! + t["size.lane.vel"]! + t["size.row"]!,
};

/** Numbers of spec 1 and spec 3 that no token holds. */
const RULES_ONLY: readonly Rule[] = ["PIANO_ROLL_MAX", "MIXER_MIN", "MIXER_MAX", "HISTORY", "WORK_MIN_WIDTH", "MIN_WINDOW", "MAX_BOTTOM_OPEN"];

describe("the band rules' sizes and tokens.ts", () => {
  it("every size the rules write is in exactly one of the lists above", () => {
    const listed = [...Object.keys(TOKEN), ...Object.keys(SUM), ...RULES_ONLY].sort();
    expect(listed).toEqual(Object.keys(rules).sort());
  });

  it.each(Object.entries(TOKEN))("%s is %s at 100 % and at 125 %", (rule, token) => {
    const px = rules[rule as Rule] as number;
    expect([...size[token]]).toEqual(SCALES.map((scale) => (px * scale) / 100));
  });

  it.each(Object.entries(SUM))("%s is the sum of its rows at 100 % and at 125 %", (rule, sum) => {
    const px = rules[rule as Rule] as number;
    for (const scale of SCALES) expect(sum(tokensAt(scale, 1) as Record<string, number>), `${scale} %`).toBe((px * scale) / 100);
  });
});
