// Which dialog has the keys. While one is open, the parts behind it (the output chooser, the shelf, the history band) do not take keys,
// and plain Enter and Esc go to that dialog (keydown.ts).
import type { AppState, Command, LatencyMeasure } from "../bridge";
import { about } from "../state/about.svelte";
import { exportedOpen } from "../features/export/exported";
import { keyList } from "../features/help/keyList.svelte";
import { isTyping } from "./chords";

/**
 * Every dialog, in the order they take the keys: the screen's own dialogs first, then the order core's Back closes them
 * (the question about removing an added file and the MIDI file's tempo right after the scan's list). The screen paints
 * the open ones in the opposite order, so the one that has the keys is on top.
 */
export const DIALOGS = ["about", "keyList", "aiRecord", "scanStopped", "unadd", "midiAsk", "song", "export", "exported", "latency", "settings"] as const;

export type FrontDialog = (typeof DIALOGS)[number];

const IS_OPEN: Readonly<Record<FrontDialog, (state: AppState) => boolean>> = {
  about: () => about.open,
  keyList: () => keyList.open,
  aiRecord: (s) => s.aiHelp.record !== null,
  scanStopped: (s) => s.plugins.stoppedOpen,
  unadd: (s) => s.shelf.unadd.ask !== null,
  midiAsk: (s) => s.workspace.midiAsk !== null,
  song: (s) => s.workspace.songDialog !== null,
  export: (s) => s.export.dialog !== null,
  exported: (s) => exportedOpen(s) !== null,
  latency: (s) => s.workspace.latencyDialog !== null,
  settings: (s) => s.workspace.settings !== null,
};

/** The open dialogs, the one that has the keys first. */
export function openDialogs(state: AppState): FrontDialog[] {
  return DIALOGS.filter((d) => IS_OPEN[d](state));
}

/** The dialog that has the keys; null when none is open. A row that opens a dialog is usable only while this is null. */
export function dialogInFront(state: AppState): FrontDialog | null {
  return DIALOGS.find((d) => IS_OPEN[d](state)) ?? null;
}

/**
 * The box of a dialog's place (App.svelte). A dialog that comes in front takes the keys at once: a box being typed in
 * outside it loses the focus and ends as it does on blur, so the first Esc or Enter belongs to the dialog.
 */
export function takesKeys(node: HTMLElement, front: boolean): { update: (front: boolean) => void } {
  const take = (front: boolean) => {
    const doc = node.ownerDocument;
    const el = doc.activeElement;
    if (front && el instanceof HTMLElement && !node.contains(el) && isTyping(doc)) el.blur();
  };
  take(front);
  return { update: take };
}

/** 「やめる」 of the latency dialog (Esc): while measuring, stops measuring; otherwise closes the dialog. */
export function latencyCancel(measure: LatencyMeasure | null): Command {
  return measure?.state === "measuring" ? { type: "stopLatencyMeasure" } : { type: "closeLatencyMeasure" };
}
