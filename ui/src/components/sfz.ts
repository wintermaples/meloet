// SFZ files (round 14 X6): the wording of the status line and of the shelf rows. Pure functions that do not know the DOM.

import type { SfzProblem, SfzView, StatusMessage } from "../bridge";
import { LIST_COMMA, STATUS_JOIN, t, type TextKey } from "../text";

const MB = 1_000_000;
/** Names shown before 「ほか N」 in the text on hover. */
const NAMES_SHOWN = 6;

type Said = { key: TextKey; values: Record<string, string | number> };

/** Why an SFZ file was not added (`added`) or does not sound. */
export function sfzProblem(file: string, problem: SfzProblem, added: boolean): Said {
  switch (problem.kind) {
    case "notSfz":
      return { key: added ? "sfz.notSfz" : "sfz.unplayable", values: { file } };
    case "noSamples":
      return { key: added ? "sfz.noSamples" : "sfz.unplayable", values: { file } };
    case "tooBig":
      return { key: added ? "sfz.tooBig" : "sfz.unplayableTooBig", values: { file, mb: problem.maxMb } };
    case "diskFull":
      return { key: "sfz.diskFull", values: { file, mb: Math.max(1, Math.round(problem.neededBytes / MB)) } };
  }
}

/** The status line of the SFZ messages; null for the others. */
export function sfzSaid(m: StatusMessage): Said | null {
  switch (m.id) {
    case "sfzAdded":
      return m.skipped > 0
        ? { key: "sfz.addedSkipped", values: { file: m.file, regions: m.regions, skipped: m.skipped } }
        : { key: "sfz.added", values: { file: m.file, regions: m.regions } };
    case "sfzNotAdded":
      return sfzProblem(m.file, m.problem, true);
    case "sfzUnplayable":
      return sfzProblem(m.file, m.problem, false);
    case "sfzMissing":
      return { key: "sfz.missing", values: { file: m.file, count: m.tracks } };
    case "sfzDragging":
      return { key: "sfz.dragging", values: {} };
    default:
      return null;
  }
}

/** The text on hover over 「読めない書き方 3」 of a shelf row, and the line of the parameters panel; null when nothing was skipped. */
export function sfzSkippedTip(view: SfzView): string | null {
  if (view.skippedKinds === 0) return null;
  const shown = view.skipped.slice(0, NAMES_SHOWN).join(LIST_COMMA);
  const more = view.skippedKinds - Math.min(view.skipped.length, NAMES_SHOWN);
  const names = more > 0 ? t("sfz.skippedMore", { names: shown, count: more }) : shown;
  return t("sfz.skippedTip", { names });
}

/** What the right of a shelf row of an SFZ file says: 「キット」, 「読めない書き方 3」, both, or nothing. */
export function sfzRowNote(view: SfzView): string | null {
  const parts = [view.kit ? t("shelf.sfzKit") : null, view.skippedKinds > 0 ? t("shelf.sfzSkipped", { count: view.skippedKinds }) : null];
  const shown = parts.filter((p): p is string => p !== null);
  return shown.length > 0 ? shown.join(STATUS_JOIN) : null;
}

/** The text on hover over the row: what was not read, and the regions left out. */
export function sfzRowTip(view: SfzView): string | null {
  const parts = [sfzSkippedTip(view), view.leftOut > 0 ? t("sfz.leftOutTip", { count: view.leftOut }) : null];
  const shown = parts.filter((p): p is string => p !== null);
  return shown.length > 0 ? shown.join("\n") : null;
}
