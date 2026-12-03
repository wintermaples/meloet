// The script that scrolls the mixer's strips sideways, only when measuring (ui/src/dev/mixerScript.ts).
import { describe, expect, it } from "vitest";
import { MixerScript, STEP_PX, type MixerTarget } from "../../src/dev/mixerScript";
import { isHistoryPart, isMixerPart, parseUiScript, SCRIPT_REPORT, type Clock, type ScriptRecord } from "../../src/dev/script";

function fakeClock(): { clock: Clock; frames: () => number } {
  let t = 0;
  let frames = 0;
  const clock: Clock = {
    now: () => (t += 1),
    wall: () => 1000 + t,
    wait: async () => {},
    frame: async () => void (frames += 1),
    settle: async () => {},
    everyFrame: () => () => {},
  };
  return { clock, frames: () => frames };
}

/** A strips box 600 wide over content 700 wide (jsdom's scrollLeft does not stop at the ends). */
function stripsBox(width = 600, content = 700): HTMLElement {
  const box = document.createElement("div");
  let left = 0;
  Object.defineProperty(box, "clientWidth", { get: () => width });
  Object.defineProperty(box, "scrollWidth", { get: () => content });
  Object.defineProperty(box, "scrollLeft", { get: () => left, set: (v: number) => (left = Math.max(0, Math.min(content - width, v))) });
  return box;
}

describe("mix-* in MELOET_UI_SCRIPT", () => {
  it("can be read, and is a part of its own", () => {
    const parts = parseUiScript("mix-scroll:300,mix-scroll")!;
    expect(parts).toEqual([
      { kind: "mixScroll", count: 300 },
      { kind: "mixScroll", count: 100 },
    ]);
    expect(parts.every(isMixerPart)).toBe(true);
    expect(parts.some(isHistoryPart)).toBe(false);
    expect(parseUiScript("pr-scroll,hist-scroll")!.some(isMixerPart)).toBe(false);
  });

  it("moves the strips sideways one step a frame, turns at the ends, and writes each step", async () => {
    const { clock, frames } = fakeClock();
    const box = stripsBox();
    const target: MixerTarget = { ready: () => true, strips: () => box };
    const reports: { name: string; json: string }[] = [];
    const script = new MixerScript("mix-scroll:6", parseUiScript("mix-scroll:6")!, target, clock, async (name, json) => void reports.push({ name, json }));
    await script.run();
    const record = JSON.parse(reports.at(-1)!.json) as ScriptRecord;
    expect(reports.at(-1)!.name).toBe(SCRIPT_REPORT);
    expect(record.error).toBeNull();
    expect(record.done).toBe(true);
    const part = record.parts[0]!;
    expect(part.kind).toBe("mixScroll");
    expect(part.steps).toHaveLength(6);
    expect(part.steps.every((s) => s.changed)).toBe(true);
    // 24, 48, 72, 96 (the end is 100: the 5th step goes to 100), then back: 76.
    expect(STEP_PX).toBe(24);
    expect(box.scrollLeft).toBe(76);
    expect(frames()).toBe(6);
  });

  it("strips that fit, or no mixer, end the script with the reason", async () => {
    const { clock } = fakeClock();
    let json = "";
    const fits = new MixerScript("mix-scroll:3", parseUiScript("mix-scroll:3")!, { ready: () => true, strips: () => stripsBox(600, 600) }, clock, async (_, j) => void (json = j));
    await fits.run();
    expect((JSON.parse(json) as ScriptRecord).error).toContain("nothing scrolls sideways");
    let shown = true;
    const box = stripsBox();
    const gone = new MixerScript("mix-scroll:3", parseUiScript("mix-scroll:3")!, { ready: () => true, strips: () => (shown ? box : null) }, clock, async (_, j) => {
      json = j;
    });
    const running = gone.run();
    shown = false;
    await running;
    expect((JSON.parse(json) as ScriptRecord).error).toContain("the mixer is not open");
  });
});
