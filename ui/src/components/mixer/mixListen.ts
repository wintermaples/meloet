// Round 14 M10, hearing a mix in place of the song's: what the box (MixListenBox.svelte) and the history band say and send. Rust
// keeps the whole state (`WorkspaceView.mixListen`); listening is never a step, 「この時のミックスにする」 is one.

import type { Command, HistoryRow, MixFrom, MixLevelView, MixListenView, MixMatchOver, SectionBoxView, SongView, TickSpan } from "../../bridge";
import { MIX_MATCH_HERE_BARS } from "../../bridge/mixSnapshots";
import { t, type TextKey } from "../../text";
import { barBeatTick, type Bars } from "../time";
import { compareAmount } from "./compare";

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

// The loudness of the two whole mixes matched (user:2026-12-01): measured by Rust over 「範囲」, the louder brought down while heard.

/** Below this the two count as equally loud (the number is to 0.1 dB), as in 「聞きくらべ」. */
const SAME_DB = 0.05;

/** The same stretch. */
export function sameOver(a: MixMatchOver, b: MixMatchOver): boolean {
  if (a.kind === "section" && b.kind === "section") return a.marker === b.marker;
  return a.kind === b.kind;
}

/** The text of the button of 「範囲」: what Rust measures over, with its bar lines. */
export function mixRangeText(level: MixLevelView, boxes: readonly SectionBoxView[]): string {
  const bars = level.bars;
  const over = level.over;
  switch (over.kind) {
    case "loop":
      return bars ? t("export.rangeLoop", { from: bars.from, to: bars.to }) : t("transport.loop");
    case "here":
      return bars
        ? t("mixListen.rangeHereAt", { bars: MIX_MATCH_HERE_BARS, from: bars.from, to: bars.to })
        : t("mixListen.rangeHere", { bars: MIX_MATCH_HERE_BARS });
    case "section": {
      const name = boxes.find((b) => b.marker === over.marker)?.name ?? t("arrange.sections");
      return bars ? t("mixListen.rangeSection", { name, from: bars.from, to: bars.to }) : name;
    }
    case "song":
      return t("export.rangeSong");
  }
}

export interface MixRangeRow {
  value: MixMatchOver;
  label: string;
  usable: boolean;
  checked: boolean;
}

/** The list of 「範囲」: the loop (off without a loop range), 8 bars from the play position, each box of the section lane, the whole song. */
export function mixRangeRows(level: MixLevelView, loop: TickSpan | null, boxes: readonly SectionBoxView[], bars: Bars): MixRangeRow[] {
  const line = (tick: number) => barBeatTick(tick, bars).bar;
  const row = (value: MixMatchOver, label: string, usable = true): MixRangeRow => ({ value, label, usable, checked: sameOver(value, level.over) });
  return [
    row({ kind: "loop" }, loop ? t("export.rangeLoop", { from: line(loop.start), to: line(loop.end) }) : t("transport.loop"), loop !== null),
    row({ kind: "here" }, t("mixListen.rangeHere", { bars: MIX_MATCH_HERE_BARS })),
    ...boxes.map((b) => row({ kind: "section", marker: b.marker }, t("mixListen.rangeSection", { name: b.name, from: line(b.from), to: line(b.to) }))),
    row({ kind: "song" }, t("export.rangeSong")),
  ];
}

/** The line of the result: 「この時のミックスだと」 「+1.8 dB」 「大きくなっていました」, or one sentence; null while the mix is the song's. */
export type MixLevelLine = { kind: "differs"; before: string; amount: string; after: string } | { kind: "text"; text: string };

export function mixLevelLine(listen: MixListenView): MixLevelLine | null {
  if (listen.strips === 0) return null;
  const { louderDb: db, state } = listen.level;
  if (db !== null) {
    if (Math.abs(db) < SAME_DB) return { kind: "text", text: t("mixListen.levelSame") };
    return { kind: "differs", before: t("mixListen.ifThen"), amount: compareAmount(db), after: t(db > 0 ? "compare.louder" : "compare.quieter") };
  }
  switch (state.kind) {
    case "measuring":
      return { kind: "text", text: t("mixListen.measuring", { percent: state.percent }) };
    case "silent":
      return { kind: "text", text: t("mixListen.silent") };
    case "failed":
      return { kind: "text", text: t("mixListen.failed") };
    case "idle":
      return { kind: "text", text: t("mixListen.noRange") };
    case "measured":
      return null;
  }
}

/** The thin line under a number: measuring again after a change, else M11's note. */
export function mixLevelNote(listen: MixListenView): TextKey | null {
  if (listen.strips === 0 || listen.level.louderDb === null) return null;
  return listen.level.state.kind === "measuring" ? "compare.measuringAgain" : "compare.note";
}
