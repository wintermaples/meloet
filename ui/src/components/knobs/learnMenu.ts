// 「鍵盤のつまみで動かす」 (round 13 P5, spec 3 "Rules added in round 13"): the row of the right-click menu of a fader, a pan,
// a send knob, a parameter row and the master's fader. The parts had no menu before, so the menu is this row alone.
// Choosing it sends LearnKnob; the status line then asks for a knob, and Esc sends CancelKnobLearn (knobEsc).

import type { AppState, Command, InsertRef, KnobTarget, PluginSlotRef } from "../../bridge";
import { returnOf } from "../../bridge/sends";
import { current, send } from "../../state/app.svelte";
import { openContextMenu, type MenuEntry } from "../menu/contextMenu.svelte";

const busy = (app: AppState) => app.transport.state === "recording" || app.transport.state === "countIn";

/** The row: not while counting in or recording, as every change of the song. */
export function learnRow(app: AppState, target: KnobTarget, post: (command: Command) => void): MenuEntry {
  return { kind: "row", label: "knob.learn", usable: !busy(app), run: () => post({ type: "learnKnob", target }) };
}

/** The right-click of a part that moves `target`. `null`: the part moves nothing a knob can (a slot that is gone). */
export function openLearnMenu(e: MouseEvent, target: KnobTarget | null): void {
  e.preventDefault();
  const app = current.state;
  if (!app || !target) return;
  openContextMenu(e.clientX, e.clientY, [learnRow(app, target, send)]);
}

/** A parameter of what sits in the slot `insert`, which the knob names by the insert's id. `null` for an empty slot. */
export function insertKnob(app: AppState, insert: InsertRef, param: number): KnobTarget | null {
  const strip = insert.strip;
  const slots =
    strip.kind === "track"
      ? app.song.tracks.find((tr) => tr.id === strip.id)?.slots
      : strip.kind === "return"
        ? returnOf(app.song, strip.bus)?.slots
        : app.song.master.slots;
  const view = slots?.[insert.slot];
  return view ? { kind: "insert", strip, insert: view.id, param } : null;
}

/** A parameter of a plugin: the instrument of a track, or in an insert slot. */
export function pluginKnob(app: AppState, slot: PluginSlotRef, param: number): KnobTarget | null {
  return slot.kind === "instrument" ? { kind: "instrument", track: slot.track, param } : insertKnob(app, slot.insert, param);
}

/** Esc while a knob is awaited: nothing is tied. True when it took the key. */
export function knobEsc(app: AppState | null, post: (command: Command) => void): boolean {
  if (!app?.keyboards.knobLearning) return false;
  post({ type: "cancelKnobLearn" });
  return true;
}
