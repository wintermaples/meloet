// A drag holds the pointer through holdPointer: it ends exactly once, also when the element that held the pointer leaves the
// page (its own listeners then hear nothing more), and leaves no listener behind.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cancelDrag, holdPointer, onDragCancel, pointerHeld, watchPointer, type HoldEnd } from "../../src/state/drag.svelte";

const pointer = (target: EventTarget, type: string, init: PointerEventInit = {}) =>
  target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, isPrimary: true, button: type === "pointermove" ? -1 : 0, ...init }));

describe("holdPointer", () => {
  let el: HTMLElement;
  let other: HTMLElement;
  let ends: { how: HoldEnd; type: string | null }[];
  let moves: number[];
  let added: string[];
  let removed: string[];

  /** A part's drag: Esc's canceler, and the end of the hold. */
  function startDrag(): { stop: () => void } {
    let held: (() => void) | null = null;
    const stopCancel = onDragCancel(() => {
      if (!held) return false;
      held();
      held = null;
      return true;
    });
    el.addEventListener("pointerdown", (e) => {
      held = holdPointer(el, e, {
        move: (ev) => moves.push(ev.clientX),
        end: (how, ev) => {
          held = null;
          ends.push({ how, type: ev?.type ?? null });
        },
      });
    });
    return { stop: stopCancel };
  }

  beforeEach(() => {
    el = document.createElement("div");
    other = document.createElement("div");
    document.body.append(el, other);
    ends = [];
    moves = [];
    added = [];
    removed = [];
    const add = window.addEventListener.bind(window);
    const remove = window.removeEventListener.bind(window);
    vi.spyOn(window, "addEventListener").mockImplementation((type, f, o) => {
      added.push(type);
      add(type, f, o);
    });
    vi.spyOn(window, "removeEventListener").mockImplementation((type, f, o) => {
      removed.push(type);
      remove(type, f, o);
    });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    document.body.replaceChildren();
  });

  it("ends as gone once when the element is removed mid-drag, and nothing moves after", () => {
    const drag = startDrag();
    pointer(el, "pointerdown", { clientX: 10 });
    pointer(el, "pointermove", { clientX: 20, buttons: 1 });
    el.remove();
    // The release reaches whatever is under the pointer now.
    pointer(other, "pointermove", { clientX: 30, buttons: 1 });
    pointer(other, "pointerup", { clientX: 30 });
    // A later hover over the same place moves nothing.
    pointer(other, "pointermove", { clientX: 40, buttons: 0 });
    expect(moves).toEqual([20]);
    expect(ends).toEqual([{ how: "gone", type: "pointermove" }]);
    expect(cancelDrag()).toBe(false);
    drag.stop();
  });

  it("ends as gone when the capture is lost because the element left the page", () => {
    const drag = startDrag();
    pointer(el, "pointerdown");
    el.remove();
    pointer(document, "lostpointercapture");
    expect(ends).toEqual([{ how: "gone", type: "lostpointercapture" }]);
    drag.stop();
  });

  it("ends as up on a release outside the element", () => {
    const drag = startDrag();
    pointer(el, "pointerdown", { clientX: 10 });
    pointer(other, "pointermove", { clientX: 15, buttons: 1 });
    pointer(other, "pointerup", { clientX: 15 });
    pointer(el, "pointerup", { clientX: 15 });
    expect(moves).toEqual([15]);
    expect(ends).toEqual([{ how: "up", type: "pointerup" }]);
    expect(cancelDrag()).toBe(false);
    drag.stop();
  });

  it("ends as gone on pointercancel, on the window losing the focus, and on a press whose release was never seen", () => {
    const drag = startDrag();
    pointer(el, "pointerdown");
    pointer(el, "pointercancel");
    pointer(el, "pointerdown");
    window.dispatchEvent(new Event("blur"));
    pointer(el, "pointerdown");
    pointer(other, "pointerdown");
    expect(ends).toEqual([
      { how: "gone", type: "pointercancel" },
      { how: "gone", type: null },
      { how: "gone", type: "pointerdown" },
    ]);
    drag.stop();
  });

  it("does not end on the focus leaving an element inside the page", () => {
    const drag = startDrag();
    const input = document.createElement("input");
    document.body.append(input);
    input.focus();
    pointer(el, "pointerdown");
    input.blur();
    expect(ends).toEqual([]);
    pointer(el, "pointerup");
    expect(ends).toEqual([{ how: "up", type: "pointerup" }]);
    drag.stop();
  });

  it("follows only its own pointer", () => {
    const drag = startDrag();
    pointer(el, "pointerdown", { clientX: 10 });
    pointer(el, "pointermove", { clientX: 50, pointerId: 2, buttons: 1 });
    pointer(el, "pointerup", { pointerId: 2 });
    expect(moves).toEqual([]);
    expect(ends).toEqual([]);
    pointer(el, "pointerup");
    expect(ends.map((e) => e.how)).toEqual(["up"]);
    drag.stop();
  });

  it("Esc lets go without ending, and no listener is left on the window", () => {
    const drag = startDrag();
    pointer(el, "pointerdown", { clientX: 10 });
    expect(added.length).toBeGreaterThan(0);
    expect(cancelDrag()).toBe(true);
    pointer(el, "pointermove", { clientX: 20, buttons: 1 });
    pointer(el, "pointerup");
    expect(moves).toEqual([]);
    expect(ends).toEqual([]);
    expect(removed.sort()).toEqual(added.sort());
    drag.stop();
  });

  it("no listener is left on the window after a drag ends either way", () => {
    const drag = startDrag();
    pointer(el, "pointerdown");
    pointer(el, "pointerup");
    pointer(el, "pointerdown");
    el.remove();
    pointer(other, "pointerup");
    expect(ends.map((e) => e.how)).toEqual(["up", "gone"]);
    expect(removed.sort()).toEqual(added.sort());
    drag.stop();
  });

  it("says a button is held from the press until the release", () => {
    const drag = startDrag();
    pointer(el, "pointerdown");
    expect(pointerHeld()).toBe(true);
    pointer(el, "pointerup");
    expect(pointerHeld()).toBe(false);
    drag.stop();
  });

  it("a drag let go (Esc, its part destroyed) no longer says a button is held; the press that counts still does", () => {
    const drag = startDrag();
    pointer(el, "pointerdown");
    expect(cancelDrag()).toBe(true);
    expect(pointerHeld()).toBe(false);
    const app = document.createElement("div");
    app.className = "app";
    app.append(el);
    document.body.append(app);
    const stop = watchPointer(document);
    pointer(el, "pointerdown");
    expect(cancelDrag()).toBe(true);
    expect(pointerHeld()).toBe(true);
    pointer(el, "pointerup");
    expect(pointerHeld()).toBe(false);
    stop();
    drag.stop();
  });
});

describe("pointerHeld", () => {
  let app: HTMLElement;
  let stop: () => void;
  beforeEach(() => {
    app = document.createElement("div");
    app.className = "app";
    document.body.append(app);
    stop = watchPointer(document);
  });
  afterEach(() => {
    stop();
    document.body.replaceChildren();
  });

  it("counts a press of the main button inside the app, until the release", () => {
    pointer(app, "pointerdown");
    expect(pointerHeld()).toBe(true);
    pointer(app, "pointerup");
    expect(pointerHeld()).toBe(false);
  });

  it("is freed by a move with no button down, the window losing the focus, the page hidden and the next press", () => {
    pointer(app, "pointerdown");
    pointer(app, "pointermove", { buttons: 1 });
    expect(pointerHeld()).toBe(true);
    pointer(document.body, "pointermove", { buttons: 0 });
    expect(pointerHeld()).toBe(false);

    pointer(app, "pointerdown");
    window.dispatchEvent(new Event("blur"));
    expect(pointerHeld()).toBe(false);

    pointer(app, "pointerdown");
    const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    hidden.mockRestore();
    expect(pointerHeld()).toBe(false);

    pointer(app, "pointerdown");
    // The next press outside the app (a menu list in body): the release of the first was never seen.
    pointer(document.body, "pointerdown");
    expect(pointerHeld()).toBe(false);
  });

  it("does not count a press in a text box, outside the app, of another button or of a second finger", () => {
    const input = document.createElement("input");
    const area = document.createElement("textarea");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    const inner = document.createElement("span");
    editable.append(inner);
    app.append(input, area, editable);
    for (const target of [input, area, inner, document.body]) {
      pointer(target, "pointerdown");
      expect(pointerHeld(), target.nodeName).toBe(false);
    }
    pointer(app, "pointerdown", { button: 2 });
    expect(pointerHeld()).toBe(false);
    pointer(app, "pointerdown", { isPrimary: false, pointerId: 7 });
    expect(pointerHeld()).toBe(false);
  });
});
