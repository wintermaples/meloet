// The table of the key list dialog (round 12 G1): docs/spec/4-keys.md as (group, wording, keys).
// Every KeyAction kind has an entry, so a key added to keys.ts without a row here fails the type check.
// Does not know the DOM.

import type { Shortcut } from "../bridge";
import type { keyNames } from "../components/menu/menus";
import type { Operation } from "../components/palette/operations";
import { t, type TextKey } from "../text";
import type { KeyAction, Platform } from "./keys";
import { settable, shortcutMap, chordText } from "./shortcuts";

export type KeyNames = ReturnType<typeof keyNames>;

export const KEY_GROUPS = ["file", "play", "bands", "arrange", "pianoRoll", "mixer", "view"] as const;
export type KeyGroup = (typeof KEY_GROUPS)[number];
/** The groups of the dialog: spec 4's, then (round 14 F2) the operations that are on no row of spec 4. */
export type ShownGroupId = KeyGroup | "others";

export interface KeyRow {
  group: KeyGroup;
  /** Several keys are shown joined with 「 ／ 」. */
  label: TextKey | readonly TextKey[];
  keys: (k: KeyNames) => string;
  /** The command palette's id of the one operation the row is (operations.ts): its key can be set (round 14 F2). */
  id?: string;
}

const or = (...parts: string[]) => parts.join(t("keyList.or"));
const both = (...keys: TextKey[]) => keys.map((key) => t(key)).join(" ");
const row = (group: KeyGroup, label: KeyRow["label"], keys: KeyRow["keys"], id?: string): KeyRow => ({ group, label, keys, id });
/** Cut, copy, paste and the like go to whichever of the arrange and the piano roll was pressed last: listed in both. */
const inBoth = (label: TextKey, keys: KeyRow["keys"]): KeyRow[] => [row("arrange", label, keys, label), row("pianoRoll", label, keys, label)];

/** The keys of keys.ts. An empty list is a key that is not shown (the output chooser's keys live in its own hint). */
export const ACTION_ROWS: Record<KeyAction["kind"], readonly KeyRow[]> = {
  newSong: [row("file", "menu.newSong", (k) => k.mod(t("key.newSong")), "menu.newSong")],
  openSong: [row("file", "menu.openSong", (k) => k.mod(t("key.openSong")), "menu.openSong")],
  saveSong: [row("file", "menu.save", (k) => k.mod(t("key.saveSong")), "menu.save")],
  saveSongAs: [row("file", "menu.saveAs", (k) => k.modShift(t("key.saveSong")), "menu.saveAs")],
  export: [row("file", "menu.export", (k) => k.modShift(t("key.export")), "menu.export")],
  audioSettings: [row("file", "menu.audioSettings", (k) => k.mod(t("key.audioSettings")), "menu.audioSettings")],
  undo: [row("file", "menu.undo", (k) => k.mod(t("key.undo")), "menu.undo")],
  redo: [row("file", "menu.redo", (k) => k.modShift(t("key.undo")), "menu.redo")],
  quit: [row("file", "menu.quit", (k) => k.mod(t("key.quit")), "menu.quit")],

  playStop: [row("play", "keyList.playStop", () => t("key.playStop"))],
  record: [row("play", "menu.record", () => t("key.record"), "menu.record")],
  keepPlayed: [row("play", "keyList.keepLast", (k) => k.shift(t("key.keepLast")), "menu.keepPlayed")],
  typedKeys: [row("play", "keyList.playByKeys", (k) => k.mod(t("key.playByKeys")), "menu.typedKeys")],
  toStart: [row("play", "menu.toStart", () => t("key.toStart"), "menu.toStart")],
  loop: [row("play", "menu.loop", () => t("key.loop"), "menu.loop")],
  metronome: [row("play", "menu.metronome", () => t("key.metronome"), "menu.metronome")],

  arrange: [row("bands", "menu.goArrange", () => t("key.arrange"), "menu.goArrange")],
  toggleBand: [
    row("bands", "menu.pianoRoll", () => t("key.pianoRoll"), "menu.pianoRoll"),
    row("bands", "menu.mixer", () => t("key.mixer"), "menu.mixer"),
    row("bands", "menu.history", () => t("key.history"), "menu.history"),
    row("bands", "menu.shelf", () => t("key.shelf"), "menu.shelf"),
    row("bands", "menu.params", () => t("key.params"), "menu.params"),
  ],
  back: [row("bands", "keyList.back", () => t("key.esc"))],
  shelfStep: [row("bands", "keyList.shelfStep", () => both("key.up", "key.down"))],
  shelfConfirm: [row("bands", "keyList.shelfConfirm", () => t("key.enter"))],
  shelfSample: [row("bands", "keyList.shelfSample", () => t("key.playStop"))],
  shelfFavorite: [row("bands", "keyList.shelfFavorite", () => t("key.favorite"))],
  historyStep: [row("bands", "keyList.historyStep", () => both("key.up", "key.down"))],
  historyHome: [row("bands", "keyList.historyHome", () => t("key.toStart"))],
  historyConfirm: [row("bands", "keyList.historyConfirm", () => t("key.enter"))],
  chooserUp: [],
  chooserDown: [],
  chooserConfirm: [],

  splitClips: [row("arrange", "menu.splitClip", () => t("key.split"), "menu.splitClip")],
  joinClips: [row("arrange", "menu.joinClips", (k) => k.mod(t("key.join")), "menu.joinClips")],
  repeatClips: [row("arrange", "keyList.repeatClips", (k) => k.mod(t("key.repeatClips")), "menu.repeatClips")],
  stepTake: [
    row("arrange", "menu.nextTake", () => t("key.take"), "menu.nextTake"),
    row("arrange", "menu.prevTake", (k) => k.shift(t("key.take")), "menu.prevTake"),
  ],
  trackMute: [row("arrange", "menu.mute", (k) => k.shift(t("key.mute")), "menu.mute")],
  trackSolo: [row("arrange", "menu.solo", (k) => k.shift(t("key.solo")), "menu.solo")],
  renameTrack: [row("arrange", "keyList.renameTrack", () => t("key.renameTrack"), "keys.renameTrack")],

  tool: [row("pianoRoll", "keyList.tools", () => or(t("key.toolSelect"), t("key.toolDraw"), t("key.toolErase")))],
  nudge: [
    row("pianoRoll", "keyList.nudgeKeys", (k) => or(both("key.up", "key.down"), k.shift(both("key.up", "key.down")))),
    row("pianoRoll", "keyList.nudgeSteps", () => both("key.left", "key.right")),
  ],
  quantize: [row("pianoRoll", "keyList.quantize", () => t("key.quantize"), "menu.quantize")],

  cut: inBoth("menu.cut", (k) => k.mod(t("key.cut"))),
  copy: inBoth("menu.copy", (k) => k.mod(t("key.copy"))),
  paste: inBoth("menu.paste", (k) => k.mod(t("key.paste"))),
  duplicate: inBoth("menu.duplicate", (k) => k.mod(t("key.duplicate"))),
  selectAll: inBoth("menu.selectAll", (k) => k.mod(t("key.selectAll"))),
  deleteSelected: inBoth("menu.delete", () => t("key.delete")),

  bypass: [row("mixer", "keyList.bypass", () => t("key.bypass"), "keys.bypass")],

  zoom: [
    row("view", "menu.zoomIn", (k) => k.mod(t("key.zoomIn")), "menu.zoomIn"),
    row("view", "menu.zoomOut", (k) => k.mod(t("key.zoomOut")), "menu.zoomOut"),
  ],
  scale: [row("view", "menu.scale", (k) => or(k.modAlt("1"), "2"))],
  menuBar: [row("view", "keyList.menuBar", () => t("key.f10"), "keys.menuBar")],
  palette: [row("view", "menu.palette", (k) => k.modShift(t("key.palette")))],
};

/** Keys spec 4 lists that are taken outside keys.ts (the timeline, the mixer, the parameters panel, drags, boxes, windows and dialogs). */
export const OTHER_ROWS: readonly KeyRow[] = [
  row("file", "keyList.closeExported", () => or(t("key.esc"), t("key.enter"))),
  row("play", "keyList.metronome", () => or(both("key.left", "key.right"), both("key.playStop", "key.enter"))),
  row("arrange", "keyList.addMarker", () => t("key.marker")),
  row("arrange", "keyList.stepMarker", (k) => or(k.alt(t("key.right")), k.alt(t("key.left")))),
  row("arrange", "keyList.renameMarker", () => t("key.renameTrack")),
  row("arrange", "keyList.deletePoints", () => t("key.delete")),
  row("arrange", "keyList.tempoBox", (k) => or(both("key.up", "key.down"), k.shift(both("key.up", "key.down")))),
  row("arrange", "keyList.dragCopy", (k) => k.alt(both("key.plus", "key.drag"))),
  row("arrange", "keyList.dragFree", (k) => k.shift(both("key.plus", "key.drag"))),
  row("arrange", "keyList.dragCancel", () => t("key.esc")),
  row("pianoRoll", "keyList.noteList", () => or(t("key.enter"), t("key.tab"))),
  row("mixer", "keyList.removeInsert", () => t("key.delete")),
  row("mixer", "keyList.fader", (k) => or(both("key.up", "key.down"), k.shift(both("key.up", "key.down")))),
  row("mixer", "keyList.pan", (k) => or(both("key.left", "key.right"), k.shift(both("key.left", "key.right")))),
  row("mixer", "keyList.mixHome", () => t("key.toStart")),
  row("mixer", "keyList.mixType", () => t("key.enter")),
  row("mixer", "keyList.paramStep", () => both("key.up", "key.down")),
  row("mixer", "keyList.paramMove", (k) => or(both("key.left", "key.right"), k.shift(both("key.left", "key.right")))),
  row("mixer", "keyList.paramType", () => t("key.enter")),
  row("mixer", "keyList.paramFind", (k) => k.mod(t("key.find"))),
  row("view", ["menu.zoomRowsIn", "menu.zoomRowsOut"], (k) => k.modShift(both("key.plus", "key.wheel"))),
  row("view", "keyList.focus", (k) => or(t("key.tab"), k.shift(t("key.tab")))),
];

export interface ShownRow {
  label: string;
  keys: string;
  /** Round 14 F2: the operation whose key the row sets (only when the dialog can set keys). */
  op?: Operation;
  /** A key the person set is shown (「はじめに戻す」 is offered). */
  set?: boolean;
  /** Thin text after the name in 「そのほかの操作」: the menu, or the part it acts on (as in the command palette). */
  where?: string;
}
export interface ShownGroup {
  group: ShownGroupId;
  label: string;
  rows: ShownRow[];
}

/** What the dialog needs to set keys (round 14 F2): the command palette's table and the keys set. */
export interface KeyEditing {
  ops: readonly Operation[];
  shortcuts: readonly Shortcut[];
  platform: Platform;
}

export function labelOf(r: KeyRow): string {
  return typeof r.label === "string" ? t(r.label) : or(...r.label.map((key) => t(key)));
}

/**
 * The groups in KEY_GROUPS order, rows in table order, with the words written out. query filters by the label, the keys
 * and the group name (case does not matter); a group whose name matches shows all its rows. Groups left empty are dropped.
 */
export function keyListGroups(names: KeyNames, query = "", editing?: KeyEditing): ShownGroup[] {
  const all = [...Object.values(ACTION_ROWS).flat(), ...OTHER_ROWS];
  const q = query.trim().toLowerCase();
  const has = (text: string) => text.toLowerCase().includes(q);
  const set = shortcutMap(editing?.shortcuts ?? []);
  const opOf = (id: string | undefined) => (id === undefined ? undefined : editing?.ops.find((o) => o.id === id && settable(o)));
  const shown = (label: string, keys: string, op: Operation | undefined): ShownRow => {
    const chord = op ? set.get(op.id) : undefined;
    return chord !== undefined && editing ? { label, keys: chordText(chord, editing.platform), op, set: true } : { label, keys, op };
  };
  const filtered = (label: string, rows: ShownRow[]) => (q === "" || has(label) ? rows : rows.filter((r) => has(r.label) || has(r.keys)));
  const groups: ShownGroup[] = KEY_GROUPS.map((group) => {
    const label = t(`keyList.group.${group}`);
    const rows = all.filter((r) => r.group === group).map((r) => shown(labelOf(r), r.keys(names), opOf(r.id)));
    return { group, label, rows: filtered(label, rows) };
  });
  if (editing) {
    const onRows = new Set(all.map((r) => r.id));
    const label = t("keyList.group.others");
    const rows = (editing.ops.filter((o) => settable(o) && !onRows.has(o.id)))
      .map((o) => ({ ...shown(o.label, o.defaultKey ?? "", o), where: o.where }));
    groups.push({ group: "others", label, rows: filtered(label, rows) });
  }
  return groups.filter((g) => g.rows.length > 0);
}
