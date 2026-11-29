// Protocol 40 (2026-11-28): the drum patterns leave the shelf for the piano roll's 「パターン ▾」. ▶ names the shown track,
// 「置く」 writes into the shown take from a tick, and a kit without some keys says how many notes it left out.
import { describe, expect, it } from "vitest";
import { PATTERN_GROUPS, PROTOCOL_VERSION, type AppState, type Command, type StatusMessage } from "../src/bridge";
import { fakeState } from "../src/bridge/fake";
import { t } from "../src/text";

describe("shape of protocol 40", () => {
  it("version 40 or later; the rows and the ▶ of the patterns are in the piano roll, no longer in the shelf", () => {
    expect(PROTOCOL_VERSION).toBeGreaterThanOrEqual(40);
    const s: AppState = fakeState();
    expect(s.pianoRoll.patterns.length).toBe(49);
    expect(s.pianoRoll.patterns[0]).toEqual({ id: "eightBeat", group: "basic", bars: 1 });
    expect(s.pianoRoll.patternSample).toBeNull();
    expect(new Set(s.pianoRoll.patterns.map((p) => p.group))).toEqual(new Set(PATTERN_GROUPS));
    for (const gone of ["patterns", "selectedPattern", "patternSample"]) expect(gone in s.shelf).toBe(false);
  });

  it("the intents: ▶ with the track, 「置く」 with the take and the tick; one more message with its text", () => {
    const commands: Command[] = [
      { type: "playPattern", id: "funk", track: 3 },
      { type: "playPattern", id: "funk", track: null },
      { type: "addPattern", take: 12, id: "funk", start: 7680 },
      { type: "addPattern", take: null, id: "funk", start: 0 },
    ];
    expect(commands.map((c) => c.type)).toEqual(["playPattern", "playPattern", "addPattern", "addPattern"]);
    const message: StatusMessage = { id: "patternKeysMissing", count: 5 };
    expect(t("msg.patternKeysMissing", { count: message.count })).toBe("5 つの音は、この音源にないキーなので書きませんでした。");
  });
});
