// The fake's copy of the band rules gives the numbers of crates/meloet-core/src/layout.rs.
// The table is written by `cargo test -p meloet-core layout` (ui/tests/fixtures/layout.table.json).
import { describe, expect, it } from "vitest";
import { FakeBands } from "../../scenes";
import type { Band } from "../../src/bridge/types";
import table from "../fixtures/layout.table.json";

interface Row {
  window: number;
  open: Band[];
  chosen: Partial<Record<Band, number>>;
  timelineOpen: boolean;
  lyricsStrip: boolean;
  folded: { band: Band; why: "third" | "tooLow" } | null;
  layout: { meter: "full" | "slim"; arrangeHeight: number; arrangeOverview: boolean; lower: { band: Band; height: number }[]; lyricsStrip: boolean };
}
const rows = (table as { rows: Row[] }).rows;

describe("layout.table.json through FakeBands", () => {
  it("the table is there", () => expect(rows.length).toBe(776));
  const sets = [...new Set(rows.map((r) => r.open.join("+")))];
  it.each(sets)("bands open: [%s]", (set) => {
    for (const row of rows.filter((r) => r.open.join("+") === set)) {
      const name = JSON.stringify({ window: row.window, open: row.open, chosen: row.chosen, timelineOpen: row.timelineOpen, lyricsStrip: row.lyricsStrip });
      const b = new FakeBands(row.window);
      let folded: Row["folded"] = null;
      for (const band of row.open) folded = b.toggle(band);
      for (const [band, size] of Object.entries(row.chosen)) b.choose(band as Band, size);
      const l = b.layout({ lyricsLane: false, lyricsStrip: row.lyricsStrip, timelineOpen: row.timelineOpen });
      expect(folded, name).toEqual(row.folded);
      const { meter, arrangeHeight, arrangeOverview, lower, lyricsStrip } = l;
      expect({ meter, arrangeHeight, arrangeOverview, lower, lyricsStrip }, name).toEqual(row.layout);
    }
  });
});
