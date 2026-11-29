// Sends and buses in the mixer (round 14 M1): the letter of a send and its return, the list of 「出し先」 of a strip, and the list of a return's heading.

import type { AppState, Command, OutputRef, SendBus, SongView } from "../../bridge";
import { MAX_RETURNS } from "../../bridge/types";
import { t } from "../../text";
import type { MenuEntry } from "../menu/contextMenu.svelte";

/** 「A」 to 「H」: A and B as the mock writes them, the others by their letter. */
export function busLetter(bus: SendBus): string {
  return bus === "a" ? t("mixer.sendA") : bus === "b" ? t("mixer.sendB") : bus.toUpperCase();
}

const busy = (app: AppState) => app.transport.state === "recording" || app.transport.state === "countIn";

/** The name of where a strip goes: 「マスター」, or the folder's name. */
export function outputName(song: Pick<SongView, "folders">, to: OutputRef): string {
  return to.kind === "master" ? t("mixer.master") : (song.folders.find((f) => f.id === to.id)?.name ?? "");
}

export const sameOutput = (a: OutputRef, b: OutputRef): boolean => (a.kind === "master" ? b.kind === "master" : b.kind === "folder" && a.id === b.id);

/**
 * The rows of 「出し先」: the master, then every folder's bus; the one the strip goes to is marked. `blocked`: the folders a bus
 * cannot go to (it would get its own sound back). Not while counting in or recording.
 */
export function outputRows(app: AppState, now: OutputRef, blocked: readonly number[], command: (to: OutputRef) => Command, post: (command: Command) => void): MenuEntry[] {
  const row = (to: OutputRef, stopped: boolean): MenuEntry => ({
    kind: "row",
    label: "mixer.master",
    text: outputName(app.song, to),
    usable: !busy(app) && !stopped,
    hint: stopped ? t("mixer.outLoop") : undefined,
    checked: sameOutput(now, to),
    run: () => post(command(to)),
  });
  return [row({ kind: "master" }, false), ...app.song.folders.map((f) => row({ kind: "folder", id: f.id }, blocked.includes(f.id)))];
}

/** The rows of a return's heading: 「リターンを足す」 and 「このリターンを消す」 (A and B stay). */
export function returnRows(app: AppState, bus: SendBus, post: (command: Command) => void): MenuEntry[] {
  const full = app.song.returns.length >= MAX_RETURNS;
  const stays = bus === "a" || bus === "b";
  return [
    { kind: "row", label: "mixer.addReturn", usable: !busy(app) && !full, hint: full ? t("mixer.returnsFull", { max: MAX_RETURNS }) : undefined, run: () => post({ type: "addReturn" }) },
    { kind: "row", label: "mixer.removeReturn", usable: !busy(app) && !stays, hint: stays ? t("mixer.returnStays") : undefined, run: () => post({ type: "removeReturn", bus }) },
  ];
}

/** The rows of a send: where it is taken, after the fader or before it. */
export function sendRows(track: number, bus: SendBus, pre: boolean, post: (command: Command) => void): MenuEntry[] {
  const row = (label: "mixer.sendPre" | "mixer.sendPost", on: boolean): MenuEntry => ({
    kind: "row",
    label,
    usable: true,
    checked: pre === on,
    run: () => post({ type: "setSendPre", track, bus, pre: on }),
  });
  return [row("mixer.sendPost", false), row("mixer.sendPre", true)];
}
