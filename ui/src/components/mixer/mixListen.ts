// Round 14 M10, hearing a mix in place of the song's: what the box (MixListenBox.svelte) and the history band say and send. Rust
// keeps the whole state (`WorkspaceView.mixListen`); listening is never a step, 「この時のミックスにする」 is one.

import type { Command, HistoryRow, MixFrom, MixListenView, SongView } from "../../bridge";
import { t, type TextKey } from "../../text";

/** The same mix: the same history row (index and step) or the same snapshot. */
export function sameMix(a: MixFrom, b: MixFrom): boolean {
  if (a.kind === "step" && b.kind === "step") return a.index === b.index && a.step === b.step;
  if (a.kind === "snapshot" && b.kind === "snapshot") return a.name === b.name;
  return false;
}

/** 「ミックスだけこの時にして聞く」 of history row `index`: null for a row that has not arrived yet. */
export function listenStepCommand(index: number, row: HistoryRow | null | undefined): Command | null {
  return row ? { type: "listenMix", from: { kind: "step", index, step: row.step } } : null;
}

/** The mix of this history row is the one being heard. */
export function heardHere(listen: MixListenView | null, index: number, row: HistoryRow | null | undefined): boolean {
  return listen !== null && row != null && sameMix(listen.from, { kind: "step", index, step: row.step });
}

export function mixListenTitle(listen: MixListenView): string {
  const from = listen.from;
  return from.kind === "step" ? t("mixListen.titleStep", { index: from.index }) : t("mixListen.titleSnapshot", { name: from.name });
}

/** The note lines that apply, in order. */
export function mixListenNotes(listen: MixListenView): string[] {
  const notes: string[] = [];
  if (listen.strips === 0) notes.push(t("mixListen.same"));
  if (listen.passed > 0) notes.push(t("mixListen.passed", { count: listen.passed }));
  if (listen.lost > 0) notes.push(t("mixListen.lost", { count: listen.lost }));
  return notes;
}

export interface MixListenButton {
  label: TextKey;
  test: string;
  command: Command;
  usable: boolean;
}

/** 「この時のミックスにする」, 「選んだトラックだけ」 (the selected track's strip), 「やめる」. */
export function mixListenButtons(listen: MixListenView, song: Pick<SongView, "playTarget">): MixListenButton[] {
  const differs = listen.strips > 0;
  const track = song.playTarget;
  return [
    { label: "mixListen.apply", test: "mix-listen-apply", command: { type: "applyMix", from: listen.from, strip: null }, usable: differs },
    {
      label: "mixListen.applyTrack",
      test: "mix-listen-apply-track",
      command: { type: "applyMix", from: listen.from, strip: track === null ? null : { kind: "track", id: track } },
      usable: differs && track !== null,
    },
    { label: "mixListen.end", test: "mix-listen-end", command: { type: "endListenMix" }, usable: true },
  ];
}
