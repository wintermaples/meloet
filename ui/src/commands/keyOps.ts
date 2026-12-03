// The key actions of chords.ts as operations (types.ts). Each checks and runs the way its key does: keyActionUsable and
// runKeyAction in keydown.ts. The menu bar puts those of its rows in its menus (shell/menu/menus.ts); the keys that are in no
// menu (with the markers' keys, which the timeline takes) are the section "keys". Does not know the DOM.

import type { AppState, Band, Command } from "../bridge";
import { t, type TextKey } from "../text";
import { pickTimeline } from "../state/pick";
import { prView } from "../state/view.svelte";
import type { KeyAction } from "./chords";
import { arrangeDeleteUsable, keyActionUsable, pianoRollOpen, runKeyAction, songBusy } from "./keydown";
import type { KeyNames } from "./keyList";
import { defineOps, once } from "./registry";
import type { Ctx, Op, OpId } from "./types";

interface More {
  /** When the id is not the name's text key. */
  id?: OpId;
  usable?: (c: Ctx) => boolean;
  checked?: (c: Ctx) => boolean;
  /** To the piano roll when it is open, whatever was pressed last (the 「ノート」 menu). */
  toPianoRoll?: boolean;
  palette?: boolean;
}

/** An operation that goes the same way as its key. Its id is its name's text key unless more.id says otherwise. */
export function keyOp(label: TextKey, where: TextKey, action: KeyAction, key: (k: KeyNames) => string, more: More = {}): Op {
  const toPianoRoll = more.toPianoRoll ?? false;
  return {
    id: more.id ?? label,
    label,
    where,
    action,
    key,
    palette: more.palette,
    usable: more.usable ?? ((c) => keyActionUsable(action, c.look, toPianoRoll)),
    checked: more.checked,
    run: (c) => void runKeyAction(action, c.deps, toPianoRoll),
  };
}

/** Counting in or recording. */
export const busy = (c: Ctx): boolean => songBusy(c.state);

const bandOpen = (state: AppState, band: Band) => {
  const layout = state.workspace.layout;
  return layout.lower.some((l) => l.band === band) || layout.rightOpen.includes(band);
};

const clipOf = (c: Ctx) => {
  const id = c.state.arrange.selectedClip;
  return id === null ? null : (c.state.song.tracks.flatMap((x) => x.clips).find((x) => x.id === id) ?? null);
};
/** The clip chosen last. */
export const chosenClip = (c: Ctx) => once(c, clipOf);

/** Next and previous take: the chosen clip has two takes or more. */
export function canStepTake(c: Ctx): boolean {
  const clip = chosenClip(c);
  return clip !== null && clip.takes >= 2 && !busy(c);
}

/** The selected track. */
export const target = (c: Ctx) => c.state.song.tracks.find((x) => x.id === c.state.song.playTarget) ?? null;

const file = (): Op[] => [
  keyOp("menu.newSong", "menu.file", { kind: "newSong" }, (k) => k.mod(t("key.newSong"))),
  keyOp("menu.openSong", "menu.file", { kind: "openSong" }, (k) => k.mod(t("key.openSong"))),
  keyOp("menu.save", "menu.file", { kind: "saveSong" }, (k) => k.mod(t("key.saveSong"))),
  keyOp("menu.saveAs", "menu.file", { kind: "saveSongAs" }, (k) => k.modShift(t("key.saveSong"))),
  keyOp("menu.export", "menu.file", { kind: "export" }, (k) => k.modShift(t("key.export"))),
  keyOp("menu.audioSettings", "menu.file", { kind: "audioSettings" }, (k) => k.mod(t("key.audioSettings"))),
  keyOp("menu.quit", "menu.file", { kind: "quit" }, (k) => k.mod(t("key.quit"))),
];

const edit = (): Op[] => [
  keyOp("menu.undo", "menu.edit", { kind: "undo" }, (k) => k.mod(t("key.undo")), { usable: (c) => c.state.song.undoCount > 0 && !busy(c) }),
  keyOp("menu.redo", "menu.edit", { kind: "redo" }, (k) => k.modShift(t("key.undo")), { usable: (c) => c.state.song.redoCount > 0 && !busy(c) }),
  keyOp("menu.cut", "menu.edit", { kind: "cut" }, (k) => k.mod(t("key.cut"))),
  keyOp("menu.copy", "menu.edit", { kind: "copy" }, (k) => k.mod(t("key.copy"))),
  keyOp("menu.paste", "menu.edit", { kind: "paste" }, (k) => k.mod(t("key.paste"))),
  keyOp("menu.duplicate", "menu.edit", { kind: "duplicate" }, (k) => k.mod(t("key.duplicate"))),
  keyOp("menu.repeatClips", "menu.edit", { kind: "repeatClips" }, (k) => k.mod(t("key.repeatClips"))),
  // Like the key, to whichever of the piano roll and the arrange the keys go to.
  keyOp("menu.delete", "menu.edit", { kind: "deleteSelected" }, () => t("key.delete"), {
    usable: (c) =>
      pianoRollOpen(c.state) && prView.focus === "pianoRoll" ? keyActionUsable({ kind: "deleteSelected" }, c.look) : arrangeDeleteUsable(c.state),
  }),
  keyOp("menu.selectAll", "menu.edit", { kind: "selectAll" }, (k) => k.mod(t("key.selectAll"))),
  keyOp("menu.splitClip", "menu.edit", { kind: "splitClips" }, () => t("key.split")),
  keyOp("menu.joinClips", "menu.edit", { kind: "joinClips" }, (k) => k.mod(t("key.join"))),
];

const view = (): Op[] => [
  keyOp("menu.goArrange", "menu.view", { kind: "arrange" }, () => t("key.arrange")),
  // Band rows show whether the band is open with the mark on the left (spec 3).
  keyOp("menu.pianoRoll", "menu.view", { kind: "toggleBand", band: "pianoRoll" }, () => t("key.pianoRoll"), { checked: (c) => bandOpen(c.state, "pianoRoll") }),
  keyOp("menu.mixer", "menu.view", { kind: "toggleBand", band: "mixer" }, () => t("key.mixer"), { checked: (c) => bandOpen(c.state, "mixer") }),
  keyOp("menu.history", "menu.view", { kind: "toggleBand", band: "history" }, () => t("key.history"), { checked: (c) => bandOpen(c.state, "history") }),
  keyOp("menu.shelf", "menu.view", { kind: "toggleBand", band: "shelf" }, () => t("key.shelf"), { checked: (c) => bandOpen(c.state, "shelf") }),
  keyOp("menu.params", "menu.view", { kind: "toggleBand", band: "params" }, () => t("key.params"), { checked: (c) => bandOpen(c.state, "params") }),
  // The palette does not list its own row (7-readings F1).
  keyOp("menu.palette", "menu.view", { kind: "palette" }, (k) => k.modShift(t("key.palette")), { palette: false }),
  keyOp("menu.zoomIn", "menu.view", { kind: "zoom", delta: 1 }, (k) => k.mod(t("key.zoomIn"))),
  keyOp("menu.zoomOut", "menu.view", { kind: "zoom", delta: -1 }, (k) => k.mod(t("key.zoomOut"))),
];

const play = (): Op[] => [
  keyOp("menu.record", "menu.play", { kind: "record" }, () => t("key.record")),
  keyOp("menu.keepPlayed", "menu.play", { kind: "keepPlayed" }, (k) => k.shift(t("key.keepLast")), { usable: (c) => c.state.transport.canKeepPlayed }),
  keyOp("menu.toStart", "menu.play", { kind: "toStart" }, () => t("key.toStart")),
  keyOp("menu.loop", "menu.play", { kind: "loop" }, () => t("key.loop"), { usable: (c) => !busy(c), checked: (c) => c.state.song.loopOn }),
  keyOp("menu.metronome", "menu.play", { kind: "metronome" }, () => t("key.metronome"), { checked: (c) => c.state.transport.metronome }),
  keyOp("menu.typedKeys", "menu.play", { kind: "typedKeys" }, (k) => k.mod(t("key.playByKeys")), { checked: (c) => c.state.keyboards.typedKeys }),
];

const notes = (): Op[] => [keyOp("menu.quantize", "menu.notes", { kind: "quantize" }, () => t("key.quantize"), { toPianoRoll: true })];

const track = (): Op[] => [
  keyOp("menu.mute", "menu.track", { kind: "trackMute" }, (k) => k.shift(t("key.mute")), { checked: (c) => target(c)?.muted ?? false }),
  keyOp("menu.solo", "menu.track", { kind: "trackSolo" }, (k) => k.shift(t("key.solo")), { checked: (c) => target(c)?.soloed ?? false }),
  keyOp("menu.nextTake", "menu.track", { kind: "stepTake", delta: 1 }, () => t("key.take"), { usable: canStepTake }),
  keyOp("menu.prevTake", "menu.track", { kind: "stepTake", delta: -1 }, (k) => k.shift(t("key.take")), { usable: canStepTake }),
];

/** Markers at the play line: the keys K and Alt ← →, which the timeline takes. */
function marker(id: TextKey, key: (k: KeyNames) => string, usable: (c: Ctx) => boolean, command: (c: Ctx) => Command): Op {
  return {
    id,
    label: id,
    where: "keyList.group.arrange",
    key,
    usable,
    run: (c) => {
      c.deps.send(command(c));
      pickTimeline();
    },
  };
}

const markersUsable = (c: Ctx) => !busy(c) && c.state.timeline.markers.length > 0;

/** Keys that are in no menu (spec 4 rows of one operation). */
const keys = (): Op[] => [
  marker(
    "keyList.addMarker",
    () => t("key.marker"),
    (c) => !busy(c),
    (c) => ({ type: "addMarker", name: t("marker.newName", { count: c.state.timeline.markers.length + 1 }), tick: null }),
  ),
  marker("palette.nextMarker", (k) => k.alt(t("key.right")), markersUsable, () => ({ type: "stepMarker", forward: true })),
  marker("palette.prevMarker", (k) => k.alt(t("key.left")), markersUsable, () => ({ type: "stepMarker", forward: false })),
  keyOp("keyList.renameTrack", "keyList.group.arrange", { kind: "renameTrack" }, () => t("key.renameTrack"), { id: "keys.renameTrack" }),
  keyOp("keyList.bypass", "keyList.group.mixer", { kind: "bypass" }, () => t("key.bypass"), { id: "keys.bypass" }),
  keyOp("keyList.menuBar", "keyList.group.view", { kind: "menuBar" }, () => t("key.f10"), { id: "keys.menuBar" }),
];

/** The key actions that are rows of the menu bar. */
export const MENU_KEY_OPS: readonly Op[] = [...file(), ...edit(), ...view(), ...play(), ...notes(), ...track()];

defineOps("keys", keys);
