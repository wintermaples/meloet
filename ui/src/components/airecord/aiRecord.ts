// Round 14 N7: the lines of 「AI の手伝いの記録」 (no mock; the proposal card). Does not know the DOM.

import type { AiCounts, AiRecordView, AiValueGroup, AppState, Command } from "../../bridge";
import { LIST_COMMA, t, type TextKey } from "../../text";

export function total(c: AiCounts): number {
  return c.person + c.ai + c.aiEdited + c.personAiEdited;
}

/**
 * The share the person made alone, in whole percent; null when there is nothing. Never 100 while the AI link had a hand in something,
 * and never 0 while the person made something alone.
 */
export function ownPercent(c: AiCounts): number | null {
  const all = total(c);
  if (all === 0) return null;
  if (c.person === all) return 100;
  if (c.person === 0) return 0;
  return Math.min(99, Math.max(1, Math.round((c.person * 100) / all)));
}

type Counted = "notes" | "clips" | "lyrics";

const HEAD: Record<Counted, TextKey> = { notes: "aiRecord.notes", clips: "aiRecord.clips", lyrics: "aiRecord.lyrics" };
const NONE: Record<Counted, TextKey> = { notes: "aiRecord.notesNone", clips: "aiRecord.clipsNone", lyrics: "aiRecord.lyricsNone" };
/** Written by the AI link; then changed by the person; made by the person and changed by the AI link. Clips are put in, not written. */
const PARTS: Record<Counted, readonly [TextKey, TextKey, TextKey]> = {
  notes: ["aiRecord.ai", "aiRecord.aiEdited", "aiRecord.personAiEdited"],
  lyrics: ["aiRecord.ai", "aiRecord.aiEdited", "aiRecord.personAiEdited"],
  clips: ["aiRecord.clipAi", "aiRecord.clipAiEdited", "aiRecord.clipPersonAiEdited"],
};

/** 「ノート 96 個：自分 60、AI が書いた 24、AI が書いて自分が直した 12」; 「ノート 412 個：ぜんぶ自分」; 「ノートはありません」. */
export function countsLine(c: AiCounts, what: Counted): string {
  const all = total(c);
  if (all === 0) return t(NONE[what]);
  if (c.person === all) return t(HEAD[what], { count: all, who: t("aiRecord.allMine") });
  const parts: string[] = [];
  if (c.person > 0) parts.push(t("aiRecord.mine", { count: c.person }));
  [c.ai, c.aiEdited, c.personAiEdited].forEach((count, i) => {
    if (count > 0) parts.push(t(PARTS[what][i]!, { count }));
  });
  return t(HEAD[what], { count: all, who: parts.join(LIST_COMMA) });
}

function valueName(g: AiValueGroup): string {
  return g.kind.kind === "effect" ? t(`effect.${g.kind.effect}`) : t(`aiRecord.value.${g.kind.kind}`);
}

/** 「AI が決めた値 6 個（EQ 4 バンド 3、コンプレッサー 2、センド 1）」; null when the AI link set none. A value the person changed afterwards counts too. */
export function valuesLine(groups: readonly AiValueGroup[]): string | null {
  const count = groups.reduce((sum, g) => sum + g.ai + g.aiEdited, 0);
  if (count === 0) return null;
  const what = groups.map((g) => t("aiRecord.valueOf", { name: valueName(g), count: g.ai + g.aiEdited })).join(LIST_COMMA);
  return t("aiRecord.values", { count, what });
}

/** The lines under 「ミキサーと設定」: the values, those the person changed, the effects and the automation lanes. */
export function settingsLines(r: AiRecordView): string[] {
  const lines = [valuesLine(r.values) ?? t("aiRecord.valuesNone")];
  const edited = r.values.reduce((sum, g) => sum + g.aiEdited, 0);
  if (edited > 0) lines.push(t("aiRecord.valuesEdited", { count: edited }));
  const withAi = (c: AiCounts) => c.ai + c.aiEdited + c.personAiEdited;
  if (withAi(r.effects) > 0) lines.push(t("aiRecord.effects", { count: withAi(r.effects) }));
  if (withAi(r.lanes) > 0) lines.push(t("aiRecord.lanes", { count: withAi(r.lanes) }));
  return lines;
}

/** Esc: the box closes. false when it is not open (the next turn of Esc). */
export function aiRecordBack(state: AppState, send: (command: Command) => void): boolean {
  if (!state.aiHelp.record) return false;
  send({ type: "closeAiRecord" });
  return true;
}
