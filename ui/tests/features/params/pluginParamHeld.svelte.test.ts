// A plugin parameter row keeps the value it let go of until the plugin's values come (they come on their own message,
// not with a state); a plugin that stopped sends none, so its row shows the value it knows.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ParamRow } from "../../../src/bridge";
import { fakeState } from "../../../scenes";
import PluginParamRow from "../../../src/features/params/PluginParamRow.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const row: ParamRow = { id: 3, name: "Mix", kind: { kind: "smooth" }, default: 0, value: 0.2, text: "20 %" };
let props = $state({
  slot: { kind: "insert", insert: { strip: { kind: "master" }, slot: 0 } } as const,
  table: 1,
  plugin: "Plate",
  row,
  tick: 0,
  selected: false,
  automated: false,
  usable: true,
  onselect: () => {},
  markUsable: false,
  add: () => {},
});
let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;

beforeEach(() => {
  app.reset();
  app.setState(fakeState());
  props = { ...props, row: { ...row }, tick: 0, usable: true };
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  mounted = mount(PluginParamRow, { target, props });
  flushSync();
  const bar = slider();
  bar.getBoundingClientRect = () => new DOMRect(0, 0, 100, 10);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

const slider = () => target.querySelector<HTMLElement>('[data-test="param-slider"]')!;
const shownValue = () => Number(slider().getAttribute("aria-valuenow"));
function pointer(type: string, clientX: number): void {
  slider().dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY: 5, button: 0, buttons: type === "pointerup" ? 0 : 1 }));
  flushSync();
}

it("after release the row shows the value let go of until the plugin's values come", () => {
  pointer("pointerdown", 20);
  pointer("pointermove", 80);
  pointer("pointerup", 80);
  expect(app.sent.at(-1)).toEqual(expect.objectContaining({ type: "setPluginParam", value: 0.8, commit: true }));
  expect(shownValue()).toBe(0.8);
  props.row.value = 0.75;
  props.tick += 1;
  flushSync();
  expect(shownValue()).toBe(0.75);
});

it("the plugin stops before its values come: the row shows the value it knows", () => {
  pointer("pointerdown", 20);
  pointer("pointermove", 80);
  pointer("pointerup", 80);
  expect(shownValue()).toBe(0.8);
  props.usable = false;
  flushSync();
  expect(shownValue()).toBe(0.2);
});

it("the plugin stops during the drag: after release the row shows the value it knows", () => {
  pointer("pointerdown", 20);
  pointer("pointermove", 80);
  props.usable = false;
  flushSync();
  pointer("pointerup", 80);
  expect(shownValue()).toBe(0.2);
});
