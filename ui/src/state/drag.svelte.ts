// A drag in progress, as the rest of the screen sees it: the reading the status line shows, and the cancel Esc runs first.

// ---- The reading while dragging (spec 2 "Reading in place": the same value is also shown on the status line) ----

/** Only while dragging, the text of the value being moved (「+0.0960 ・ +2 半音」 and so on). When this is set, the status line shows it instead of the core's text. */
export const dragReading = $state({ text: null as string | null });

// ---- "Cancel the drag" at the very front of the Esc order (spec 4 "Cancel the drag and go back to before the move") ----

let cancelers: Array<() => boolean> = [];

/** A part that has a drag registers here. Remove with the returned function. canceler returns true after cancelling if dragging, otherwise false. */
export function onDragCancel(canceler: () => boolean): () => void {
  cancelers.push(canceler);
  return () => {
    cancelers = cancelers.filter((c) => c !== canceler);
  };
}

/** On Esc, the key handler calls this first. True if any drag was cancelled (then nothing else is done). */
export function cancelDrag(): boolean {
  for (const c of cancelers) if (c()) return true;
  return false;
}

// ---- A mouse button held (7-readings A-9: while held, only Esc, Space, Home and the PC keyboard's notes work) ----

/** A press that counts (watchPointer). */
let pressed = false;
/** Holds of the main button not ended or let go (holdPointer). */
const holds = new Set<object>();

/** Whether the main mouse button (or the first finger or pen) is held after a press that counts or for a drag (watchPointer, holdPointer). */
export function pointerHeld(): boolean {
  return pressed || holds.size > 0;
}

function released(): void {
  pressed = false;
  holds.clear();
}

/** The main button pressed (a drag that begins only once moved is held from a move with that button down). */
const primary = (e: PointerEvent) => e.isPrimary !== false && (e.type === "pointermove" ? (e.buttons & 1) !== 0 : e.button === 0);

/** A press in a text box keeps typing as the browser does it (selecting text with the button held, then typing over it). */
function counts(e: PointerEvent): boolean {
  if (!primary(e) || !(e.target instanceof Element) || e.target.closest(".app") === null) return false;
  const text = e.target.closest("input, textarea, select, [contenteditable]");
  return text === null || text.getAttribute("contenteditable") === "false";
}

/**
 * Follows the button for pointerHeld: set by a press inside `.app` that is not in a text box; cleared by the release, a move
 * with no button down, the window losing the focus, the page hidden, and the next press (so a release that was never seen
 * cannot keep the keys stopped). Returns a function that stops following.
 */
export function watchPointer(doc: Document): () => void {
  const win = doc.defaultView;
  const down = (e: PointerEvent) => (pressed = counts(e));
  const up = (e: PointerEvent) => {
    if (e.isPrimary !== false) released();
  };
  const move = (e: PointerEvent) => {
    if (e.buttons === 0 && e.isPrimary !== false) released();
  };
  const hidden = () => {
    if (doc.visibilityState === "hidden") released();
  };
  win?.addEventListener("pointerdown", down, true);
  win?.addEventListener("pointerup", up, true);
  win?.addEventListener("pointercancel", up, true);
  win?.addEventListener("pointermove", move, true);
  // Not in the capture phase: the focus leaving an element inside the page is a blur that does not bubble to here.
  win?.addEventListener("blur", released);
  doc.addEventListener("visibilitychange", hidden);
  return () => {
    win?.removeEventListener("pointerdown", down, true);
    win?.removeEventListener("pointerup", up, true);
    win?.removeEventListener("pointercancel", up, true);
    win?.removeEventListener("pointermove", move, true);
    win?.removeEventListener("blur", released);
    doc.removeEventListener("visibilitychange", hidden);
    released();
  };
}

// ---- Holding the pointer for a drag ----

export type HoldEnd = "up" | "gone";

/**
 * Holds the pointer of the press `e` for a drag on `el`. `move` gets every move of that pointer; `end` runs exactly once: on
 * the release (`"up"`), or `"gone"` on pointercancel, the window losing the focus, a new press of the same pointer (its release
 * was never seen), or when `el` has left the page (a part that is removed loses the capture, and its own listeners hear
 * nothing more). Listens on the window in the capture phase and never stops an event. Until it ends or is let go, a hold of
 * the main button makes pointerHeld() true. Returns a function that lets go without calling `end` (Esc, the part destroyed);
 * calling it after the end does nothing. `capture: false` holds a press without taking the capture (a press that still
 * ends as a click on what is under the pointer).
 */
export function holdPointer(
  el: Element,
  e: PointerEvent,
  on: { move?(e: PointerEvent): void; end(how: HoldEnd, e: PointerEvent | null): void },
  { capture = true }: { capture?: boolean } = {},
): () => void {
  const win = el.ownerDocument.defaultView;
  const id = e.pointerId;
  const token = {};
  if (primary(e)) holds.add(token);
  if (capture) el.setPointerCapture?.(id);
  let done = false;
  const letGo = () => {
    if (done) return;
    done = true;
    holds.delete(token);
    win?.removeEventListener("pointermove", onMove, true);
    win?.removeEventListener("pointerup", onUp, true);
    win?.removeEventListener("pointercancel", onCancel, true);
    win?.removeEventListener("pointerdown", onCancel, true);
    win?.removeEventListener("lostpointercapture", onLost, true);
    win?.removeEventListener("blur", onBlur);
    if (el.hasPointerCapture?.(id)) el.releasePointerCapture(id);
  };
  const finish = (how: HoldEnd, ev: PointerEvent | null) => {
    if (done) return;
    letGo();
    on.end(how, ev);
  };
  const mine = (ev: PointerEvent) => ev.pointerId === id;
  function onMove(ev: PointerEvent): void {
    if (!mine(ev)) return;
    if (!el.isConnected) finish("gone", ev);
    else on.move?.(ev);
  }
  function onUp(ev: PointerEvent): void {
    if (mine(ev)) finish(el.isConnected ? "up" : "gone", ev);
  }
  function onCancel(ev: PointerEvent): void {
    if (mine(ev)) finish("gone", ev);
  }
  function onLost(ev: PointerEvent): void {
    if (mine(ev) && !el.isConnected) finish("gone", ev);
  }
  function onBlur(): void {
    finish("gone", null);
  }
  win?.addEventListener("pointermove", onMove, true);
  win?.addEventListener("pointerup", onUp, true);
  win?.addEventListener("pointercancel", onCancel, true);
  win?.addEventListener("pointerdown", onCancel, true);
  win?.addEventListener("lostpointercapture", onLost, true);
  win?.addEventListener("blur", onBlur);
  return letGo;
}
