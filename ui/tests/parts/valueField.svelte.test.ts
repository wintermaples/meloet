// The box to type a value: what it opens with, what typing keeps, and which keys decide.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it } from "vitest";
import ValueField from "../../src/parts/ValueField.svelte";

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const sent: string[] = [];
let cancels = 0;
beforeEach(() => {
  sent.length = 0;
  cancels = 0;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});

function open(initial: string): { props: { initial: string }; input: HTMLInputElement } {
  const props = $state({
    initial,
    label: "depth",
    onsubmit: (text: string) => sent.push(text),
    oncancel: () => cancels++,
  });
  mounted = mount(ValueField, { target, props });
  flushSync();
  return { props, input: target.querySelector<HTMLInputElement>('[data-test="param-input"]')! };
}

const key = (input: HTMLInputElement, init: KeyboardEventInit) => {
  input.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  flushSync();
};

it("opens with the current value, all of it chosen", () => {
  const { input } = open("40");
  expect(input.value).toBe("40");
  expect(document.activeElement).toBe(input);
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 2]);
});

it("what is typed stays when the shown value moves (a lane playing)", () => {
  const { props, input } = open("40");
  input.value = "75";
  props.initial = "41";
  flushSync();
  props.initial = "42";
  flushSync();
  expect(input.value).toBe("75");
  key(input, { key: "Enter" });
  expect(sent).toEqual(["75"]);
});

it("the Enter that ends a composition does not decide", () => {
  const { input } = open("40");
  input.value = "７５";
  key(input, { key: "Enter", isComposing: true });
  expect(sent).toEqual([]);
  key(input, { key: "Enter" });
  expect(sent).toEqual(["７５"]);
});

it("a box decided as it opened sends nothing and stops, also when the shown value moved since", () => {
  const { props, input } = open("2.40");
  props.initial = "2.55";
  flushSync();
  key(input, { key: "Enter" });
  expect({ sent, cancels }).toEqual({ sent: [], cancels: 1 });
});

it("Esc sends nothing and stops", () => {
  const { input } = open("40");
  input.value = "75";
  key(input, { key: "Escape" });
  expect({ sent, cancels }).toEqual({ sent: [], cancels: 1 });
});
