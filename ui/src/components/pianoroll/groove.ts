// Round 14 E1: 「型」 of the quantize panel (spec 3, round 14 E1). Rust says what there is to choose from and what is chosen
// (`PianoRollView.grooves`); this turns it into the rows of the list and says which rows of the panel a choice leaves usable.

import type { Command, GrooveChoice, GroovesView } from "../../bridge";
import { t, type TextKey } from "../../text";

/** A row of the list as one string, so the list can compare it: "grid", "builtin:<id>", "stored:<id>", "parent". */
export type GrooveValue = string;

export interface GrooveRow {
  value: GrooveValue;
  label: string;
  usable?: boolean;
}
export interface GrooveHeading {
  heading: string;
}

export function grooveValue(choice: GrooveChoice): GrooveValue {
  switch (choice.kind) {
    case "grid":
      return "grid";
    case "builtin":
      return `builtin:${choice.id}`;
    case "stored":
      return `stored:${choice.id}`;
    case "parent":
      return "parent";
  }
}

export function grooveChoice(value: GrooveValue): GrooveChoice {
  if (value.startsWith("builtin:")) return { kind: "builtin", id: value.slice("builtin:".length) };
  if (value.startsWith("stored:")) return { kind: "stored", id: Number(value.slice("stored:".length)) };
  return value === "parent" ? { kind: "parent" } : { kind: "grid" };
}

const BUILTIN_NAMES: Readonly<Record<string, TextKey>> = {
  swing16Light: "groove.builtin.swing16Light",
  swing16: "groove.builtin.swing16",
  swing16Heavy: "groove.builtin.swing16Heavy",
  swing8: "groove.builtin.swing8",
  laidBack: "groove.builtin.laidBack",
  pushed: "groove.builtin.pushed",
};

/** The name of a built-in groove; its id for one this screen has no name for. */
function builtinName(id: string): string {
  const key = BUILTIN_NAMES[id];
  return key ? t(key) : id;
}

/** 「なし」, the built-in grooves, the kept ones under their heading, and 「ノリの親」 (usable once a track has the mark). */
export function grooveRows(grooves: GroovesView): (GrooveRow | GrooveHeading)[] {
  return [
    { value: "grid", label: t("groove.none") },
    ...grooves.builtin.map((id) => ({ value: `builtin:${id}`, label: builtinName(id) })),
    ...(grooves.stored.length > 0 ? [{ heading: t("groove.stored") }] : []),
    ...grooves.stored.map((g) => ({ value: `stored:${g.id}`, label: g.name })),
    { value: "parent", label: t("groove.parent"), usable: grooves.parent !== null },
  ];
}

/** What the row 「型」 shows. */
export function grooveLabel(grooves: GroovesView): string {
  const c = grooves.choice;
  switch (c.kind) {
    case "grid":
      return t("groove.none");
    case "builtin":
      return builtinName(c.id);
    case "stored":
      return grooves.stored.find((g) => g.id === c.id)?.name ?? t("groove.none");
    case "parent":
      return t("groove.parent");
  }
}

/**
 * Which rows a choice leaves usable. A built-in or a kept groove has its own cells: the swing is not used (the grid row
 * stays, it is the grid of 「ノリを取り出す」). 「強さも寄せる」 needs a groove that has velocities to give.
 */
export function grooveUses(grooves: GroovesView): { swing: boolean; velocity: boolean; remove: number | null } {
  const kind = grooves.choice.kind;
  const own = kind === "builtin" || kind === "stored";
  return { swing: !own, velocity: own, remove: grooves.choice.kind === "stored" ? grooves.choice.id : null };
}

export function setGrooveCommand(grooves: GroovesView, change: { choice?: GrooveChoice; velocity?: boolean }): Command {
  return { type: "setGroove", choice: change.choice ?? grooves.choice, velocity: change.velocity ?? grooves.velocity };
}
