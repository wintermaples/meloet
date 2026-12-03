// The operations of the menu bar's rows that are not key actions (those are in commands/keyOps.ts): their own usable and run,
// and the ▸ lists. menus.ts puts them in its menus. Does not know the DOM.

import { LANGUAGES, SCALE_MODES, type AppState, type Command } from "../../bridge";
import { THEME_IDS } from "../../design/themes";
import { SCALES } from "../../design/tokens";
import { keyActionUsable, pianoRollOpen, runKeyAction } from "../../commands/keydown";
import { busy, canStepTake, chosenClip, target } from "../../commands/keyOps";
import type { KeyNames } from "../../commands/keyList";
import { once } from "../../commands/registry";
import type { Ctx, Op } from "../../commands/types";
import { t, type TextKey } from "../../text";
import { gridText, pitchClassName, scaleModeName } from "../../model/format";
import { GRID_DIVISIONS, indexesOf } from "../../model/notes";
import { shown } from "../../state/shown.svelte";
import { shownFor } from "../../model/shownNotes";
import { prView, zoomRowsBy } from "../../state/view.svelte";
import { about, openAbout } from "../../state/about.svelte";
import { exportedOpen } from "../../features/export";
import { keyList, openKeyList } from "../../features/help";
import { trackRows, addTrackRows, belowMenuBar, deleteRows, newSongRows, openTemplateBox } from "../../features/tracks";
import { armCommand, armOn } from "../../parts/keysIn";
import { openShelf } from "../../features/shelf";
import { openFadeBox } from "../../state/fadeBox.svelte";
import { arpTarget, arpToggle } from "../../features/input";
import { muteSetEntries, mixSnapshotEntries } from "../../features/mixer";
import { listEntries, type MenuRow } from "../../parts/menu/contextMenu.svelte";
import { keyNames, type ListEntry, type ListRow } from "../../parts/menu/list";
import { macroDeleteRows, macroRunRows } from "../../features/history";
import { startMacroPick } from "../../state/macroPick.svelte";
import { aiPointUsable, openAiPointBox } from "../../features/ai";

interface More {
  checked?: (c: Ctx) => boolean;
  hint?: (c: Ctx) => TextKey | undefined;
  key?: (k: KeyNames) => string;
  items?: (c: Ctx) => ListEntry[];
  changing?: boolean;
}

/** The operations of one menu: each named by its id, the text key of its name. */
const rowsOf =
  (where: TextKey) =>
  (id: TextKey, usable: (c: Ctx) => boolean, run?: (c: Ctx) => void, more: More = {}): Op => ({ id, label: id, where, usable, run, ...more });

const always = () => true;
const send = (c: Ctx, command: Command) => () => c.deps.send(command);
const choice = (label: string, checked: boolean, usable: boolean, run: () => void, key?: string): ListRow => ({
  kind: "row",
  label,
  key,
  usable,
  checked,
  run,
});

/** 「AI の手伝いの記録…」 opens while no dialog is in front. */
function aiRecordUsable(state: AppState): boolean {
  const w = state.workspace;
  return (
    !w.songDialog &&
    !w.settings &&
    !w.midiAsk &&
    !state.plugins.stoppedOpen &&
    state.export.dialog === null &&
    exportedOpen(state) === null &&
    !about.open &&
    !keyList.open &&
    !state.aiHelp.record
  );
}

/** The id of the selected track if it is a vocal track. */
function vocalTarget(state: AppState): number | null {
  const track = state.song.tracks.find((x) => x.id === state.song.playTarget);
  return track?.kind.kind === "vocal" ? track.id : null;
}

/** 「最近ひらいた曲 ▸」: newest first, then 「一覧を消す」; only a disabled 「まだありません」 when there are none. */
function recentRows(c: Ctx): ListEntry[] {
  const state = c.state;
  if (state.recent.length === 0) return [{ kind: "row", label: t("menu.noRecent"), usable: false }];
  const canOpen = keyActionUsable({ kind: "openSong" }, c.look);
  return [
    ...state.recent.map((r): ListRow => ({ kind: "row", label: r.name, detail: r.place, usable: canOpen, run: send(c, { type: "openRecent", id: r.id }) })),
    { kind: "separator" },
    { kind: "row", label: t("menu.clearRecent"), usable: true, run: send(c, { type: "clearRecent" }) },
  ];
}

const exportable = (c: Ctx) => keyActionUsable({ kind: "export" }, c.look) && c.state.song.tracks.length > 0;

const file = rowsOf("menu.file");
const fileOps: Op[] = [
  file("menu.recentSongs", always, undefined, { items: recentRows, changing: true }),
  // 「雛形から新しい曲 ▸」 goes as 「新しい曲」 (core asks first about what is unsaved); keeping and deleting are no steps.
  file("menu.newSongFromTemplate", always, undefined, {
    items: (c) => newSongRows(c.state, keyActionUsable({ kind: "newSong" }, c.look), c.deps.send),
    changing: true,
  }),
  file("menu.keepTemplate", always, (c) => openTemplateBox({ kind: "song" }, c.state.song.name, belowMenuBar())),
  file("menu.deleteTemplate", always, undefined, { items: (c) => deleteRows(c.state, c.deps.send), changing: true }),
  // At the play line of the selected vocal track, or a new vocal track if none (spec 3 29-A; Rust decides).
  file("menu.importAudio", (c) => !busy(c), (c) => c.deps.send({ type: "importAudio", track: vocalTarget(c.state) })),
  // New keys tracks from bar 1 (Rust decides, and asks about the file's tempo).
  file("menu.importMidi", (c) => !busy(c), (c) => c.deps.send({ type: "importMidi" })),
  // The export dialog with 「範囲」 at 「ほかのソフトへ渡す」, when 「書き出し…」 can open.
  file("menu.handoff", exportable, (c) => c.deps.send({ type: "openHandoff" })),
  // The same dialog at 「箱に詰める」.
  file("menu.pack", exportable, (c) => c.deps.send({ type: "openPack" })),
  // Read only; not over another dialog (so the Esc order stays single).
  file("menu.aiRecord", (c) => aiRecordUsable(c.state), (c) => c.deps.send({ type: "openAiRecord" })),
];

const aiHint = (c: Ctx): TextKey | undefined => (aiPointUsable(c.state) ? undefined : "aiPoint.needsLink");

const edit = rowsOf("menu.edit");
const editOps: Op[] = [
  // Macros made from the history. 「履歴から型にする…」 opens the history band with its picker on.
  edit("menu.macros", always, undefined, { items: (c) => macroRunRows(c.state, busy(c), c.deps.send), changing: true }),
  edit(
    "menu.makeMacro",
    (c) => c.state.history.total > 0,
    (c) => {
      if (!c.state.workspace.layout.lower.some((l) => l.band === "history")) c.deps.send({ type: "toggleBand", band: "history" });
      startMacroPick();
    },
  ),
  edit("menu.deleteMacro", always, undefined, { items: (c) => macroDeleteRows(c.state, c.deps.send), changing: true }),
  // No steps; only while the AI link is on. The box opens under the menu bar.
  edit("menu.pointForAi", (c) => aiPointUsable(c.state), (c) => openAiPointBox(c.state, belowMenuBar()), { hint: aiHint }),
  edit(
    "menu.clearAiPoint",
    (c) => aiPointUsable(c.state) && c.state.workspace.aiPoint !== null,
    (c) => c.deps.send({ type: "clearAiPoint" }),
    { hint: aiHint },
  ),
  // Opens the box of bars on the ruler at the song's end; not in the arrange's overview, where the ruler is not the song's.
  edit("menu.fadeOut", (c) => !busy(c) && !c.state.workspace.layout.arrangeOverview, () => openFadeBox()),
];

const view = rowsOf("menu.view");
/** A setting of the workspace that the row turns on and off. Settings, not steps; usable while recording. */
const toggle = (id: TextKey, on: (s: AppState["workspace"]) => boolean, command: (on: boolean) => Command): Op =>
  view(id, always, (c) => c.deps.send(command(!on(c.state.workspace))), { checked: (c) => on(c.state.workspace) });
const viewOps: Op[] = [
  view("menu.zoomRowsIn", (c) => pianoRollOpen(c.state), () => void zoomRowsBy(1)),
  view("menu.zoomRowsOut", (c) => pianoRollOpen(c.state), () => void zoomRowsBy(-1)),
  view("menu.scale", always, undefined, {
    items: (c) => {
      const k = keyNames(c.platform);
      const unfit = c.state.workspace.unfitScales;
      return SCALES.map((s, i) => {
        const fits = !unfit.includes(s);
        const row = choice(t("status.scale", { scale: s }), s === c.state.workspace.scale, fits, send(c, { type: "setScale", percent: s }), k.modAlt(String(i + 1)));
        return fits ? row : { ...row, hint: t("msg.scaleDoesNotFit") };
      });
    },
  }),
  view("menu.theme", always, undefined, {
    items: (c) => THEME_IDS.map((id) => choice(t(`theme.${id}`), id === c.state.workspace.theme, true, send(c, { type: "setTheme", theme: id }))),
  }),
  // Choosing loads the page again in that language (not while counting in or recording).
  view("menu.language", (c) => !busy(c), undefined, {
    items: (c) => LANGUAGES.map((l) => choice(t(`language.${l}`), l === c.state.workspace.language, !busy(c), send(c, { type: "setLanguage", language: l }))),
  }),
  // Before the note glow and the spectrum, which stays last.
  toggle("menu.lyricsLane", (w) => w.lyricsLane, (on) => ({ type: "setLyricsLane", on })),
  toggle("menu.lyricsBig", (w) => w.lyricsBig, (on) => ({ type: "setLyricsBig", on })),
  toggle("menu.chordsLane", (w) => w.chordsLane, (on) => ({ type: "setChordsLane", on })),
  toggle("menu.noteGlow", (w) => w.noteGlow, (on) => ({ type: "setNoteGlow", on })),
  // The bars left of 「マスター」 in the top band.
  toggle("menu.spectrum", (w) => w.spectrum, (on) => ({ type: "setSpectrum", on })),
];

const counting = (c: Ctx) => c.state.transport.state === "countIn";

const play = rowsOf("menu.play");
const playOps: Op[] = [
  play("menu.playStart", (c) => c.state.transport.state === "stopped" && c.state.transport.canPlay, (c) => c.deps.send({ type: "playStop" }), {
    key: () => t("key.playStop"),
  }),
  play("menu.stop", (c) => c.state.transport.state !== "stopped", (c) => c.deps.send({ type: "playStop" }), { key: () => t("key.playStop") }),
  play("replay.putPlayed", (c) => c.state.transport.replay.canPutPlayed && !busy(c), (c) => c.deps.send({ type: "replayPlayed" })),
  play("menu.countIn", (c) => !counting(c), undefined, {
    items: (c) =>
      [0, 1, 2].map((bars) =>
        choice(
          bars === 0 ? t("transport.countInNone") : t("transport.countInBars", { bars }),
          bars === c.state.transport.countInBars,
          !counting(c),
          send(c, { type: "setCountIn", bars }),
        ),
      ),
  }),
  // The same as 「アルペジオ」 of the input meter, which has no room in small windows.
  play(
    "menu.arp",
    (c) => arpToggle(c.state) !== null,
    (c) => {
      const command = arpToggle(c.state);
      if (command) c.deps.send(command);
    },
    { checked: (c) => arpTarget(c.state)?.arp.on ?? false },
  ),
];

/** The notes the piano roll shows, and those chosen of them. */
function shownNotes(c: Ctx) {
  const pr = c.state.pianoRoll;
  const notesShown = c.deps.pianoRoll ? c.deps.pianoRoll() : shownFor(shown.take, shown.takeClip);
  const take = notesShown?.take ?? null;
  const live = pianoRollOpen(c.state) && take !== null && pr.take === take.id;
  const selected = live ? indexesOf(pr.selectedNotes).filter((i) => i < take!.starts.length) : [];
  return { take, selected, canUnquantize: live && take!.origin !== 0 && !busy(c) };
}

const TOOLS = [
  { tool: "select", label: "pr.toolSelect", key: "key.toolSelect" },
  { tool: "draw", label: "pr.toolDraw", key: "key.toolDraw" },
  { tool: "erase", label: "pr.toolErase", key: "key.toolErase" },
] as const;

const prOpen = (c: Ctx) => pianoRollOpen(c.state);

const notes = rowsOf("menu.notes");
const notesOps: Op[] = [
  notes("menu.tools", prOpen, undefined, {
    items: (c) =>
      TOOLS.map((x) => choice(t(x.label), prView.tool === x.tool, prOpen(c), () => void runKeyAction({ kind: "tool", tool: x.tool }, c.deps), t(x.key))),
  }),
  notes(
    "menu.unquantize",
    (c) => once(c, shownNotes).canUnquantize,
    (c) => {
      const { take, selected } = once(c, shownNotes);
      if (take) c.deps.send({ type: "unquantize", take: take.id, notes: selected });
    },
  ),
  notes("menu.grid", prOpen, undefined, {
    items: (c) => {
      const grid = c.state.pianoRoll.grid;
      return GRID_DIVISIONS.map((d) => choice(gridText(d, false), grid.division === d, prOpen(c), send(c, { type: "setGrid", division: d, triplet: grid.triplet })));
    },
  }),
  notes("menu.triplet", prOpen, (c) => c.deps.send({ type: "setGrid", division: c.state.pianoRoll.grid.division, triplet: !c.state.pianoRoll.grid.triplet }), {
    checked: (c) => c.state.pianoRoll.grid.triplet,
  }),
  notes("menu.scaleLock", prOpen, undefined, {
    checked: (c) => c.state.pianoRoll.scale.lock,
    items: (c) => {
      const open = prOpen(c);
      const { root, mode, lock, highlight } = c.state.pianoRoll.scale;
      return [
        choice(t("inspector.on"), lock, open, send(c, { type: "setMusicalScale", root, mode, lock: true, highlight })),
        choice(t("inspector.off"), !lock, open, send(c, { type: "setMusicalScale", root, mode, lock: false, highlight })),
        { kind: "heading", label: t("scale.kind") },
        // Choosing a scale turns it on (the same as the ▾ in the tool row).
        ...SCALE_MODES.map((m) => choice(scaleModeName(m), mode === m, open, send(c, { type: "setMusicalScale", root, mode: m, lock: true, highlight }))),
        { kind: "heading", label: t("scale.root") },
        ...Array.from({ length: 12 }, (_, r) =>
          choice(pitchClassName(r), root === r, open, send(c, { type: "setMusicalScale", root: r, mode, lock: true, highlight })),
        ),
      ];
    },
  }),
];

const track = rowsOf("menu.track");
/** The rows of the selected track that its context menu has too (features/tracks). */
const theTrack = (c: Ctx) => once(c, (x) => trackRows(x.state, target(x), x.deps.send));
const trackRow = (id: TextKey, row: (r: ReturnType<typeof trackRows>) => MenuRow, more: More = {}): Op =>
  track(id, (c) => row(theTrack(c)).usable, (c) => row(theTrack(c)).run(), more);
/** Not while the clip has 「いいとこ取り」: its pieces name the takes. */
const takeUsable = (c: Ctx) => canStepTake(c) && chosenClip(c)!.comp.length === 0;

const trackOps: Op[] = [
  // Record arm is always on the selected track (spec 3). The ● of a vocal track toggles on and off (24-C).
  // Once a ● of a keys track was set by hand, this row is the switch of the selected track's.
  track(
    "menu.arm",
    (c) => target(c) !== null && !busy(c),
    (c) => {
      const tr = target(c);
      if (tr) c.deps.send(armCommand(c.state.song, tr, false));
    },
    {
      checked: (c) => {
        const tr = target(c);
        return tr !== null && armOn(c.state.song, tr);
      },
    },
  ),
  // The list of 「ミュートのセット ▾」 at the head of the mixer band, which has no room in small windows.
  track("menu.muteSets", always, undefined, { items: (c) => listEntries(muteSetEntries(c.state, c.deps.send, null)), changing: true }),
  // The list of 「残したミックス ▾」, likewise.
  track("menu.mixSnapshots", always, undefined, { items: (c) => listEntries(mixSnapshotEntries(c.state, c.deps.send, null)), changing: true }),
  track("menu.deleteTake", takeUsable, (c) => {
    const clip = chosenClip(c);
    if (clip) c.deps.send({ type: "deleteTake", clip: clip.id });
  }),
  track("menu.deleteOtherTakes", takeUsable, (c) => {
    const clip = chosenClip(c);
    if (clip) c.deps.send({ type: "deleteOtherTakes", clip: clip.id });
  }),
  track("menu.addKeysTrack", (c) => !busy(c), (c) => c.deps.send(openShelf({ kind: "newTrack" }))),
  track("menu.addVocalTrack", (c) => !busy(c), (c) => c.deps.send({ type: "addVocalTrack" })),
  track("menu.addTrackFromTemplate", (c) => !busy(c), undefined, { items: (c) => addTrackRows(c.state, busy(c), c.deps.send), changing: true }),
  trackRow("menu.renameTrack", (r) => r.rename, { key: () => t("key.renameTrack") }),
  trackRow("menu.trackColor", (r) => r.color, { items: (c) => listEntries(theTrack(c).color.sub ?? []) }),
  trackRow("menu.moveTrackUp", (r) => r.up),
  trackRow("menu.moveTrackDown", (r) => r.down),
  trackRow("menu.deleteTrack", (r) => r.remove),
];

/** Not opened while another dialog (song, sound settings, export) is open (so the Esc order stays single). */
function noDialog(state: AppState): boolean {
  const w = state.workspace;
  return !w.songDialog && !w.settings && !state.plugins.stoppedOpen && state.export.dialog === null && exportedOpen(state) === null;
}

const help = rowsOf("menu.help");
const helpOps: Op[] = [
  help("menu.keyList", (c) => noDialog(c.state) && !about.open, () => openKeyList()),
  help("menu.userGuide", always, (c) => c.deps.send({ type: "openUserGuide" })),
  help("menu.about", (c) => noDialog(c.state) && !keyList.open, () => openAbout()),
];

/** The operations of the menu bar's rows that are not key actions. */
export const MENU_OPS: readonly Op[] = [...fileOps, ...editOps, ...viewOps, ...playOps, ...notesOps, ...trackOps, ...helpOps];
