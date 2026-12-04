// The clash map (「ぶつかり地図」; spec 3): a thin strip under the chosen track's row,
// a bar of cells for each slice (a bar of the song), one row of cells for each band, the high band on top. Does not know the DOM.
// Coordinates are CSS px from the strip's top left; x as geom/lanes.ts: "px from the song start − horizontal scroll".

import type { ClashFix, ClashPartnerView, ClashView, Command, TrackView } from "../../bridge";
import { CLASH_ABSENT, CLASH_BANDS, CLASH_EDGES_HZ, CLASH_NOBODY, CLASH_SOME, CLASH_STRONG } from "../../bridge/types";
import type { ColorName } from "../../design/tokens";
import type { GlRect } from "../../gl/slot";
import { BRACKET_CLOSE, BRACKET_OPEN, RANGE_MARK, STATUS_JOIN, t } from "../../text";
import type { TempoMap } from "../../time/tempoMap";
import { tickToX, xToTick, type View } from "../../geom/lanes";
import type { MenuEntry, MenuRow } from "../../parts/menu/contextMenuState.svelte";
import { freqText } from "../../model/eq";

export type ClashLook = "clear" | "some" | "strong";

/** How a cell looks: nothing where the chosen track does not sound, then three steps. */
export function lookOf(amount: number): ClashLook | null {
  if (amount === CLASH_ABSENT) return null;
  if (amount >= CLASH_STRONG) return "strong";
  if (amount >= CLASH_SOME) return "some";
  return "clear";
}

export const LOOK_COLOR: Readonly<Record<ClashLook, ColorName>> = {
  clear: "color.gray.5",
  some: "color.meter.hot",
  strong: "color.meter.clip",
};

export interface StripDims {
  /** size.row: the strip's height, a quarter of it for each band. */
  h: number;
  /** line.hair: the gap after a slice that is wide enough to show one. */
  hair: number;
}

/** A slice wider than this many hairs keeps a hair of gap at its right. */
const GAP_FROM = 6;

const rowH = (d: StripDims) => d.h / CLASH_BANDS;

/** The top of the row of `band` (0 is low, at the bottom). */
export const bandTop = (d: StripDims, band: number) => (CLASH_BANDS - 1 - band) * rowH(d);

/** The cells of the map that show in `view`. */
export function clashRects(view: View, d: StripDims, map: ClashView): GlRect[] {
  const out: GlRect[] = [];
  const slices = map.edges.length - 1;
  for (let s = 0; s < slices; s++) {
    const x0 = tickToX(view, map.edges[s]!);
    const x1 = tickToX(view, map.edges[s + 1]!);
    if (x1 < 0 || x0 > view.width) continue;
    const w = Math.max(d.hair, x1 - x0 - (x1 - x0 >= GAP_FROM * d.hair ? d.hair : 0));
    for (let band = 0; band < CLASH_BANDS; band++) {
      const look = lookOf(map.amounts[s * CLASH_BANDS + band] ?? CLASH_ABSENT);
      if (look === null) continue;
      out.push({ x: x0, y: bandTop(d, band), w, h: rowH(d), color: LOOK_COLOR[look] });
    }
  }
  return out;
}

export interface ClashHit {
  slice: number;
  band: number;
}

/** The cell at (x, y) of the strip; null outside the slices. */
export function hitAt(view: View, d: StripDims, map: ClashView, x: number, y: number): ClashHit | null {
  if (y < 0 || y >= d.h || map.edges.length < 2) return null;
  const tick = xToTick(view, x);
  const edges = map.edges;
  if (tick < edges[0]! || tick >= edges[edges.length - 1]!) return null;
  let lo = 0;
  let hi = edges.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (edges[mid]! <= tick) lo = mid;
    else hi = mid;
  }
  const band = CLASH_BANDS - 1 - Math.min(CLASH_BANDS - 1, Math.floor(y / rowH(d)));
  return { slice: lo, band };
}

export interface CellInfo {
  /** 0 to 100; null where the chosen track does not sound. */
  amount: number | null;
  first: ClashPartnerView | null;
  second: ClashPartnerView | null;
}

export function cellInfo(map: ClashView, hit: ClashHit): CellInfo {
  const at = hit.slice * CLASH_BANDS + hit.band;
  const amount = map.amounts[at] ?? CLASH_ABSENT;
  const partner = (place: number | undefined) => (place === undefined || place === CLASH_NOBODY ? null : (map.partners[place] ?? null));
  return { amount: amount === CLASH_ABSENT ? null : amount, first: partner(map.firsts[at]), second: partner(map.seconds[at]) };
}

/** 「中低（178 Hz〜708 Hz）」. */
export function bandText(band: number): string {
  const low = band > 0 ? freqText(CLASH_EDGES_HZ[band - 1]!) : "";
  const high = band < CLASH_BANDS - 1 ? freqText(CLASH_EDGES_HZ[band]!) : "";
  return `${t(`clash.band${band}` as "clash.band0")}${BRACKET_OPEN}${low}${RANGE_MARK}${high}${BRACKET_CLOSE}`;
}

/** 「12 小節」, or 「12〜13 小節」 for a slice of more bars. */
export function barsText(map: ClashView, tempo: TempoMap, slice: number): string {
  const from = tempo.meterAt(map.edges[slice]!).bar + 1;
  const to = tempo.meterAt(Math.max(map.edges[slice]!, map.edges[slice + 1]! - 1)).bar + 1;
  return to > from ? t("clash.bars", { from, to }) : t("clash.bar", { bar: from });
}

const nameOf = (tracks: readonly TrackView[], id: number) => tracks.find((tr) => tr.id === id)?.name ?? "";

/** What a cell says: the bars, the band, how much is hidden and by whom (the tip, and the head of the menu). */
export function cellText(map: ClashView, tempo: TempoMap, tracks: readonly TrackView[], hit: ClashHit): string {
  const info = cellInfo(map, hit);
  const parts = [barsText(map, tempo, hit.slice), bandText(hit.band)];
  if (info.amount === null) {
    parts.push(t("clash.silent"));
  } else {
    parts.push(t("clash.hidden", { amount: info.amount }));
    if (info.first && info.second) {
      parts.push(t("clash.mostlyTwo", { track: nameOf(tracks, info.first.track), other: nameOf(tracks, info.second.track) }));
    } else if (info.first) {
      parts.push(t("clash.mostly", { track: nameOf(tracks, info.first.track) }));
    }
  }
  return parts.join(STATUS_JOIN);
}

/** The two fixes for `partner` in `band`; the duck first when the partner sounds there mostly without the chosen track. */
export function fixRows(partner: ClashPartnerView, band: number, tracks: readonly TrackView[], usable: boolean, send: (c: Command) => void): MenuRow[] {
  const track = nameOf(tracks, partner.track);
  const hz = freqText(partner.hz[band]!);
  const row = (fix: ClashFix): MenuRow => ({
    kind: "row",
    label: fix === "cut" ? "clash.cut" : "clash.duck",
    text: t(fix === "cut" ? "clash.cut" : "clash.duck", { track, hz }),
    usable,
    run: () => send({ type: "fixClash", partner: partner.track, band, fix }),
  });
  return partner.duck[band] ? [row("duck"), row("cut")] : [row("cut"), row("duck")];
}

/**
 * The menu of a pressed cell: what it says (a row that cannot be pressed), then the fixes of the track that hides the most of it; with a
 * second track, each track's fixes under its name ▸. `usable`: the map is ready and nothing is being recorded.
 */
export function cellMenu(
  map: ClashView,
  tempo: TempoMap,
  tracks: readonly TrackView[],
  hit: ClashHit,
  usable: boolean,
  send: (c: Command) => void,
): MenuEntry[] {
  const info = cellInfo(map, hit);
  const head: MenuRow = { kind: "row", label: "clash.title", text: cellText(map, tempo, tracks, hit), usable: false, run: () => {} };
  const who = [info.first, info.second].filter((p): p is ClashPartnerView => p !== null);
  if (who.length === 0) {
    const none: MenuRow = { kind: "row", label: "clash.nobody", usable: false, run: () => {} };
    return [head, { kind: "separator" }, none];
  }
  if (who.length === 1) return [head, { kind: "separator" }, ...fixRows(who[0]!, hit.band, tracks, usable, send)];
  return [
    head,
    { kind: "separator" },
    ...who.map(
      (p): MenuRow => ({
        kind: "row",
        label: "clash.title",
        text: nameOf(tracks, p.track),
        usable,
        run: () => {},
        sub: fixRows(p, hit.band, tracks, usable, send),
      }),
    ),
  ];
}

/** What the head of the strip says after 「ぶつかり地図」. */
export function headText(map: ClashView): string {
  switch (map.state.kind) {
    case "measuring":
      return t("clash.measuring", { percent: map.state.percent });
    case "nothing":
      return t("clash.nothing");
    case "failed":
      return t("clash.failed");
    case "ready":
      if (map.stale) return t("clash.stale");
      if (map.leftOut > 0) return t("clash.leftOut", { count: map.leftOut });
      return t("clash.compared", { count: map.partners.length });
  }
}

/** The track menu's row: 「ぶつかり地図を見る」, checked while the map is this track's (pressing it then closes the map). */
export function clashMenuRow(map: ClashView | null, track: TrackView, busy: boolean, send: (c: Command) => void): MenuRow {
  const shown = map?.track === track.id;
  return {
    kind: "row",
    label: "menu.showClash",
    op: "menu.showClash",
    usable: shown || !busy,
    checked: shown,
    run: () => send(shown ? { type: "closeClash" } : { type: "showClash", track: track.id }),
  };
}
