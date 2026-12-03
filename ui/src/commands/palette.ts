// The table of the command palette: the operations of the registry (registry.ts) in its order (the menus of the menu bar,
// then the keys that are in no menu), with the rows of the right-click menus of the selected track and the chosen clip, and
// the rows the groups of the screen give (provideRows of registry.ts: the macros), between them. Each runs the same way as its menu
// row or key, so the palette sends the same intents. Does not know the DOM.
//
// For shortcuts the person sets and macros: `id` stays the same between runs and versions (the operation's id; a row of a ▸
// list adds `/` and its place), `action` is the key's intent when the row goes the same way as a key, `key` is the
// key written now, and `run` does it.

import type { AppState } from "../bridge";
import { songBusy, type KeyDeps } from "./keydown";
import "./keyOps";
import { allOps, opCtx, ownRow, providedRows, SECTIONS } from "./registry";
import { shortcutMap, shownKey } from "./shortcuts";
import type { KeyAction, Platform } from "./chords";
import type { Op } from "./types";
import { t, textIn, type TextKey } from "../text";
import { bounceable } from "../features/arrange/bounce";
import { revealTrack } from "../state/reveal.svelte";
import { startClipRename } from "../state/clipName.svelte";
import { listEntries } from "../parts/menu/contextMenu.svelte";
import { keyNames, type ListEntry } from "../parts/menu/list";
import { trackContextMenu } from "../features/tracks/trackMenu";

export interface Operation {
  id: string;
  /** The name as shown (the page's language). */
  label: string;
  /** The names it is found by, folded (fold): the name in Japanese and in English. */
  names: string[];
  /** Thin text after the name: the menu, or the part it acts on. */
  where?: string;
  /** The key written on the right (as in the menus): the one set in 「キーの一覧」, else the default. */
  key?: string;
  /** The default key as written (spec 4). */
  defaultKey?: string;
  action?: KeyAction;
  usable: boolean;
  checked?: boolean;
  hint?: string;
  run: () => void;
  /** A jump to a track or a marker (not kept in the recent list: its id belongs to one song). */
  jump?: boolean;
}

/** Hiragana and katakana alike, full and half width alike, case, spaces and marks left out. */
export function fold(text: string): string {
  return text
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60))
    .replace(/[\s・…「」『』（）()▸→／/:：、。,.“”"'!?！？]/g, "");
}

/** The name of `key` in both languages, folded. */
function namesOf(key: TextKey, values?: Record<string, string | number>): string[] {
  return [fold(textIn("ja", key, values)), fold(textIn("en", key, values))];
}

const namesKept = new WeakMap<Op, string[]>();

/** The names of an operation, by its text key and the name shown: they do not change while the page lives. */
function opNames(o: Op, label: string): string[] {
  let names = namesKept.get(o);
  if (!names) namesKept.set(o, (names = [...new Set([...namesOf(o.label), fold(label)])]));
  return names;
}

/** The table. Builds anew from the state each time (rows that cannot be used now are in it too, as in the menus). */
export function paletteOperations(state: AppState, deps: KeyDeps, platform: Platform): Operation[] {
  const c = opCtx(state, deps, platform);
  const k = keyNames(platform);
  const out: Operation[] = [];
  const seen = new Set<string>();
  const add = (op: Operation) => {
    if (seen.has(op.id)) return;
    seen.add(op.id);
    out.push(op);
  };

  // A row of a list, and the rows of its child list (「表示の大きさ ▸ 125 %」).
  const fromList = (entries: readonly ListEntry[], where: string, parent: { id: string; label: string; names: string[] } | null) => {
    entries.forEach((e, i) => {
      if (e.kind !== "row") return;
      const id = parent ? `${parent.id}/${i}` : e.id;
      if (!id) return;
      const label = parent ? `${parent.label} ▸ ${e.label}` : e.label;
      const own = [...new Set([...(e.id ? namesOf(e.id) : []), fold(e.label)])];
      const names = parent ? parent.names.flatMap((p) => own.map((n) => p + n)) : own;
      if (e.sub) {
        fromList(e.sub, where, { id, label, names });
        return;
      }
      if (!e.run) return;
      add({ id, label, names, where, key: e.key, usable: e.usable, checked: e.checked, hint: e.hint, run: e.run });
    });
  };

  const fromOp = (o: Op) => {
    if (o.palette === false) return;
    const label = t(o.label);
    const names = opNames(o, label);
    const where = t(o.where);
    if (o.items) {
      if (!o.changing) fromList(o.items(c), where, { id: o.id, label, names });
      return;
    }
    if (!ownRow(o)) return;
    const hint = o.hint?.(c);
    const run = () => o.run!(c);
    add({ id: o.id, label, names, where, key: o.key?.(k), action: o.action, usable: o.usable(c), checked: o.checked?.(c), hint: hint && t(hint), run });
  };

  for (const section of SECTIONS) if (section !== "keys") allOps(section).forEach(fromOp);

  // The right-click menu of the selected track (what is not in the 「トラック」 menu).
  const track = state.song.tracks.find((x) => x.id === state.song.playTarget) ?? null;
  const whereTrack = t("palette.whereTrack");
  if (track) {
    // 「受ける鍵盤 ▸」 is made from the keyboards plugged in, so the places of its rows change.
    const rows = listEntries(trackContextMenu(state, track, true, deps.send, k.shift, [track.id]));
    fromList(rows.filter((e) => e.kind !== "row" || e.id !== "menu.keysFrom"), whereTrack, null);
  } else {
    for (const id of ["menu.openInPianoRoll", "menu.bounceTrack", "menu.duplicateTrack", "menu.groupTracks"] as const)
      add({ id, label: t(id), names: namesOf(id), where: whereTrack, usable: false, run: () => {} });
  }

  // The right-click menu of the chosen clip: the rows that act on the chosen clips and are in no menu of the menu bar.
  const busy = songBusy(state);
  const chosen = state.arrange.selectedClips;
  const clip = state.song.tracks.flatMap((x) => x.clips).find((c) => c.id === state.arrange.selectedClip) ?? null;
  const audio = clip !== null && clip.audio !== null && clip.comp.length === 0 && !busy;
  const whereClip = t("palette.whereClip");
  const clipRow = (id: TextKey, usable: boolean, run: () => void, key?: string) =>
    add({ id, label: t(id), names: namesOf(id), where: whereClip, key, usable, run });
  clipRow("menu.renameClip", clip !== null && !busy, () => clip && startClipRename(clip.id), t("key.renameTrack"));
  clipRow("menu.reverse", audio, () => deps.send({ type: "reverseClips", clips: [...chosen] }));
  clipRow("menu.normalize", audio, () => deps.send({ type: "normalizeClips", clips: [...chosen] }));
  clipRow("menu.bounceClips", clip !== null && clip.audio === null && !busy && bounceable(state.song.tracks, chosen), () =>
    deps.send({ type: "bounceToAudio", clips: [...chosen] }),
  );

  for (const op of providedRows(c)) add(op);

  allOps("keys").forEach(fromOp);

  const set = shortcutMap(state.workspace.shortcuts);
  return out.map((row) => {
    const op = { ...row, defaultKey: row.key };
    return set.size === 0 ? op : { ...op, key: shownKey(op, set, platform) };
  });
}

/** Jumps to the tracks and markers whose name has `query` in it. Selecting a track also scrolls the arrange to it. */
export function jumpOperations(state: AppState, deps: KeyDeps, query: string): Operation[] {
  const q = fold(query);
  if (q === "") return [];
  const tracks = state.song.tracks
    .filter((x) => fold(x.name).includes(q))
    .map(
      (x): Operation => ({
        id: `track:${x.id}`,
        label: t("palette.toTrack", { name: `${x.number} ${x.name}` }),
        names: [fold(x.name)],
        usable: true,
        jump: true,
        run: () => {
          deps.send({ type: "selectTrack", track: x.id, fromArm: false });
          revealTrack(x.id);
        },
      }),
    );
  const markers = state.timeline.markers
    .filter((m) => fold(m.name).includes(q))
    .map(
      (m): Operation => ({
        id: `marker:${m.id}`,
        label: t("palette.toMarker", { name: m.name }),
        names: [fold(m.name)],
        usable: true,
        jump: true,
        run: () => deps.send({ type: "goToMarker", id: m.id }),
      }),
    );
  return [...tracks, ...markers];
}

/** How well `op` matches the folded query: 0 a name starts with it, 1 a name has it, 2 only the key has it; null no match. */
function score(op: Operation, q: string): number | null {
  if (op.names.some((n) => n.startsWith(q))) return 0;
  if (op.names.some((n) => n.includes(q))) return 1;
  if (op.key && fold(op.key).includes(q)) return 2;
  return null;
}

export const SHOWN_MAX = 50;

/**
 * The rows to show for `query`: those used lately first (newest first), then by how well they match, then in table order;
 * the jumps after them. With nothing typed: the recent ones, then the whole table (no jumps). At most SHOWN_MAX rows.
 */
export function paletteRows(ops: readonly Operation[], jumps: readonly Operation[], query: string, recent: readonly string[]): Operation[] {
  const q = fold(query);
  const rank = (op: Operation) => {
    const i = recent.indexOf(op.id);
    return i < 0 ? recent.length : i;
  };
  const found = ops
    .map((op, i) => ({ op, i, s: q === "" ? 0 : score(op, q) }))
    .filter((x): x is { op: Operation; i: number; s: number } => x.s !== null)
    .sort((a, b) => rank(a.op) - rank(b.op) || a.s - b.s || a.i - b.i)
    .map((x) => x.op);
  return [...found, ...jumps].slice(0, SHOWN_MAX);
}
