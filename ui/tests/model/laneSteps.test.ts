// The values of a lane of steps as core gives them (docs/architecture.md 21-5, `on_step` and `step_count` in meloet-model,
// `plugin_step_count` in core): the nearest step, the later one from the middle; how many steps a lane has.
import { describe, expect, it } from "vitest";
import type { AutoTarget, InsertView, ParamKind, PluginSlotRef } from "../../src/bridge";
import { EFFECT_PARAMS } from "../../src/bridge/types";
import { laneSteps, MASTER_HOME, onStep } from "../../src/model/lanes";

describe("onStep", () => {
  it.each([
    // steps, value, on the step
    [2, 0, 0],
    [2, 0.3, 0],
    [2, 0.4999, 0],
    [2, 0.5, 1],
    [2, 0.7, 1],
    [2, 1, 1],
    [2, -0.2, 0],
    [2, 1.4, 1],
    [3, 0.2499, 0],
    [3, 0.25, 0.5],
    [3, 0.5, 0.5],
    [3, 0.7499, 0.5],
    [3, 0.75, 1],
    [5, 0.1, 0],
    [5, 0.125, 0.25],
    [5, 0.375, 0.5],
    [5, 0.625, 0.75],
    [5, 0.874, 0.75],
    [5, 0.875, 1],
  ])("%i steps: %f is on %f", (steps, value, on) => {
    expect(onStep(value, steps)).toBe(on);
  });

  it("a step that is not a whole share is the f32 the song keeps", () => {
    expect(onStep(0.5, 4)).toBe(Math.fround(2 / 3));
    expect(onStep(0.2, 4)).toBe(Math.fround(1 / 3));
  });

  it("with fewer than two steps, and for what is not a number, the value as it is", () => {
    expect(onStep(0.37, 1)).toBe(0.37);
    expect(onStep(0.37, 0)).toBe(0.37);
    expect(onStep(Number.NaN, 2)).toBeNaN();
  });
});

describe("laneSteps", () => {
  const slot = (id: number, effect: InsertView["effect"]): InsertView => ({ id, effect, bypassed: false, key: null });
  const plugin = { kind: "plugin" } as unknown as InsertView["effect"];
  const owner = {
    id: 7,
    slots: [slot(40, { kind: "builtin", effect: "delay" }), null, slot(42, plugin), null] as [InsertView | null, InsertView | null, InsertView | null, InsertView | null],
  };
  const of = (id: string) => EFFECT_PARAMS.delay.findIndex((p) => p.id === id);
  const lane = (target: AutoTarget, step = true) => ({ target, step });
  const none = () => undefined;

  it("the mute has 2, also with nothing else known", () => {
    expect(laneSteps(owner, lane({ kind: "mute" }), none)).toBe(2);
  });

  it("a built-in effect's parameter: its steps, 2 for on/off, none for a smooth one", () => {
    expect(laneSteps(owner, lane({ kind: "insert", insert: 40, param: of("intervalStep") }), none)).toBe(5);
    expect(laneSteps(owner, lane({ kind: "insert", insert: 40, param: of("sync") }), none)).toBe(2);
    expect(laneSteps(owner, lane({ kind: "insert", insert: 40, param: of("feedback") }), none)).toBeNull();
  });

  it("a lane that is not of steps, and the master's, take any value", () => {
    expect(laneSteps(owner, lane({ kind: "insert", insert: 40, param: of("sync") }, false), none)).toBeNull();
    expect(laneSteps({ ...owner, id: MASTER_HOME }, lane({ kind: "insert", insert: 40, param: of("sync") }), none)).toBeNull();
  });

  it("a plugin's parameter: by the kind of the table the params panel shows at that place; none while it shows another", () => {
    const asked: [PluginSlotRef, number][] = [];
    const kinds = (kind: ParamKind | undefined) => (place: PluginSlotRef, param: number) => {
      asked.push([place, param]);
      return kind;
    };
    const insert = lane({ kind: "insert", insert: 42, param: 9 });
    expect(laneSteps(owner, insert, kinds({ kind: "toggle" }))).toBe(2);
    expect(laneSteps(owner, insert, kinds({ kind: "steps", steps: 7, labels: [] }))).toBe(7);
    expect(laneSteps(owner, insert, kinds({ kind: "smooth" }))).toBeNull();
    expect(laneSteps(owner, insert, kinds(undefined))).toBeNull();
    expect(laneSteps(owner, lane({ kind: "instrument", param: 3 }), kinds({ kind: "steps", steps: 4, labels: [] }))).toBe(4);
    expect(asked.at(0)).toEqual([{ kind: "insert", insert: { strip: { kind: "track", id: 7 }, slot: 2 } }, 9]);
    expect(asked.at(-1)).toEqual([{ kind: "instrument", track: 7 }, 3]);
  });
});
