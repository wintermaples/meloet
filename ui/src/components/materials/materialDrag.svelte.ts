// Round 14 X3: a material of the shelf held and moved over the arrange. Only the screen moves while it is held: the arrange shows the
// gray.7 frame where it would go (arrange/DropFrame.svelte); letting go over the clip area sends one PlaceMaterial, letting go
// elsewhere or Esc (the front of the Esc order, `onDragCancel`) puts nothing.

import type { Command } from "../../bridge";
import { dropPlaceAt, overDropArea } from "../arrange/fileDrag.svelte";
import { onDragCancel } from "../pianoroll/view.svelte";

/** How far the pointer moves (CSS px) before a press on a row becomes a drag. */
const DRAG_START_PX = 4;

export const materialDrag = $state({
  /** `MaterialView::id` of what is held; null when nothing is. */
  material: null as number | null,
  name: "",
  /** How long it is in quarter notes (its own tempo, or its length at the song's); null when not known. */
  quarters: null as number | null,
  /** The pointer, once it moved far enough. */
  at: null as { x: number; y: number } | null,
});

let stop: (() => void) | null = null;

function end(): void {
  stop?.();
  stop = null;
  materialDrag.material = null;
  materialDrag.at = null;
}

onDragCancel(() => {
  if (materialDrag.at === null) return false;
  end();
  return true;
});

/** The intent of letting go at this page place: over the clip area, the track and the beat under the pointer. */
export function materialDropCommand(material: number, x: number, y: number): Command | null {
  if (!overDropArea(x, y)) return null;
  const place = dropPlaceAt(x, y, "inRow");
  return place ? { type: "placeMaterial", material, at: { track: place.track, tick: place.tick } } : null;
}

/** A press on a row: it becomes a drag once the pointer moves; `send` gets the intent of letting go. */
export function holdMaterial(e: PointerEvent, material: number, name: string, quarters: number | null, send: (c: Command) => void): void {
  if (e.button !== 0) return;
  end();
  const from = { x: e.clientX, y: e.clientY };
  materialDrag.material = material;
  materialDrag.name = name;
  materialDrag.quarters = quarters;
  const move = (m: PointerEvent) => {
    if (materialDrag.at === null && Math.hypot(m.clientX - from.x, m.clientY - from.y) < DRAG_START_PX) return;
    materialDrag.at = { x: m.clientX, y: m.clientY };
  };
  const up = (u: PointerEvent) => {
    const dragged = materialDrag.at !== null;
    end();
    if (!dragged) return;
    const command = materialDropCommand(material, u.clientX, u.clientY);
    if (command) send(command);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", end);
  stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", end);
  };
}
