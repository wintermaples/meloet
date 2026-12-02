// 「お手本」 and 「歌い直しリスト」 (round 14 R9): the words of the box and of the guide's list. Pure functions; Rust measures
// everything (`WorkspaceView.retake`, `WorkspaceView.singGuide`).

import type { GuideChoice, RetakeRow, RetakeView, SingGuideView, TrackView } from "../../bridge";
import { STATUS_JOIN, t } from "../../text";
import { noteName } from "../meterFormat";
import { trackDrums } from "../pianoroll/drums";

const label = (track: TrackView) => t("track.label", { number: track.number, name: track.name });

/** 「歌い直しリスト ・ 2 歌」. */
export function retakeTitle(view: RetakeView, tracks: readonly TrackView[]): string {
  const track = tracks.find((tr) => tr.id === view.track);
  return t("retake.title", { track: track ? label(track) : "" });
}

/** The line under the title: how far the list is, and how many lines have something. */
export function retakeSummary(view: RetakeView): string {
  switch (view.state) {
    case "listening":
      return t("retake.listening");
    case "noLyrics":
      return t("retake.noLyrics");
    case "nothingSung":
      return t("retake.nothingSung");
    case "ready":
      return view.rows.length > 0 ? t("retake.summary", { count: view.rows.length }) : t("retake.allGood", { count: view.sung });
  }
}

/** What was found in a line, worst first: 「E4 が 40 セント低い（ほか 2 か所） ・ 入りが 60 ms おそい ・ 音が割れた（1 か所）」. */
export function rowProblems(row: Pick<RetakeRow, "off" | "offMore" | "late" | "lateMore" | "clipped">): string[] {
  const out: string[] = [];
  const more = (count: number) => (count > 0 ? t("retake.more", { count }) : "");
  if (row.off) {
    const cents = Math.abs(row.off.cents);
    const key = row.off.cents < 0 ? "retake.offLow" : "retake.offHigh";
    out.push(t(key, { note: noteName(row.off.key), cents }) + more(row.offMore));
  }
  if (row.late) out.push(t("retake.late", { ms: row.late.ms }) + more(row.lateMore));
  if (row.clipped > 0) out.push(t("retake.clipped", { count: row.clipped }));
  return out;
}

export function rowText(row: RetakeRow): string {
  return rowProblems(row).join(STATUS_JOIN);
}

/** The keys tracks that can be the guide: not drums. */
export function guideTracks(tracks: readonly TrackView[]): TrackView[] {
  return tracks.filter((tr) => tr.kind.kind === "keys" && !trackDrums(tr));
}

/** A row of the guide's list; `value` names the choice. */
export interface GuideRow {
  value: string;
  label: string;
  choice: GuideChoice;
}

export function guideValue(choice: GuideChoice): string {
  return choice.kind === "track" ? `track:${choice.track}` : choice.kind;
}

/** 「自動（1 ピアノ）」, 「なし」, then the keys tracks. */
export function guideRows(guide: SingGuideView, tracks: readonly TrackView[]): GuideRow[] {
  const picked = guide.choice.kind === "auto" ? tracks.find((tr) => tr.id === guide.track) : undefined;
  return [
    { value: "auto", label: picked ? t("retake.guideAutoWith", { track: label(picked) }) : t("retake.guideAuto"), choice: { kind: "auto" } },
    { value: "off", label: t("retake.guideOff"), choice: { kind: "off" } },
    ...guideTracks(tracks).map((tr) => ({ value: `track:${tr.id}`, label: label(tr), choice: { kind: "track", track: tr.id } as GuideChoice })),
  ];
}

/** What the button of the guide's list says. */
export function guideLabel(guide: SingGuideView, tracks: readonly TrackView[]): string {
  const rows = guideRows(guide, tracks);
  return rows.find((r) => r.value === guideValue(guide.choice))?.label ?? t("retake.guideOff");
}
