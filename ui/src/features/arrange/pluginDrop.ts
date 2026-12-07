// Where a MIDI file a plugin dragged out of its window was let go of over meloet (event pluginDrop; docs/architecture.md 20-17).
// A plugin under Wine cannot say where over meloet's window the button went up. Right after it the window gets the pointer
// back, and the page gets pointer events there: the place is that of one at most RECENT_MS before the event, else of the
// next one within WAIT_MS. With none, the file was let go of elsewhere, and nothing is sent.
// Page CSS px. The arrange part (DropFrame) registers how a place becomes a track and a tick.

import type { Event } from "../../bridge";
import { onEvent, send } from "../../state/app.svelte";

/** A pointer event this much older than the event still says the place (ms). */
export const RECENT_MS = 400;
/** How long the event waits for a pointer event (ms). */
export const WAIT_MS = 1500;

/** Where the notes go: a keys track (null: new tracks) and the head of a bar. */
export interface NotesPlace {
  track: number | null;
  tick: number;
}

type Resolver = (pageX: number, pageY: number) => NotesPlace | null;
let resolver: Resolver | null = null;

/** The arrange part registers page place → where the notes go (null outside its clip area). Call the returned function to remove it. */
export function setNotesResolver(next: Resolver): () => void {
  resolver = next;
  return () => {
    if (resolver === next) resolver = null;
  };
}

/** Where notes let go of at this page place go: outside the arrange's clip area, on new tracks from bar 1. */
export function notesPlaceAt(pageX: number, pageY: number): NotesPlace {
  return resolver?.(pageX, pageY) ?? { track: null, tick: 0 };
}

// Written on every pointer move, so kept in one object.
const last = { x: 0, y: 0, at: 0, seen: false };
let waiting: { drop: number; timer: ReturnType<typeof setTimeout> } | null = null;

function answer(drop: number, x: number, y: number): void {
  const place = notesPlaceAt(x, y);
  void send({ type: "placePluginDrop", drop, track: place.track, tick: place.tick });
}

function stopWaiting(): void {
  if (waiting) clearTimeout(waiting.timer);
  waiting = null;
}

/** A pointer event over the page at (x, y), at `now` (ms): the place of the drop that waits for one. */
export function heardPointer(x: number, y: number, now: number): void {
  last.x = x;
  last.y = y;
  last.at = now;
  last.seen = true;
  if (!waiting) return;
  const { drop } = waiting;
  stopWaiting();
  answer(drop, x, y);
}

/** The pointer left the page: where it was does not count any more. */
export function pointerLeft(): void {
  last.seen = false;
}

/** The event `pluginDrop`, at `now` (ms). A drop told after it takes the place of one that waits. */
export function heardPluginDrop(e: Event, now: number): void {
  if (e.type !== "pluginDrop") return;
  stopWaiting();
  if (last.seen && now - last.at <= RECENT_MS) {
    answer(e.drop, last.x, last.y);
    return;
  }
  waiting = { drop: e.drop, timer: setTimeout(() => (waiting = null), WAIT_MS) };
}

/** Listens to the pointer over the page of `win`. Returns the function that stops. */
export function watchPointer(win: Window): () => void {
  // A place outside the page is no place over it: the pointer left.
  const moved = (e: MouseEvent) => {
    const inside = e.clientX >= 0 && e.clientY >= 0 && e.clientX < win.innerWidth && e.clientY < win.innerHeight;
    if (inside) heardPointer(e.clientX, e.clientY, performance.now());
    else pointerLeft();
  };
  const out = (e: MouseEvent) => {
    if (e.relatedTarget === null) pointerLeft();
  };
  const how = { capture: true, passive: true };
  const kinds = ["pointermove", "pointerover", "mousemove", "mouseover"] as const;
  for (const kind of kinds) win.addEventListener(kind, moved, how);
  win.addEventListener("mouseout", out, how);
  return () => {
    for (const kind of kinds) win.removeEventListener(kind, moved, how);
    win.removeEventListener("mouseout", out, how);
  };
}

onEvent((e) => heardPluginDrop(e, performance.now()));
if (typeof window !== "undefined") watchPointer(window);
