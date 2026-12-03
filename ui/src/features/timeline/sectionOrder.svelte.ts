// The row of 「並べかえの試し聞き」: only the screen holds it. The song changes with 「この順にする」 alone.

import type { SectionBoxView } from "../../bridge";
import { current, send } from "../../state/app.svelte";
import { entriesOf, orderOf, type OrderEntry } from "./sectionLane";

export const sectionOrder = $state({
  /** Where the box is (px of the page); `null`: closed. */
  open: null as { x: number; y: number } | null,
  entries: [] as OrderEntry[],
  /** The entry the buttons act on, and that 「聞く」 starts from. */
  chosen: 0,
  /** Closed while an order was heard: the box does not come back for that one (its end is on its way from Rust). */
  shut: false,
});

/** Opens the box with the song's sections as they are, or with the order being heard. */
export function openSectionOrder(boxes: readonly SectionBoxView[], at: { x: number; y: number }): void {
  const heard = current.state?.timeline.sections.heard;
  sectionOrder.entries = heard ? entriesOf(heard.order) : orderOf(boxes);
  sectionOrder.chosen = 0;
  sectionOrder.open = at;
}

/** Another order is heard and the box is not there (the screen came back to it): the box of that order. */
export function showHeardOrder(order: readonly number[], at: { x: number; y: number }): void {
  sectionOrder.entries = entriesOf(order);
  sectionOrder.chosen = 0;
  sectionOrder.open = at;
}

export function closeSectionOrder(): void {
  sectionOrder.open = null;
  sectionOrder.shut = true;
}

/** Esc and 「閉じる」: the box closes, and what is heard with it ends. False when it was not open. */
export function sectionOrderBack(): boolean {
  if (!sectionOrder.open) return false;
  if (current.state?.timeline.sections.heard) void send({ type: "endHearSections" });
  closeSectionOrder();
  return true;
}
