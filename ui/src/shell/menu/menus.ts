// The menu bar: its menus as lists of operations by id (commands/registry.ts), and the rows made from them. Does not know the
// DOM. The operations are in commands/keyOps.ts (rows that go the same way as a key) and menuOps.ts (the others).

import type { AppState } from "../../bridge";
import type { KeyDeps } from "../../commands/keydown";
import type { Platform } from "../../commands/chords";
import { MENU_KEY_OPS } from "../../commands/keyOps";
import type { KeyNames } from "../../commands/keyList";
import { defineOps, op, opCtx } from "../../commands/registry";
import { chordText, shortcutMap } from "../../commands/shortcuts";
import type { Ctx, Item, Op, OpId } from "../../commands/types";
import { t, type TextKey } from "../../text";
import { keyNames, type ListEntry, type ListRow } from "../../parts/menu/list";
import { MENU_OPS } from "./menuOps";

export { keyNames, type ListEntry, type ListHeading, type ListRow, type ListSeparator } from "../../parts/menu/list";

export interface TopMenu {
  label: string;
  entries: ListEntry[];
}

export const TOP_MENUS = ["menu.file", "menu.edit", "menu.view", "menu.play", "menu.notes", "menu.track", "menu.help"] as const satisfies readonly TextKey[];

const o = (id: OpId): Item => ({ op: id });
const sep: Item = { kind: "separator" };

/** The menus, in TOP_MENUS order. The command palette lists their operations in this order too. */
export const MENU_TREE: readonly (readonly Item[])[] = [
  [
    o("menu.newSong"),
    o("menu.openSong"),
    o("menu.recentSongs"),
    o("menu.save"),
    o("menu.saveAs"),
    o("menu.newSongFromTemplate"),
    o("menu.keepTemplate"),
    o("menu.deleteTemplate"),
    sep,
    o("menu.importAudio"),
    o("menu.importMidi"),
    o("menu.export"),
    o("menu.handoff"),
    o("menu.pack"),
    o("menu.aiRecord"),
    o("menu.audioSettings"),
    sep,
    o("menu.quit"),
  ],
  [
    o("menu.undo"),
    o("menu.redo"),
    sep,
    o("menu.cut"),
    o("menu.copy"),
    o("menu.paste"),
    o("menu.duplicate"),
    o("menu.repeatClips"),
    o("menu.delete"),
    sep,
    o("menu.selectAll"),
    o("menu.splitClip"),
    o("menu.joinClips"),
    sep,
    o("menu.macros"),
    o("menu.makeMacro"),
    o("menu.deleteMacro"),
    sep,
    o("menu.pointForAi"),
    o("menu.clearAiPoint"),
    sep,
    o("menu.fadeOut"),
  ],
  [
    o("menu.goArrange"),
    o("menu.pianoRoll"),
    o("menu.mixer"),
    o("menu.history"),
    o("menu.shelf"),
    o("menu.params"),
    // With the band rows, so 「表示」 keeps its two separators (mock R5-Menus).
    o("menu.palette"),
    sep,
    o("menu.zoomIn"),
    o("menu.zoomOut"),
    o("menu.zoomRowsIn"),
    o("menu.zoomRowsOut"),
    sep,
    o("menu.scale"),
    o("menu.theme"),
    o("menu.language"),
    o("menu.lyricsLane"),
    o("menu.lyricsBig"),
    o("menu.chordsLane"),
    o("menu.noteGlow"),
    o("menu.spectrum"),
  ],
  [
    o("menu.playStart"),
    o("menu.stop"),
    o("menu.record"),
    o("menu.keepPlayed"),
    o("replay.putPlayed"),
    o("menu.toStart"),
    o("menu.loop"),
    o("menu.metronome"),
    o("menu.countIn"),
    o("menu.typedKeys"),
    o("menu.arp"),
  ],
  [o("menu.tools"), o("menu.quantize"), o("menu.unquantize"), o("menu.grid"), o("menu.triplet"), o("menu.scaleLock")],
  [
    o("menu.mute"),
    o("menu.solo"),
    o("menu.arm"),
    o("menu.muteSets"),
    o("menu.mixSnapshots"),
    sep,
    o("menu.nextTake"),
    o("menu.prevTake"),
    o("menu.deleteTake"),
    o("menu.deleteOtherTakes"),
    sep,
    o("menu.addKeysTrack"),
    o("menu.addVocalTrack"),
    o("menu.addTrackFromTemplate"),
    o("menu.renameTrack"),
    o("menu.trackColor"),
    o("menu.moveTrackUp"),
    o("menu.moveTrackDown"),
    sep,
    o("menu.deleteTrack"),
  ],
  [o("menu.keyList"), o("menu.userGuide"), sep, o("menu.about")],
];

function defined(): Map<OpId, Op> {
  const all = new Map<OpId, Op>();
  for (const x of [...MENU_KEY_OPS, ...MENU_OPS]) {
    // A row's id is the text key of its name (ListRow.id).
    if (x.id !== x.label) throw new Error(`the menu row ${x.id} is not named by its id`);
    all.set(x.id, x);
  }
  return all;
}

TOP_MENUS.forEach((menu, i) =>
  defineOps(menu, () => {
    const all = defined();
    return MENU_TREE[i]!.flatMap((e) => {
      if (!("op" in e)) return [];
      const found = all.get(e.op);
      if (!found) throw new Error(`the menu ${menu} names no operation ${e.op}`);
      return [found];
    });
  }),
);

function rowOf(x: Op, c: Ctx, k: KeyNames): ListRow {
  const hint = x.hint?.(c);
  return {
    kind: "row",
    label: t(x.label),
    id: x.label,
    action: x.action,
    key: x.key?.(k, c),
    usable: x.usable(c),
    checked: x.checked?.(c),
    run: x.run && (() => x.run!(c)),
    hint: hint && t(hint),
    sub: x.items?.(c),
  };
}

/** Builds the menus. Sends to deps.send. setKeys: rows show the keys set in 「キーの一覧」. */
export function topMenus(state: AppState, deps: KeyDeps, platform: Platform, setKeys = true): TopMenu[] {
  const c = opCtx(state, deps, platform);
  const k = keyNames(platform);
  const set = shortcutMap(setKeys ? state.workspace.shortcuts : []);
  return MENU_TREE.map((items, i) => {
    const entries = items.map((e): ListEntry => ("op" in e ? rowOf(op(e.op), c, k) : e));
    return { label: t(TOP_MENUS[i]!), entries: set.size === 0 ? entries : withSetKeys(entries, set, platform, null) };
  });
}

/**
 * The keys set in 「キーの一覧」 written on their rows (ids as the command palette gives them, commands/palette.ts). Of a
 * `changing` list only the rows that are there whatever the data have such an id, so a key kept under one of its places is
 * not written.
 */
function withSetKeys(entries: ListEntry[], set: Map<string, string>, platform: Platform, parent: string | null, changing = false): ListEntry[] {
  return entries.map((e, i) => {
    if (e.kind !== "row" || (changing && e.place === undefined)) return e;
    const id = parent ? `${parent}/${e.place ?? i}` : e.id;
    if (!id) return e;
    if (e.sub) return { ...e, sub: withSetKeys(e.sub, set, platform, id, parent === null && op(id).changing === true) };
    const chord = set.get(id);
    return chord !== undefined && (e.action || !e.key) ? { ...e, key: chordText(chord, platform) } : e;
  });
}
