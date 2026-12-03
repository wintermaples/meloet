// The table of the command palette. One list of operations made from what the menu bar shows (menus.ts), the
// right-click menus of the selected track and the chosen clip, and the keys of the key list (keyList.ts) that are in no menu.
// Each runs the same way as its menu row or key, so the palette sends the same intents. Does not know the DOM.
//
// For shortcuts the person sets and macros: `id` stays the same between runs and versions (the text key of the row's
// name; a child row adds `/` and its place), `action` is the key's intent when the row goes the same way as a key, `key` is the
// key written now, and `run` does it.

import type { AppState } from "../bridge";
import { keyActionUsable, runKeyAction, songBusy, type KeyDeps } from "./keydown";
import { ACTION_ROWS, labelOf } from "./keyList";
import { shortcutMap, shownKey } from "./shortcuts";
import type { KeyAction, Platform } from "./chords";
import { t, textIn, type TextKey } from "../text";
import { bounceable } from "../features/arrange/bounce";
import { revealTrack } from "../state/reveal.svelte";
import { startClipRename } from "../state/clipName.svelte";
import { macroOperations } from "../features/history/macros";
import { listEntries } from "../parts/menu/contextMenu.svelte";
import { keyNames, type ListEntry } from "../parts/menu/list";
import { TOP_MENUS, topMenus } from "../shell/menu/menus";
import { pickTimeline } from "../state/pick";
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

/** Child lists whose rows are made from the song or the PC (their places change): not in the table. */
const CHANGING_SUBS = new Set<string>(["menu.recentSongs", "menu.muteSets", "menu.macros", "menu.deleteMacro"]);

/** Keys of the key list that are not operations by themselves: they belong to a part with focus, or take a direction or a value. */
const NOT_OPERATIONS = new Set<KeyAction["kind"]>([
  "back",
  "chooserUp",
  "chooserDown",
  "chooserConfirm",
  "shelfStep",
  "shelfConfirm",
  "shelfSample",
  "shelfFavorite",
  "historyStep",
  "historyHome",
  "historyConfirm",
  "nudge",
  "tool",
  "toggleBand",
  "scale",
  "zoom",
  "stepTake",
  "palette",
  // 「再生」 and 「止める」 of the 「再生」 menu.
  "playStop",
]);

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

/** The table. Builds anew from the state each time (rows that cannot be used now are in it too, as in the menus). */
export function paletteOperations(state: AppState, deps: KeyDeps, platform: Platform): Operation[] {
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
      if (e.kind !== "row" || e.action?.kind === "palette") return;
      const id = parent ? `${parent.id}/${i}` : e.id;
      if (!id) return;
      const label = parent ? `${parent.label} ▸ ${e.label}` : e.label;
      const own = [...new Set([...(e.id ? namesOf(e.id) : []), fold(e.label)])];
      const names = parent ? parent.names.flatMap((p) => own.map((n) => p + n)) : own;
      if (e.sub) {
        if (!CHANGING_SUBS.has(id)) fromList(e.sub, where, { id, label, names });
        return;
      }
      if (!e.run) return;
      // A row of the menu bar holds the KeyAction of its operation.
      const action = e.action as KeyAction | undefined;
      add({ id, label, names, where, key: e.key, action, usable: e.usable, checked: e.checked, hint: e.hint, run: e.run });
    });
  };

  topMenus(state, deps, platform, false).forEach((menu, i) => fromList(menu.entries, t(TOP_MENUS[i]!), null));

  // The right-click menu of the selected track (what is not in the 「トラック」 menu).
  const track = state.song.tracks.find((x) => x.id === state.song.playTarget) ?? null;
  const whereTrack = t("palette.whereTrack");
  if (track) {
    fromList(listEntries(trackContextMenu(state, track, true, deps.send, k.shift, [track.id])), whereTrack, null);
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

  // Each macro, by its name (not by its place in 「型を行う ▸」, which changes).
  for (const op of macroOperations(state, busy, deps.send, fold)) add(op);

  // Markers at the play line (the keys K and Alt ← →, taken by the timeline).
  const markers = state.timeline.markers;
  const whereArrange = t("keyList.group.arrange");
  add({
    id: "keyList.addMarker",
    label: t("keyList.addMarker"),
    names: namesOf("keyList.addMarker"),
    where: whereArrange,
    key: t("key.marker"),
    usable: !busy,
    run: () => {
      deps.send({ type: "addMarker", name: t("marker.newName", { count: markers.length + 1 }), tick: null });
      pickTimeline();
    },
  });
  for (const [id, forward, key] of [
    ["palette.nextMarker", true, k.alt(t("key.right"))],
    ["palette.prevMarker", false, k.alt(t("key.left"))],
  ] as const) {
    add({
      id,
      label: t(id),
      names: namesOf(id),
      where: whereArrange,
      key,
      usable: !busy && markers.length > 0,
      run: () => {
        deps.send({ type: "stepMarker", forward });
        pickTimeline();
      },
    });
  }

  // Keys that are in no menu (F2, B, F10).
  const covered = new Set(out.map((op) => op.action?.kind));
  for (const [kind, rows] of Object.entries(ACTION_ROWS) as [KeyAction["kind"], (typeof ACTION_ROWS)[KeyAction["kind"]]][]) {
    if (NOT_OPERATIONS.has(kind) || covered.has(kind) || rows.length !== 1) continue;
    const row = rows[0]!;
    const action = { kind } as KeyAction;
    const label = labelOf(row);
    add({
      id: `keys.${kind}`,
      label,
      names: typeof row.label === "string" ? namesOf(row.label) : [fold(label)],
      where: t(`keyList.group.${row.group}`),
      key: row.keys(k),
      action,
      usable: keyActionUsable(action, deps),
      run: () => void runKeyAction(action, deps),
    });
  }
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
