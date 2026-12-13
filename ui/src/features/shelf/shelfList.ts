// What the shelf list shows (spec 2 "Instrument row (shelf)", "Plugin row in the shelf"; spec 3 (83, 85, 86-4, Y12)). Pure functions that do not know the DOM.
// Order: built-in → added later (an SF2 file heading (instruments only) → a plugin kind heading). 「お気に入り」 puts the plugins kept with their
// settings first, under their category headings.
// Rows inside a folded heading are not made. Even with hundreds of rows, the screen draws only the visible part (Shelf.svelte).

import { EFFECT_KINDS, GM_FAMILIES, PLUGIN_EFFECT_CATEGORIES, PLUGIN_INSTRUMENT_CATEGORIES } from "../../bridge/types";
import {
  INSTRUMENT_GROUPS,
  type AddedFileRef,
  type EffectRef,
  type InstrumentKind,
  type InstrumentGroup,
  type LibraryView,
  type MissingView,
  type OutPortView,
  type PluginFavoriteView,
  type PluginRole,
  type PluginRowView,
  type ShelfView,
  type SfzView,
  type SoundRef,
} from "../../bridge";
import { t, type TextKey } from "../../text";
import { rowHasKey, sameEffect, sameSound } from "../../model/sounds";

export type ShelfList = "instruments" | "effects";

/** The id of the heading of the SFZ files. */
export const SFZ_HEADING = "z:sfz";

/** The shelf look that only the screen keeps (shelfUi in shelfUi.svelte.ts). */
export interface ShelfLook {
  query: string;
  favoritesOnly: boolean;
  /** Headings opened or folded (only the ones changed from the first form). */
  open: Readonly<Record<string, boolean>>;
  /** Headings opened or folded while searching. Used only while the query is searchFor. */
  searchOpen: Readonly<Record<string, boolean>>;
  searchFor: string;
}

export interface ShelfRow {
  kind: "row";
  id: string;
  /** A row of the instrument list. */
  sound: SoundRef | null;
  /** A row of the effect list. */
  effect: EffectRef | null;
  name: string;
  /** Built in (the name is Japanese and may have a term tip). */
  builtin: boolean;
  /** The 「28」 or 「1 ・ バンク 8」 to the right of an SF2 preset. */
  number: string | null;
  plugin: PluginRowView | null;
  /** A row added later (space.6 on the left). */
  added: boolean;
  /**
   * A preset not fetched yet (spec 2 "「まだの音色」 row in the shelf", spec 3 (45-A)): being fetched now, or waiting.
   * No star, no ▶, no audition. It cannot be chosen (↑ ↓ skip it too).
   */
  notYet?: "fetching" | "waiting";
  /** A plugin kept with its settings: no star, no ▶. One this PC does not have cannot be chosen (↑ ↓ skip it too). */
  favorite?: PluginFavoriteView;
  /** An SFZ file: 「キット」 and 「読めない書き方 3」 on the right. */
  sfz?: SfzView;
}

export interface ShelfHeading {
  kind: "heading";
  id: string;
  label: string;
  count: string;
  folded: boolean;
  /** 0: left space.3; 1: SF2 presets and the groups of the built-in ones (left mock.shelf.indent). */
  depth: 0 | 1;
  /** An SF2 file heading (format mark 「SF2」). */
  sf2: boolean;
  /** A category heading of the plugins kept with their settings: its name, null for 「カテゴリなし」. */
  category?: string | null;
  /** The heading of an added file (its right-click menu has 「（名前）を外す」). */
  added?: AddedFileRef;
  /** The heading of the SFZ files: 「SFZ を足す…」 on its right. Shown with none added too. */
  addSfz?: boolean;
}

/** The 「あとから入れたもの ・ 1」 row, 「この曲の音色 ・ 2」 and 「外の機械 ・ 1」; in the instrument list, 「プラグイン ・ 3」 over the plugin kinds. */
export interface ShelfSection {
  kind: "section";
  id: "section:added" | "section:song" | "section:outside" | "section:plugins";
  label: string;
}

export interface ShelfNotice {
  kind: "notice";
  id: string;
  /** null: the sound pack is not found. */
  missing: MissingView | null;
}

/** The box that opens under the chosen row (audition, loading, cannot load, put in the insert). */
export interface ShelfBox {
  kind: "box";
  id: "box";
  /** Under which row. null when the row is not visible (the bottom of the list). */
  row: string | null;
}

export type ShelfEntry = ShelfRow | ShelfHeading | ShelfSection | ShelfNotice | ShelfBox;

export interface ShelfModel {
  entries: ShelfEntry[];
  /** The visible rows (the rows ↑ ↓ moves through). */
  rows: ShelfRow[];
  /** The number of rows shown (including inside folded headings; after the query and favorites filter). */
  shown: number;
  /** The names of the open headings and their row counts (status line). */
  open: { label: string; count: number }[];
}

const soundId = (s: SoundRef) =>
  s.kind === "builtin"
    ? `b:${s.instrument}`
    : s.kind === "sf2"
      ? `s:${s.file}:${s.bank}:${s.program}`
      : s.kind === "sampler"
        ? `m:${s.id}`
        : s.kind === "sfz"
          ? `z:${s.file}`
          : s.kind === "outside"
            ? `o:${s.port}`
            : `p:${s.key}`;
const pluginId = (r: PluginRowView) => `p:${r.name}\u0000${r.vendor}`;

/** The numbers of instruments and effects (「音源 182」 「エフェクト 512」 in the heading, the vertical heading). */
export function shelfCounts(shelf: ShelfView, library: LibraryView, outs: readonly OutPortView[] = []): { instruments: number; effects: number } {
  const plugins = (role: PluginRole) => library.plugins.filter((r) => r.kind.role === role).length;
  const sf2 = library.sf2.reduce((n, f) => n + f.presets.length, 0);
  const builtin = shelf.available.length + shelf.notYet.length;
  const song = shelf.samplers?.length ?? 0;
  const sfz = library.sfz.length;
  return { instruments: builtin + sf2 + plugins("instrument") + song + sfz + outs.length, effects: EFFECT_KINDS.length + plugins("effect") };
}

/** The number of favorites (only the ones in the shelf; of the plugins kept with their settings, the ones this PC has). */
export function favoriteCount(list: ShelfList, shelf: ShelfView, library: LibraryView): number {
  const role: PluginRole = list === "instruments" ? "instrument" : "effect";
  const kept = library.favorites.list.filter((f) => f.role === role && f.there).length;
  if (list === "effects") {
    return kept + shelf.favoriteEffects.filter((e) =>
      e.kind === "builtin" ? true : library.plugins.some((r) => r.kind.role === "effect" && rowHasKey(r, e.key)),
    ).length;
  }
  return kept + shelf.favoriteSounds.filter((s) => {
    if (s.kind === "builtin") return shelf.available.includes(s.instrument);
    if (s.kind === "plugin") return library.plugins.some((r) => r.kind.role === "instrument" && rowHasKey(r, s.key));
    if (s.kind === "sampler" || s.kind === "outside") return false;
    if (s.kind === "sfz") return library.sfz.some((f) => f.file === s.file);
    return library.sf2.some((f) => f.file === s.file && f.presets.some((p) => p.bank === s.bank && p.program === s.program));
  }).length;
}

/**
 * The first form of the headings (spec 3: Y12 "every heading starts folded"; 83 "only the file just added is open").
 * When nothing was added later, the built-in instrument groups are open.
 */
function openAtFirst(id: string, library: LibraryView): boolean {
  if (id.startsWith("fav:")) return true;
  if (!id.includes(":")) return library.sf2.length === 0 && !library.plugins.some((r) => r.kind.role === "instrument");
  if (id.startsWith("f:")) return library.openedSf2 === id.slice(2);
  if (id === SFZ_HEADING) return library.openedSfz != null;
  return false;
}

/** Whether the heading is open now. While searching, headings with matches are open. */
export function headingOpen(id: string, look: ShelfLook, library: LibraryView): boolean {
  if (look.query.trim() !== "") return look.searchFor === look.query ? (look.searchOpen[id] ?? true) : true;
  return look.open[id] ?? openAtFirst(id, library);
}

/** Whether the row is the chosen one (a plugin matches with the key of any format). */
export function rowIs(row: ShelfRow, sound: SoundRef | null | undefined, effect?: EffectRef | null): boolean {
  if (sound && row.sound) {
    if (row.plugin && sound.kind === "plugin") return rowHasKey(row.plugin, sound.key);
    return sameSound(row.sound, sound);
  }
  if (effect && row.effect) {
    if (row.plugin && effect.kind === "plugin") return rowHasKey(row.plugin, effect.key);
    return sameEffect(row.effect, effect);
  }
  return false;
}

/** The shelf list. fetching: the presets being fetched now (the 「取ってきています」 rows). outs: the ports of the PC's MIDI. */
export function shelfModel(
  list: ShelfList,
  shelf: ShelfView,
  library: LibraryView,
  look: ShelfLook,
  fetching: InstrumentKind | null = null,
  outs: readonly OutPortView[] = [],
): ShelfModel {
  const q = look.query.trim().toLowerCase();
  const searching = q !== "";
  const hit = (text: string) => text.toLowerCase().includes(q);
  const role: PluginRole = list === "instruments" ? "instrument" : "effect";
  const favSound = (s: SoundRef) =>
    shelf.favoriteSounds.some((f) => (f.kind === "plugin" && s.kind === "plugin" ? f.key === s.key : sameSound(f, s)));
  const favEffect = (e: EffectRef) => shelf.favoriteEffects.some((f) => sameEffect(f, e));
  const favPlugin = (r: PluginRowView) =>
    role === "instrument"
      ? shelf.favoriteSounds.some((f) => f.kind === "plugin" && rowHasKey(r, f.key))
      : shelf.favoriteEffects.some((f) => f.kind === "plugin" && rowHasKey(r, f.key));

  const entries: ShelfEntry[] = [];
  const rows: ShelfRow[] = [];
  const open: { label: string; count: number }[] = [];
  let shown = 0;

  const count = (n: number, total: number) => (searching ? t("shelf.matchCount", { shown: n, total }) : String(n));
  /** A heading and, if open, its rows. With no rows to show, the heading is not shown either. */
  const group = (h: Omit<ShelfHeading, "kind" | "folded" | "count">, items: ShelfRow[], total: number, leaf = true): void => {
    if (items.length === 0) return;
    const folded = !headingOpen(h.id, look, library);
    entries.push({ kind: "heading", ...h, count: count(items.length, total), folded });
    if (folded) return;
    if (leaf) open.push({ label: h.label, count: items.length });
    for (const r of items) {
      entries.push(r);
      if (!r.notYet && r.favorite?.there !== false) rows.push(r);
    }
  };

  // The notice of missing things (above the list).
  if (list === "instruments" && library.packMissing) entries.push({ kind: "notice", id: "notice:pack", missing: null });
  for (const m of shelf.missing) {
    if (m.kind === "sf2" || m.kind === "sfz" ? list === "instruments" : m.role === role)
      entries.push({ kind: "notice", id: m.kind === "plugin" ? `notice:p:${m.key}` : `notice:${m.kind === "sf2" ? "s" : "z"}:${m.file}`, missing: m });
  }

  // ---- Kept with their settings (only in 「お気に入り」): a heading per category in the order made, 「カテゴリなし」 last ----
  if (look.favoritesOnly) {
    const kept = library.favorites.list.filter((f) => f.role === role);
    const headings: [string, string | null][] = [
      ...library.favorites.categories.map((c): [string, string | null] => [`fav:c:${c}`, c]),
      ["fav:none", null],
    ];
    for (const [id, category] of headings) {
      const label = category ?? t("favorite.noCategory");
      const all = kept.filter((f) => f.category === category);
      const categoryHit = !searching || hit(label);
      const items = all
        .filter((f) => categoryHit || hit(f.name) || hit(f.plugin) || hit(f.vendor))
        .map(
          (f): ShelfRow => ({ kind: "row", id: `fav:${f.id}`, sound: null, effect: null, name: f.name, builtin: false, number: null, plugin: null, added: true, favorite: f }),
        );
      shown += items.length;
      group({ id, label, depth: 0, sf2: false, category }, items, all.length);
    }
  }

  // ---- Built in ----
  const builtin: { heading: Omit<ShelfHeading, "kind" | "folded" | "count">; items: ShelfRow[]; total: number }[] = [];
  if (list === "instruments") {
    for (const { group: g, instruments } of INSTRUMENT_GROUPS) {
      const groupName = t(`instrumentGroup.${g as InstrumentGroup}`);
      const groupHit = !searching || hit(groupName);
      const all = instruments.filter((i) => shelf.available.includes(i) || shelf.notYet.includes(i));
      const items = all
        .filter((i) => {
          const waiting = !shelf.available.includes(i);
          return (!look.favoritesOnly || (!waiting && favSound({ kind: "builtin", instrument: i }))) && (groupHit || hit(t(`instrument.${i}`)));
        })
        .map((i): ShelfRow => {
          const sound: SoundRef = { kind: "builtin", instrument: i };
          const row: ShelfRow = { kind: "row", id: soundId(sound), sound, effect: null, name: t(`instrument.${i}`), builtin: true, number: null, plugin: null, added: false };
          if (!shelf.available.includes(i)) row.notYet = i === fetching ? "fetching" : "waiting";
          return row;
        });
      builtin.push({ heading: { id: g, label: groupName, depth: 0, sf2: false }, items, total: all.length });
    }
  } else {
    const items = EFFECT_KINDS.filter((e) => (!look.favoritesOnly || favEffect({ kind: "builtin", effect: e })) && (!searching || hit(t(`effect.${e}`)))).map(
      (e): ShelfRow => {
        const effect: EffectRef = { kind: "builtin", effect: e };
        return { kind: "row", id: `b:${e}`, sound: null, effect, name: t(`effect.${e}`), builtin: true, number: null, plugin: null, added: true };
      },
    );
    builtin.push({ heading: { id: "fx:builtin", label: t("shelf.builtin"), depth: 0, sf2: false }, items, total: EFFECT_KINDS.length });
  }

  const sf2 = list === "instruments" ? library.sf2 : [];
  const sfz = list === "instruments" ? library.sfz : [];
  const plugins = library.plugins.filter((r) => r.kind.role === role);
  const hasAdded = sf2.length > 0 || plugins.length > 0 || sfz.length > 0;
  const builtinShown = builtin.reduce((n, b) => n + b.items.length, 0);
  const builtinTotal = builtin.reduce((n, b) => n + b.total, 0);
  shown += builtinShown;

  if (!hasAdded) {
    // With nothing added later, the plain form (a list without headings).
    for (const b of builtin) {
      if (list === "instruments") group(b.heading, b.items, b.total);
      else
        for (const r of b.items) {
          const flat = { ...r, added: false };
          entries.push(flat);
          rows.push(flat);
        }
    }
  } else if (list === "instruments") {
    // 「最初から入っているもの」 is a heading that folds like the others. Its groups go one step in (spec 3 (89-11)).
    if (builtinShown > 0 || !searching) {
      const id = "builtin:sounds";
      const folded = !headingOpen(id, look, library);
      entries.push({ kind: "heading", id, label: t("shelf.builtin"), count: count(builtinShown, builtinTotal), folded, depth: 0, sf2: false });
      if (!folded) for (const b of builtin) group({ ...b.heading, depth: 1 }, b.items, b.total);
    }
  } else {
    const b = builtin[0]!;
    group(b.heading, b.items, b.total);
  }

  // ---- Added later ----
  let addedShown = 0;
  let addedTotal = 0;
  const addedEntries: ShelfEntry[] = [];
  const keep = entries.length;
  for (const file of sf2) {
    addedTotal += file.presets.length;
    const fileId = `f:${file.file}`;
    const families = GM_FAMILIES.map((family) => {
      const familyName = t(`gmFamily.${family}`);
      const all = file.presets.filter((p) => p.family === family);
      const items = all
        .filter((p) => {
          const sound: SoundRef = { kind: "sf2", file: file.file, bank: p.bank, program: p.program };
          return (!look.favoritesOnly || favSound(sound)) && (!searching || hit(familyName) || hit(p.name));
        })
        .map((p): ShelfRow => {
          const sound: SoundRef = { kind: "sf2", file: file.file, bank: p.bank, program: p.program };
          const number = String(p.program + 1) + (p.bank !== 0 ? ` ${t("shelf.bank", { bank: p.bank })}` : "");
          return { kind: "row", id: soundId(sound), sound, effect: null, name: p.name, builtin: false, number, plugin: null, added: true };
        });
      return { family, familyName, items, total: all.length };
    }).filter((f) => f.items.length > 0);
    const fileShown = families.reduce((n, f) => n + f.items.length, 0);
    addedShown += fileShown;
    if (fileShown === 0) continue;
    const folded = !headingOpen(fileId, look, library);
    const added: AddedFileRef = { kind: "sf2", file: file.file };
    entries.push({ kind: "heading", id: fileId, label: file.file, count: count(fileShown, file.presets.length), folded, depth: 0, sf2: true, added });
    if (folded) continue;
    for (const f of families) group({ id: `ff:${f.family}:${file.file}`, label: f.familyName, depth: 1, sf2: false }, f.items, f.total);
  }
  // One heading for the SFZ files, a row for each; with none, the heading alone for its button, but in the
  // plain form (nothing added later), which stays as it was.
  if (list === "instruments") {
    addedTotal += sfz.length;
    const label = t("shelf.sfzHeading");
    const headingHit = !searching || hit(label);
    const items = sfz
      .filter((f) => (!look.favoritesOnly || favSound({ kind: "sfz", file: f.file })) && (headingHit || hit(f.name) || hit(f.file)))
      .map((f): ShelfRow => {
        const sound: SoundRef = { kind: "sfz", file: f.file };
        return { kind: "row", id: soundId(sound), sound, effect: null, name: f.name, builtin: false, number: null, plugin: null, added: true, sfz: f };
      });
    addedShown += items.length;
    const heading = { id: SFZ_HEADING, label, depth: 0 as const, sf2: false, addSfz: true };
    if (items.length > 0) group(heading, items, sfz.length);
    else if (hasAdded && !searching && !look.favoritesOnly) entries.push({ kind: "heading", ...heading, count: count(0, sfz.length), folded: true });
  }
  const categories = role === "instrument" ? PLUGIN_INSTRUMENT_CATEGORIES : PLUGIN_EFFECT_CATEGORIES;
  addedTotal += plugins.length;
  // The instrument list has 「SF2 を足す…」 on the 「あとから入れたもの」 row, so its 「もう一度スキャン」 is on a line of its own over
  // the plugin kinds; with nothing added later, the plain form stays as it was.
  const pluginLine = entries.length;
  const pluginsShownBefore = addedShown;
  for (const category of categories) {
    const all = plugins.filter((r) => r.kind.category === category);
    if (all.length === 0) continue;
    const label = t(`pluginKind.${role}.${category}` as TextKey);
    const categoryHit = !searching || hit(label);
    const items = all
      .filter((r) => (!look.favoritesOnly || favPlugin(r)) && (categoryHit || hit(r.name) || hit(r.vendor)))
      .map((r): ShelfRow => {
        const ref = { kind: "plugin" as const, key: r.key };
        return {
          kind: "row",
          id: pluginId(r),
          sound: role === "instrument" ? ref : null,
          effect: role === "effect" ? ref : null,
          name: r.name,
          builtin: false,
          number: null,
          plugin: r,
          added: true,
        };
      });
    addedShown += items.length;
    group({ id: `c:${role}:${category}`, label, depth: 0, sf2: false }, items, all.length);
  }
  const pluginsShown = addedShown - pluginsShownBefore;
  if (list === "instruments" && hasAdded && (pluginsShown > 0 || (!searching && !look.favoritesOnly))) {
    const label = t("shelf.sectionCount", { name: t("shelf.plugins"), count: count(pluginsShown, plugins.length) });
    entries.splice(pluginLine, 0, { kind: "section", id: "section:plugins", label });
  }
  addedEntries.push(...entries.splice(keep));
  shown += addedShown;
  entries.push({ kind: "section", id: "section:added", label: t("shelf.sectionCount", { name: t("shelf.added"), count: count(addedShown, addedTotal) }) });
  entries.push(...addedEntries);

  // ---- The song's own sounds, last; they have no star ----
  if (list === "instruments") {
    const all = shelf.samplers ?? [];
    const items = all
      .filter((m) => !look.favoritesOnly && (!searching || hit(m.name)))
      .map((m): ShelfRow => {
        const sound: SoundRef = { kind: "sampler", id: m.id };
        const number = m.form.kind === "slices" ? t("shelf.sliceCount", { count: m.form.cuts.length }) : null;
        return { kind: "row", id: soundId(sound), sound, effect: null, name: m.name, builtin: false, number, plugin: null, added: true };
      });
    shown += items.length;
    entries.push({ kind: "section", id: "section:song", label: t("shelf.sectionCount", { name: t("shelf.songSounds"), count: count(items.length, all.length) }) });
    for (const r of items) {
      entries.push(r);
      rows.push(r);
    }
  }

  // ---- The outside devices, while the PC has a port to send to; no star ----
  if (list === "instruments" && outs.length > 0) {
    const items = outs
      .filter((p) => !look.favoritesOnly && (!searching || hit(p.name) || hit(p.portName)))
      .map((p): ShelfRow => {
        const sound: SoundRef = { kind: "outside", port: p.id };
        return { kind: "row", id: soundId(sound), sound, effect: null, name: p.name, builtin: false, number: p.portName, plugin: null, added: true };
      });
    shown += items.length;
    entries.push({ kind: "section", id: "section:outside", label: t("shelf.sectionCount", { name: t("shelf.outside"), count: count(items.length, outs.length) }) });
    for (const r of items) {
      entries.push(r);
      rows.push(r);
    }
  }

  return { entries, rows, shown, open };
}

/** Put the box under the chosen row. When the row is not in the list and insertAtEnd, at the bottom of the list. */
export function withBox(entries: readonly ShelfEntry[], row: ShelfRow | null, insertAtEnd: boolean): ShelfEntry[] {
  if (row) {
    const at = entries.findIndex((e) => e.kind === "row" && e.id === row.id);
    if (at >= 0) return [...entries.slice(0, at + 1), { kind: "box", id: "box", row: row.id }, ...entries.slice(at + 1)];
  }
  return insertAtEnd ? [...entries, { kind: "box", id: "box", row: null }] : [...entries];
}

/** The next row for ↑ ↓. Moves within the visible rows and stops at the ends. */
export function stepRow(rows: readonly ShelfRow[], at: number, delta: 1 | -1): ShelfRow | null {
  if (rows.length === 0) return null;
  if (at < 0) return delta > 0 ? rows[0]! : rows.at(-1)!;
  return rows[Math.max(0, Math.min(rows.length - 1, at + delta))]!;
}
