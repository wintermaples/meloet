// A parameter row shown disabled (a knob the sound does not use, a row that does nothing now) changes nothing by the mouse,
// as it changes nothing by the keys: its on/off switch, its ◂ ▸ and its squares send no step.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { EFFECT_PARAMS } from "../../../src/bridge/types";
import ParamRow from "../../../src/features/params/ParamRow.svelte";
import { paramUi } from "../../../src/state/paramUi.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const param = (id: string) => EFFECT_PARAMS.delay.findIndex((p) => p.id === id);

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  app.setState(app.stateWith(() => {}));
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

function show(id: string, value: number, disabled: boolean): void {
  mounted = mount(ParamRow, {
    target,
    props: {
      insert: { strip: { kind: "track", id: 11 }, slot: 0 },
      effect: "delay",
      param: param(id),
      name: id,
      value,
      selected: false,
      disabled,
      onselect: () => {},
      mark: { on: false, usable: false, add: () => {} },
    },
  });
  flushSync();
}
const press = (sel: string) => {
  target.querySelector<HTMLButtonElement>(sel)!.click();
  flushSync();
};

it("a disabled on/off row: a press on its switch sends nothing", () => {
  show("sync", 1, true);
  press("[data-test=param-switch]");
  expect(app.sent).toEqual([]);
});

it("a disabled row of steps: ◂, ▸ and a square send nothing", () => {
  show("intervalStep", 2, true);
  press("[data-test=param-prev]");
  press("[data-test=param-next]");
  press(".square");
  expect(app.sent).toEqual([]);
});

it("a disabled row of a smooth value: the typing box Enter asks for does not open", () => {
  paramUi.typing = param("feedback");
  show("feedback", 35, true);
  expect(target.querySelector("[data-test=param-input]")).toBeNull();
  paramUi.typing = null;
});

it("the same rows not disabled send one step each", () => {
  show("sync", 1, false);
  press("[data-test=param-switch]");
  expect(app.sent).toEqual([{ type: "setParam", insert: { strip: { kind: "track", id: 11 }, slot: 0 }, effect: "delay", param: param("sync"), value: 0, commit: true }]);
});
