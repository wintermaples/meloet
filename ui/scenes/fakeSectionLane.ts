// The fake's side of the section lane: the boxes as Rust gives them (one for every tick with a marker that has something
// after it), the color of a box, a box pressed (the position when stopped, a jump that waits while playing) and 「並べかえの試し聞き」
// (what is heard as Rust says it, and the transport playing). The fake moves nothing: a box dragged and 「この順にする」 make no step
// here, and nothing is heard.

import type { FakeState } from "./fake";
import { fakeSection } from "./fakeSections";
import type { AppState, Change, Command, HeardPieceView, HistoryRow, SectionBoxView, SectionLaneView, TimelineView } from "../src/bridge/types";
import { TempoMap } from "../src/time/tempoMap";

type Song = Parameters<typeof fakeSection>[0];

/** The boxes of the lane. `colors`: the color each marker's box has. */
export function fakeSectionBoxes(song: Song, timeline: TimelineView, colors: ReadonlyMap<number, number>): SectionBoxView[] {
  const boxes: SectionBoxView[] = [];
  for (const m of timeline.markers) {
    if (boxes.at(-1)?.from === m.tick) continue;
    const s = fakeSection(song, timeline, m.tick);
    if (s.use === "empty") continue;
    boxes.push({ marker: m.id, name: m.name, color: colors.get(m.id) ?? null, from: m.tick, to: s.to, bars: s.use === "usable" ? s.bars : null });
  }
  return boxes;
}

/** The lane with its boxes as the song has them now; the colors, what is heard and the jump stay. */
export function withSectionBoxes(state: Pick<AppState, "song" | "timeline">): SectionLaneView {
  const lane = state.timeline.sections;
  const colors = new Map(lane.boxes.flatMap((b) => (b.color === null ? [] : [[b.marker, b.color] as const])));
  return { ...lane, boxes: fakeSectionBoxes(state.song, state.timeline, colors) };
}

/** The lane is shown (Rust's `layout_for` extras). */
export function fakeSectionsExtras(state: Pick<AppState, "timeline">): { sectionsLane: boolean } {
  return { sectionsLane: state.timeline.sections.boxes.length > 0 };
}

/** What is heard for `order`: what is before the first box, the boxes asked for, and what is after the last. */
export function fakeHeardPieces(boxes: readonly SectionBoxView[], order: readonly number[]): HeardPieceView[] | null {
  const first = boxes[0];
  const last = boxes.at(-1);
  if (!first || !last || order.length === 0 || boxes.some((b) => b.bars === null)) return null;
  const pieces: HeardPieceView[] = [];
  let at = 0;
  if (first.from > 0) {
    pieces.push({ at, from: 0, to: first.from, entry: null });
    at += first.from;
  }
  for (const [entry, marker] of order.entries()) {
    const b = boxes.find((x) => x.marker === marker);
    if (!b) return null;
    pieces.push({ at, from: b.from, to: b.to, entry });
    at += b.to - b.from;
  }
  pieces.push({ at, from: last.to, to: null, entry: null });
  return pieces;
}

/** `null`: not one of these commands. */
export function reduceSectionLane(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const tl = state.timeline;
  const lane = tl.sections;
  const nothing = { changes: [], row: null };
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const put = (sections: SectionLaneView): Change => ({ section: "timeline", value: { ...tl, sections } });
  switch (command.type) {
    case "moveSection":
    case "reorderSections":
      return nothing;
    case "setSectionColor": {
      const ok = command.color === null || (Number.isInteger(command.color) && command.color >= 1 && command.color <= 5);
      const box = lane.boxes.find((b) => b.marker === command.marker);
      if (busy || !ok || !box || box.color === command.color) return nothing;
      const boxes = lane.boxes.map((b) => (b === box ? { ...b, color: command.color } : b));
      const index = state.history.current + 1;
      const row: HistoryRow = { index, step: index, name: { kind: "setSectionColor" }, what: { kind: "name", name: box.name }, place: { kind: "arrange" } };
      return { changes: [put({ ...lane, boxes })], row };
    }
    case "jumpToSection": {
      const box = lane.boxes.find((b) => b.marker === command.marker);
      if (busy || !box || lane.heard) return nothing;
      if (state.transport.state !== "playing") return { changes: [{ section: "transport", value: { ...state.transport, position: box.from } }], row: null };
      const map = new TempoMap(tl);
      const at = map.tickOfBar(map.meterAt(state.transport.position).bar + 1);
      return { changes: [put({ ...lane, jump: { marker: box.marker, at } })], row: null };
    }
    case "hearSections": {
      const pieces = busy ? null : fakeHeardPieces(lane.boxes, command.order);
      if (!pieces) return nothing;
      return {
        changes: [put({ ...lane, heard: { order: [...command.order], pieces }, jump: null }), { section: "transport", value: { ...state.transport, state: "playing" } }],
        row: null,
      };
    }
    case "endHearSections":
      if (!lane.heard) return nothing;
      return { changes: [put({ ...lane, heard: null }), { section: "transport", value: { ...state.transport, state: "stopped" } }], row: null };
    default:
      return null;
  }
}
