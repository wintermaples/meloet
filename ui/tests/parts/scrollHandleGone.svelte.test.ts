// A scroll handle that goes away while it is held (everything fits now) ends its drag: a later hover over the handle scrolls
// nothing, and the next Esc is not taken by the old drag.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it } from "vitest";
import HScrollbar from "../../src/parts/HScrollbar.svelte";
import VScrollbar from "../../src/parts/VScrollbar.svelte";
import { cancelDrag } from "../../src/state/drag.svelte";

let mounted: Record<string, unknown> | null = null;
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  document.body.replaceChildren();
});

const pointer = (el: Element, type: string, init: PointerEventInit) =>
  el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, isPrimary: true, ...init }));

it("the arrange's handle that goes away at the left end leaves no drag behind", () => {
  const target = document.createElement("div");
  document.body.append(target);
  // As the arrange gives it when the song ends early: total = max(scrollRight = 0, scrollX) + visible.
  const s = $state({ offset: 300 });
  const scrolls: number[] = [];
  const props = {
    get total() {
      return Math.max(0, s.offset) + 800;
    },
    visible: 800,
    get offset() {
      return s.offset;
    },
    onscroll: (o: number) => {
      scrolls.push(o);
      s.offset = o;
    },
  };
  mounted = mount(HScrollbar, { target, props });
  flushSync();
  const thumb = () => target.querySelector<HTMLElement>('[data-testid="hscrollbar-thumb"]');
  const held = thumb()!;
  pointer(held, "pointerdown", { button: 0, clientX: 500 });
  pointer(held, "pointermove", { buttons: 1, clientX: 0 });
  flushSync();
  expect(thumb()).toBeNull();
  // The release reaches what is under the pointer now.
  pointer(target, "pointerup", { button: 0, clientX: 0 });
  s.offset = 600;
  flushSync();
  pointer(thumb()!, "pointermove", { buttons: 0, clientX: 300 });
  flushSync();
  expect(scrolls).toEqual([0]);
  expect(s.offset).toBe(600);
  expect(cancelDrag()).toBe(false);
  expect(s.offset).toBe(600);
});

it("the strips' handle that goes away while held leaves no drag behind", () => {
  const target = document.createElement("div");
  document.body.append(target);
  const s = $state({ total: 2000, offset: 0 });
  const scrolls: number[] = [];
  mounted = mount(VScrollbar, {
    target,
    props: {
      get total() {
        return s.total;
      },
      visible: 500,
      get offset() {
        return s.offset;
      },
      onscroll: (o: number) => {
        scrolls.push(o);
        s.offset = o;
      },
    },
  });
  flushSync();
  const thumb = () => target.querySelector<HTMLElement>('[data-test="mixer-vscrollbar"] .thumb');
  pointer(thumb()!, "pointerdown", { button: 0, clientY: 10 });
  pointer(thumb()!, "pointermove", { buttons: 1, clientY: 30 });
  // Strips are removed (by the AI link, say) until all fit: the bar goes away while held.
  s.total = 400;
  s.offset = 0;
  flushSync();
  expect(thumb()).toBeNull();
  pointer(target, "pointermove", { buttons: 1, clientY: 60 });
  pointer(target, "pointerup", { button: 0, clientY: 60 });
  s.total = 2000;
  flushSync();
  pointer(thumb()!, "pointermove", { buttons: 0, clientY: 200 });
  expect(scrolls.length).toBe(1);
  expect(cancelDrag()).toBe(false);
  expect(s.offset).toBe(0);
});

it("a move with no button held (the release was lost) ends the handle's drag: it scrolls nothing, and Esc is not taken", () => {
  const target = document.createElement("div");
  document.body.append(target);
  const s = $state({ offset: 0 });
  const scrolls: number[] = [];
  mounted = mount(HScrollbar, {
    target,
    props: {
      total: 4000,
      visible: 800,
      get offset() {
        return s.offset;
      },
      onscroll: (o: number) => {
        scrolls.push(o);
        s.offset = o;
      },
    },
  });
  flushSync();
  const thumb = () => target.querySelector<HTMLElement>('[data-testid="hscrollbar-thumb"]')!;
  pointer(thumb(), "pointerdown", { button: 0, clientX: 10 });
  pointer(thumb(), "pointermove", { buttons: 1, clientX: 30 });
  flushSync();
  expect(scrolls).toHaveLength(1);
  const at = s.offset;
  pointer(thumb(), "pointermove", { buttons: 0, clientX: 200 });
  flushSync();
  expect(scrolls).toHaveLength(1);
  expect(cancelDrag()).toBe(false);
  expect(s.offset).toBe(at);
});
